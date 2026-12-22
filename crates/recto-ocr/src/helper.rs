use crate::engine::{Failure, Recognizer, Request};
use crate::models::ModelSource;
use crate::packing::{seal, unseal};
use crate::picture::Picture;
use recto_document::PageRect;
use recto_text::RecognizedLine;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio, exit};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use thread_priority::{ThreadPriority, set_current_thread_priority};

const ARGUMENT: &str = "--recto-read-text";
const GREETING: [u8; 4] = *b"RTX1";
const REFUSED: i32 = 87;
const MOST_PIXELS: u64 = 40_000_000;
const MOST_AREAS: u32 = 100_000;
const LONGEST_ANSWER: u32 = 8 * 1024 * 1024;
const LONGEST_REST: u32 = 5_000;
const ATTENTION: Duration = Duration::from_millis(15);
const LONGEST_PATH: u32 = 32 * 1024;
const LONGEST_FAREWELL: Duration = Duration::from_secs(5);
const LONGEST_READING: Duration = Duration::from_secs(600);

const READ: u8 = 1;
const REST: u8 = 2;
const CANCEL: u8 = 3;
const DONE: u8 = 1;
const FAILED: u8 = 2;
const CANCELLED: u8 = 3;

static PROGRAM: OnceLock<PathBuf> = OnceLock::new();

pub fn initialize() {
    if std::env::args_os().nth(1).as_deref() == Some(OsStr::new(ARGUMENT)) {
        exit(serve().map_or(REFUSED, |()| 0));
    }
    let own_program = if cfg!(target_os = "linux") {
        Ok(PathBuf::from("/proc/self/exe"))
    } else {
        std::env::current_exe()
    };
    if let Ok(path) = own_program {
        PROGRAM.get_or_init(|| path);
    }
}

#[doc(hidden)]
pub fn initialize_with(program: &Path) {
    PROGRAM.get_or_init(|| program.to_owned());
}

pub(crate) enum Attention {
    GoOn,
    Rest(Duration),
    Stop,
}

pub(crate) struct Reader {
    place: Place,
    slowness: f32,
}

enum Place {
    Separate(Separate),
    Here(Box<Recognizer>),
}

impl Reader {
    pub(crate) fn open(models: &ModelSource, threads: usize) -> Option<Self> {
        let place = Separate::open(models, threads)
            .map(Place::Separate)
            .or_else(|_| {
                let recognizer = Recognizer::new(models.open().ok_or(())?, threads);
                recognizer
                    .map(|recognizer| {
                        recognizer.work_quietly();
                        Place::Here(Box::new(recognizer))
                    })
                    .map_err(|_| ())
            });
        Some(Self {
            place: place.ok()?,
            slowness: 1.0,
        })
    }

    pub(crate) fn slowness(&self) -> f32 {
        self.slowness
    }

    pub(crate) fn is_lost(&self) -> bool {
        matches!(&self.place, Place::Separate(helper) if helper.is_lost)
    }

    pub(crate) fn read(
        &mut self,
        picture: &Picture,
        pixels_per_point: f32,
        unread: &[PageRect],
        attention: &(dyn Fn() -> Attention + Sync),
    ) -> Result<Vec<RecognizedLine>, Failure> {
        match &mut self.place {
            Place::Separate(helper) => {
                let (lines, slowness) =
                    helper.read(picture, pixels_per_point, unread, attention)?;
                self.slowness = slowness;
                Ok(lines)
            }
            Place::Here(recognizer) => {
                let keep_going = || {
                    loop {
                        match attention() {
                            Attention::GoOn => return true,
                            Attention::Rest(rest) => thread::sleep(rest.min(ATTENTION)),
                            Attention::Stop => return false,
                        }
                    }
                };
                let request = Request {
                    pixels_per_point,
                    unread,
                    keep_going: &keep_going,
                };
                let lines = recognizer.read(picture, &request);
                self.slowness = recognizer.slowness();
                lines
            }
        }
    }
}

struct Separate {
    child: Child,
    input: Option<ChildStdin>,
    answers: Receiver<Answer>,
    is_lost: bool,
}

struct Answer {
    kind: u8,
    slowness: f32,
    content: Vec<u8>,
}

