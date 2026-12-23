use crate::crew::{Audience, Crew, Source, Work};
use crate::helper::{ARGUMENT, OUT_OF_MEMORY, program};
use crate::job::{Edition, Job};
use crate::pixels::Pixels;
use crate::raster::PixelRect;
use crate::unwanted::Unwanted;
use crate::wire::{
    Reply, encode_close, encode_drop, encode_job, encode_task, read_reply, write_assignment,
    write_open,
};
use recto_document::Document;
use recto_document::hayro_syntax::PdfData;
use std::collections::HashMap;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

const READ_BUFFER_BYTES: usize = 128 * 1024;
const COMPARED_BYTES: usize = 4096;
const FAREWELL_CHECKS: usize = 50;
const FAREWELL_PAUSE: Duration = Duration::from_millis(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct StationId(pub u64);

#[derive(Debug)]
pub(crate) enum StationEvent {
    Said(Reply),
    Gone(End),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    OutOfMemory,
    KilledFromOutside,
    Crashed,
}

impl End {
    fn of(status: Option<ExitStatus>) -> Self {
        match status {
            Some(status) if status.code() == Some(OUT_OF_MEMORY) => Self::OutOfMemory,
            Some(status) if was_killed(status) => Self::KilledFromOutside,
            _ => Self::Crashed,
        }
    }
}

#[cfg(unix)]
fn was_killed(status: ExitStatus) -> bool {
    use std::os::unix::process::ExitStatusExt;
    const KILL: i32 = 9;
    status.signal() == Some(KILL)
}

#[cfg(not(unix))]
fn was_killed(_: ExitStatus) -> bool {
    false
}

pub(crate) type Listener = Arc<dyn Fn(StationId, StationEvent) + Send + Sync>;

#[derive(Clone)]
pub(crate) struct Equipment {
    pub password: Option<String>,
    pub painters: usize,
    pub memory_limit: u64,
    pub is_quiet: bool,
    pub listener: Listener,
}

pub(crate) enum Station {
    Separate(SeparateStation),
    Local(LocalStation),
}

impl Station {
    pub fn separate(id: StationId, equipment: &Equipment) -> Option<Self> {
        SeparateStation::open(program()?, id, equipment)
            .ok()
            .map(Self::Separate)
    }

    pub fn open(id: StationId, equipment: &Equipment) -> Self {
        if let Some(station) = Self::separate(id, equipment) {
            return station;
        }
        let listener = equipment.listener.clone();
        listener(id, StationEvent::Said(Reply::Ready { memory: 0 }));
        Self::Local(LocalStation {
            id,
            listener,
            painters: equipment.painters,
            unwanted: Arc::new(Unwanted::default()),
            crews: HashMap::new(),
        })
    }

    pub fn open_unknown(&self, edition: Edition, data: PdfData) {
        if let Self::Separate(station) = self {
            station.send(Errand::Open {
                edition,
                data,
                is_unknown: true,
            });
        }
    }

    pub fn open_document(&mut self, edition: Edition, document: &Document) {
        match self {
            Self::Separate(station) => station.send(Errand::Open {
                edition,
                data: document.pdf().data().clone(),
                is_unknown: false,
            }),
            Self::Local(station) => station.open_document(edition, document.clone()),
        }
    }

    pub fn close_document(&mut self, edition: Edition) {
        match self {
            Self::Separate(station) => station.send(Errand::Close(edition)),
            Self::Local(station) => {
                station.crews.remove(&edition);
            }
        }
    }

    pub fn submit(&self, document: Edition, work: Work) {
        match self {
            Self::Separate(station) => station.send(Errand::Say(match &work {
                Work::Paint(job) => encode_job(job),
                Work::Perform { job, task } => encode_task(*job, document, *task),
            })),
            Self::Local(station) => station.hand_over(document, work),
        }
    }

    pub fn drop_job(&self, job: u64) {
        match self {
            Self::Separate(station) => station.send(Errand::Say(encode_drop(job))),
            Self::Local(station) => station.unwanted.add(job),
        }
    }
}

pub(crate) struct LocalStation {
    id: StationId,
    listener: Listener,
    painters: usize,
    unwanted: Arc<Unwanted>,
    crews: HashMap<Edition, Crew>,
}

impl LocalStation {
    fn open_document(&mut self, edition: Edition, document: Document) {
        let crew = Crew::new(
            Source::new(Box::new(|| Ok(document))),
            self.painters,
            LocalAudience {
                id: self.id,
                listener: self.listener.clone(),
                unwanted: self.unwanted.clone(),
            },
        );
        self.crews.insert(edition, crew);
    }

    fn hand_over(&self, document: Edition, work: Work) {
        match self.crews.get(&document) {
            Some(crew) => crew.submit(work),
            None => {
                let failed = Reply::Failed { job: work.job() };
                (self.listener)(self.id, StationEvent::Said(failed));
            }
        }
    }
}

enum Errand {
    Say(Vec<u8>),
    Open {
        edition: Edition,
        data: PdfData,
        is_unknown: bool,
    },
    Close(Edition),
}

pub(crate) struct SeparateStation {
    child: Arc<Mutex<Child>>,
    errands: Sender<Errand>,
}

impl SeparateStation {
    fn open(program: &Path, id: StationId, equipment: &Equipment) -> io::Result<Self> {
        let mut command = Command::new(program);
        command
            .arg(ARGUMENT)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        keep_out_of_sight(&mut command, equipment.is_quiet);
        let mut child = command.spawn()?;
        let pipes = child.stdin.take().zip(child.stdout.take());
        let child = Arc::new(Mutex::new(child));
        let (errands, waiting) = channel();
        let station = Self {
            child: child.clone(),
            errands,
        };
        let (input, output) = pipes.ok_or(io::ErrorKind::BrokenPipe)?;

        let assignment = equipment.clone();
        thread::Builder::new()
            .name("recto-to-helper".into())
            .spawn(move || {
                let _ = feed(input, &assignment, waiting.iter());
            })?;

        let listener = equipment.listener.clone();
        thread::Builder::new()
            .name("recto-from-helper".into())
            .spawn(move || {
                let mut output = BufReader::with_capacity(READ_BUFFER_BYTES, output);
                while let Ok(reply) = read_reply(&mut output) {
                    listener(id, StationEvent::Said(reply));
                }
                let mut child = child.lock().unwrap_or_else(PoisonError::into_inner);
                let end = End::of(end_of(&mut child));
                drop(child);
                listener(id, StationEvent::Gone(end));
            })?;
        Ok(station)
    }

    fn send(&self, errand: Errand) {
        let _ = self.errands.send(errand);
    }
}

impl Drop for SeparateStation {
    fn drop(&mut self) {
        let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = child.kill();
    }
}

fn feed(
    input: ChildStdin,
    equipment: &Equipment,
    errands: impl Iterator<Item = Errand>,
) -> io::Result<()> {
    let mut input = BufWriter::new(input);
    let mut opened: Vec<(Edition, PdfData)> = Vec::new();
    write_assignment(
        &mut input,
        equipment.painters,
        equipment.memory_limit,
        equipment.is_quiet,
        equipment.password.as_deref(),
    )?;
    input.flush()?;
    for errand in errands {
        match errand {
            Errand::Say(order) => input.write_all(&order)?,
            Errand::Open {
                edition,
                data,
                is_unknown,
            } => {
                let bytes = data.as_ref();
                let shared_with = opened
                    .last()
                    .map(|(former, known)| (*former, common_start(known.as_ref(), bytes)));
                let start = shared_with.map_or(0, |(_, length)| length);
                write_open(
                    &mut input,
                    edition,
                    is_unknown,
                    shared_with,
                    &bytes[start..],
                )?;
                opened.push((edition, data));
            }
            Errand::Close(edition) => {
                input.write_all(&encode_close(edition))?;
                opened.retain(|(known, _)| *known != edition);
            }
        }
        input.flush()?;
    }
    Ok(())
}

fn end_of(child: &mut Child) -> Option<ExitStatus> {
    for _ in 0..FAREWELL_CHECKS {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        thread::sleep(FAREWELL_PAUSE);
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

fn common_start(a: &[u8], b: &[u8]) -> usize {
    let equal_chunks = a
        .as_chunks::<COMPARED_BYTES>()
        .0
        .iter()
        .zip(b.as_chunks::<COMPARED_BYTES>().0)
        .take_while(|(a, b)| a == b)
        .count();
    let start = equal_chunks * COMPARED_BYTES;
    let rest = a[start..].iter().zip(&b[start..]);
    start + rest.take_while(|(a, b)| a == b).count()
}

#[cfg(windows)]
fn keep_out_of_sight(command: &mut Command, is_quiet: bool) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const IDLE_PRIORITY_CLASS: u32 = 0x0000_0040;
    let priority = if is_quiet { IDLE_PRIORITY_CLASS } else { 0 };
    command.creation_flags(CREATE_NO_WINDOW | priority);
}

#[cfg(not(windows))]
fn keep_out_of_sight(_: &mut Command, _: bool) {}

struct LocalAudience {
    id: StationId,
    listener: Listener,
    unwanted: Arc<Unwanted>,
}

impl LocalAudience {
    fn say(&self, reply: Reply) {
        (self.listener)(self.id, StationEvent::Said(reply));
    }
}

impl Audience for LocalAudience {
    fn still_wants(&self, job: &Job) -> bool {
        !self.unwanted.contains(job.id)
    }

    fn picture(&self, job: &Job, index: usize, region: PixelRect, canvas: &mut Vec<u8>) {
        self.say(Reply::Picture {
            job: job.id,
            index,
            pixels: Pixels {
                width: region.width,
                height: region.height,
                bgra: std::mem::take(canvas),
            },
        });
    }

    fn answered(&self, job: u64, answer: Vec<u8>) {
        self.say(Reply::Answered { job, answer });
    }

    fn finished(&self, job: u64, effort: Duration) {
        self.unwanted.forget(job);
        self.say(Reply::Finished {
            job,
            effort,
            memory: 0,
        });
    }

    fn failed(&self, job: u64) {
        self.unwanted.forget(job);
        self.say(Reply::Failed { job });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_common_start_is_exact() {
        let long: Vec<u8> = (0..10_000).map(|at| (at % 251) as u8).collect();
        let mut changed = long.clone();
        changed[9_000] ^= 1;
        assert_eq!(common_start(&long, &changed), 9_000);
        assert_eq!(common_start(&long, &long[..5_000]), 5_000);
        assert_eq!(common_start(&long, &long), 10_000);
        assert_eq!(common_start(&long, b""), 0);
        assert_eq!(common_start(b"abc", b"abd"), 2);
    }
}