impl Separate {
    fn open(models: &ModelSource, threads: usize) -> io::Result<Self> {
        let program = PROGRAM.get().ok_or(io::ErrorKind::NotFound)?;
        let mut command = Command::new(program);
        command
            .arg(ARGUMENT)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        stay_in_the_background(&mut command);
        let mut child = command.spawn()?;
        let (sender, answers) = channel();
        let output = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let mut helper = Self {
            input: child.stdin.take(),
            child,
            answers,
            is_lost: false,
        };
        let folder = match models {
            ModelSource::Usual => String::new(),
            ModelSource::Folder(folder) => folder
                .to_str()
                .ok_or(io::ErrorKind::InvalidFilename)?
                .to_owned(),
        };
        let mut greeting = GREETING.to_vec();
        greeting.extend((threads as u32).to_le_bytes());
        greeting.extend((folder.len() as u32).to_le_bytes());
        greeting.extend(folder.as_bytes());
        helper.say(&greeting)?;
        thread::Builder::new()
            .name("recto-from-reader".to_owned())
            .spawn(move || {
                let mut output = BufReader::new(output);
                while let Ok(answer) = read_answer(&mut output) {
                    if sender.send(answer).is_err() {
                        break;
                    }
                }
            })?;
        match helper.answers.recv_timeout(Duration::from_secs(60)) {
            Ok(answer) if answer.kind == DONE => Ok(helper),
            _ => Err(io::ErrorKind::NotFound.into()),
        }
    }

    fn say(&mut self, message: &[u8]) -> io::Result<()> {
        let input = self.input.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        input.write_all(message)?;
        input.flush()
    }

    fn read(
        &mut self,
        picture: &Picture,
        pixels_per_point: f32,
        unread: &[PageRect],
        attention: &dyn Fn() -> Attention,
    ) -> Result<(Vec<RecognizedLine>, f32), Failure> {
        let mut message = vec![READ];
        message.extend((picture.width() as u32).to_le_bytes());
        message.extend((picture.height() as u32).to_le_bytes());
        message.extend(pixels_per_point.to_le_bytes());
        message.extend((unread.len() as u32).to_le_bytes());
        for area in unread {
            for edge in [area.left, area.top, area.right, area.bottom] {
                message.extend(edge.to_le_bytes());
            }
        }
        self.is_lost = true;
        self.say(&message).map_err(|_| Failure::Lost)?;
        self.say(picture.rgb()).map_err(|_| Failure::Lost)?;
        self.is_lost = false;
        let mut rest_told = Instant::now();
        let mut deadline = Instant::now() + LONGEST_READING;
        let mut is_cancelled = false;
        loop {
            match self.answers.recv_timeout(ATTENTION) {
                Ok(answer) => {
                    return match answer.kind {
                        DONE => unseal(&answer.content)
                            .map(|lines| (lines, answer.slowness))
                            .ok_or(Failure::Lost),
                        CANCELLED => Err(Failure::Cancelled),
                        _ => Err(Failure::UnexpectedModel),
                    };
                }
                Err(RecvTimeoutError::Disconnected) => return Err(Failure::Lost),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if Instant::now() > deadline {
                self.is_lost = true;
                let _ = self.child.kill();
                return Err(if is_cancelled {
                    Failure::Cancelled
                } else {
                    Failure::Lost
                });
            }
            match attention() {
                Attention::GoOn => {}
                Attention::Stop if is_cancelled => {}
                Attention::Stop => {
                    is_cancelled = true;
                    deadline = Instant::now() + LONGEST_FAREWELL;
                    self.say(&[CANCEL]).map_err(|_| Failure::Lost)?;
                }
                Attention::Rest(_) if is_cancelled => {}
                Attention::Rest(rest) if Instant::now() >= rest_told => {
                    deadline = Instant::now() + LONGEST_READING;
                    let length = (rest.as_millis() as u32).clamp(1, LONGEST_REST);
                    let mut message = vec![REST];
                    message.extend(length.to_le_bytes());
                    self.say(&message).map_err(|_| Failure::Lost)?;
                    rest_told = Instant::now() + rest / 2;
                }
                Attention::Rest(_) => {}
            }
        }
    }
}

impl Drop for Separate {
    fn drop(&mut self) {
        self.input = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
fn stay_in_the_background(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const IDLE_PRIORITY_CLASS: u32 = 0x0000_0040;
    command.creation_flags(CREATE_NO_WINDOW | IDLE_PRIORITY_CLASS);
}

#[cfg(not(windows))]
fn stay_in_the_background(_: &mut Command) {}

fn read_array<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn read_number(input: &mut impl Read, most: u32) -> io::Result<u32> {
    let number = u32::from_le_bytes(read_array(input)?);
    if number > most {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(number)
}

fn read_float(input: &mut impl Read) -> io::Result<f32> {
    Ok(f32::from_le_bytes(read_array(input)?))
}

fn read_bytes(input: &mut impl Read, length: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(length as usize);
    input.take(length).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != length {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(bytes)
}

fn read_answer(input: &mut impl Read) -> io::Result<Answer> {
    let [kind] = read_array(input)?;
    let slowness = read_float(input)?;
    let length = read_number(input, LONGEST_ANSWER)?;
    Ok(Answer {
        kind,
        slowness,
        content: read_bytes(input, length.into())?,
    })
}

struct Order {
    number: u64,
    picture: Picture,
    pixels_per_point: f32,
    unread: Vec<PageRect>,
}

#[derive(Default)]
struct Signals {
    cancelled_up_to: AtomicU64,
    resting_until: AtomicU64,
}

fn serve() -> io::Result<()> {
    std::panic::set_hook(Box::new(|_| {}));
    let _ = set_current_thread_priority(ThreadPriority::Min);
    if cfg!(target_os = "linux") {
        let _ = std::fs::write("/proc/self/oom_score_adj", "800");
    }
    let mut output = plain_output()?;
    let mut input = BufReader::new(io::stdin());
    if read_array(&mut input)? != GREETING {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let threads = read_number(&mut input, 256)? as usize;
    let length = read_number(&mut input, LONGEST_PATH)?;
    let folder = read_bytes(&mut input, length.into())?;
    let models = if folder.is_empty() {
        ModelSource::Usual
    } else {
        let folder = String::from_utf8(folder).map_err(|_| io::ErrorKind::InvalidData)?;
        ModelSource::Folder(PathBuf::from(folder))
    };
    let recognizer = models
        .open()
        .and_then(|models| Recognizer::new(models, threads).ok());
    let Some(recognizer) = recognizer else {
        return answer(&mut output, FAILED, 1.0, &[]);
    };
    recognizer.work_quietly();
    answer(&mut output, DONE, 1.0, &[])?;

    let signals = Arc::new(Signals::default());
    let started = Instant::now();
    let (orders, waiting) = channel();
    let told = Arc::clone(&signals);
    thread::Builder::new()
        .name("recto-orders".to_owned())
        .spawn(move || {
            let mut number = 0;
            while let Ok([kind]) = read_array(&mut input) {
                let is_understood = match kind {
                    READ => {
                        number += 1;
                        read_order(&mut input, number).is_ok_and(|order| orders.send(order).is_ok())
                    }
                    REST => read_number(&mut input, LONGEST_REST).is_ok_and(|length| {
                        let now = started.elapsed().as_millis() as u64;
                        let until = now + u64::from(length);
                        told.resting_until.store(until, Ordering::Relaxed);
                        true
                    }),
                    CANCEL => {
                        told.cancelled_up_to.store(number, Ordering::Release);
                        true
                    }
                    _ => false,
                };
                if !is_understood {
                    break;
                }
            }
            exit(0);
        })?;

    for order in waiting {
        let keep_going = || {
            loop {
                if signals.cancelled_up_to.load(Ordering::Acquire) >= order.number {
                    return false;
                }
                let now = started.elapsed().as_millis() as u64;
                if signals.resting_until.load(Ordering::Relaxed) <= now {
                    return true;
                }
                thread::sleep(ATTENTION);
            }
        };
        let request = Request {
            pixels_per_point: order.pixels_per_point,
            unread: &order.unread,
            keep_going: &keep_going,
        };
        match recognizer.read(&order.picture, &request) {
            Ok(lines) => answer(&mut output, DONE, recognizer.slowness(), &seal(&lines))?,
            Err(Failure::Cancelled) => answer(&mut output, CANCELLED, 1.0, &[])?,
            Err(_) => answer(&mut output, FAILED, 1.0, &[])?,
        }
    }
    Ok(())
}

fn read_order(input: &mut impl Read, number: u64) -> io::Result<Order> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let width = read_number(input, u32::MAX)?;
    let height = read_number(input, u32::MAX)?;
    let pixels_per_point = read_float(input)?;
    let pixels = u64::from(width) * u64::from(height);
    if pixels > MOST_PIXELS || !(pixels_per_point.is_finite() && pixels_per_point > 0.0) {
        return Err(invalid());
    }
    let count = read_number(input, MOST_AREAS)?;
    let unread = (0..count)
        .map(|_| {
            Ok(PageRect {
                left: read_float(input)?,
                top: read_float(input)?,
                right: read_float(input)?,
                bottom: read_float(input)?,
            })
        })
        .collect::<io::Result<_>>()?;
    let picture = Picture::from_rgb(width, height, read_bytes(input, pixels * 3)?);
    Ok(Order {
        number,
        picture: picture.ok_or_else(invalid)?,
        pixels_per_point,
        unread,
    })
}

fn answer(output: &mut File, kind: u8, slowness: f32, content: &[u8]) -> io::Result<()> {
    let mut message = vec![kind];
    message.extend(slowness.to_le_bytes());
    message.extend((content.len() as u32).to_le_bytes());
    message.extend(content);
    output.write_all(&message)
}

#[cfg(unix)]
fn plain_output() -> io::Result<File> {
    use std::os::fd::AsFd;
    Ok(File::from(io::stdout().as_fd().try_clone_to_owned()?))
}

#[cfg(windows)]
fn plain_output() -> io::Result<File> {
    use std::os::windows::io::AsHandle;
    Ok(File::from(io::stdout().as_handle().try_clone_to_owned()?))
}
