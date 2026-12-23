use crate::app::{Recto, prepare, texts_of, usual_frame};
use crate::drivers::avoid_an_invisible_window;
use crate::foresight::Foresight;
use crate::history::{History, Session, WindowShape};
use crate::keeper::Keeper;
use crate::meeting::{Answer, Meeting, Visit, meet, room_of_this_display};
use crate::memory::Memory;
use crate::preferences::Preferences;
use crate::printing::office::ThisComputer;
use crate::recognition::recognize_with;
use crate::session::{Opened, Refusal, open_file};
use crate::storage::{Entries, Folders, Shelf};
use crate::system::follow_reduced_motion;
use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use futures_util::StreamExt;
use gpui::{
    App, AppContext, AsyncApp, Bounds, Entity, Global, Pixels, QuitMode, SharedString, Size,
    SystemNotification, TitlebarOptions, Window, WindowBounds, WindowDecorations, WindowHandle,
    WindowOptions, point, px, size,
};
use recto_ocr::Setup;
use std::cell::Cell;
use std::fmt::Display;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, LazyLock};
use std::thread;
use std::time::Duration;

const NAME: &str = "Recto";
const APP_ID: &str = "io.github.by_sunny.recto";
const LEAST: Size<Pixels> = size(px(480.0), px(360.0));
const LARGEST: Size<Pixels> = size(px(8000.0), px(8000.0));
const USUAL_SHAPE: WindowShape = WindowShape {
    width: 1280.0,
    height: 860.0,
    is_maximized: false,
};
const OWN_FRAME: &str = "RECTO_OWN_FRAME";
const CAN_COME_FORWARD: bool = cfg!(any(windows, target_os = "macos"));
const DRAWS_ITS_TITLEBAR: bool = cfg!(any(windows, target_os = "macos"));

const PATIENCE: Duration = Duration::from_millis(400);
const TIME_TO_DELIVER_A_NOTICE: Duration = Duration::from_secs(1);

type FirstFile = Result<Opened, Refusal>;

struct Shelves {
    settings: Shelf,
    memory: Shelf,
}

#[derive(Default)]
struct Stored {
    settings: Entries,
    memory: Entries,
    window: Option<WindowShape>,
}

#[derive(Default)]
struct Plan {
    first: Option<PathBuf>,
    asleep: Session,
}

impl Shelves {
    fn in_folders(folders: &Folders) -> Self {
        Self {
            settings: Shelf::new(&folders.settings, "settings"),
            memory: Shelf::new(&folders.memory, "history").without_copies(),
        }
    }

    fn put_to_use(self, settings: &Entries, memory: Entries, cx: &mut App) {
        Keeper::use_shelf(self.settings, settings, cx);
        Memory::use_shelf(self.memory, memory, cx);
    }
}

impl Stored {
    fn read(shelves: Option<&Shelves>) -> (Self, History, Preferences) {
        let Some(shelves) = shelves else {
            return Default::default();
        };
        let (settings, memory) = (shelves.settings.read(), shelves.memory.read());
        let history = History::read(&memory);
        let preferences = Preferences::read(&settings);
        let stored = Self {
            settings,
            memory,
            window: history.window,
        };
        (stored, history, preferences)
    }
}

impl Plan {
    fn new(path: Option<PathBuf>, mut asleep: Session) -> Self {
        asleep.paths.retain(|known| Some(known) != path.as_ref());
        let first = path.or_else(|| {
            let current = asleep.current.min(asleep.paths.len().saturating_sub(1));
            asleep.paths.get(current).cloned()
        });
        Self { first, asleep }
    }
}

pub fn remember_in(folder: &Path, cx: &mut App) {
    let shelves = Shelves::in_folders(&Folders::inside(folder));
    let (settings, memory) = (shelves.settings.read(), shelves.memory.read());
    shelves.put_to_use(&settings, memory, cx);
}

pub fn remembered_session(folder: &Path) -> Session {
    History::read(&Shelf::new(folder, "history").read()).session
}

pub fn visit_from(arguments: impl IntoIterator<Item = PathBuf>) -> Visit {
    let mut visit = Visit::default();
    for argument in arguments {
        if argument.as_os_str() == "--new-window" {
            visit.new_window = true;
        } else {
            let path = std::path::absolute(&argument).unwrap_or(argument);
            visit.paths.push(without_detours(path));
        }
    }
    visit
}

fn without_detours(path: PathBuf) -> PathBuf {
    if !path.components().any(|part| part == Component::ParentDir) {
        return path;
    }
    let direct = path.parent().and_then(|folder| {
        let folder = folder.canonicalize().ok()?;
        Some(folder.join(path.file_name()?))
    });
    direct.unwrap_or(path)
}

#[derive(Default)]
struct Homes(Option<Folders>);

impl Global for Homes {}

pub fn launch(
    arguments: impl IntoIterator<Item = PathBuf>,
    when_ready: impl FnOnce(&Entity<Recto>, &mut Window, &mut App) + 'static,
) {
    launch_in(Folders::of_this_user(), arguments, when_ready);
}

pub fn launch_in(
    folders: Option<Folders>,
    arguments: impl IntoIterator<Item = PathBuf>,
    when_ready: impl FnOnce(&Entity<Recto>, &mut Window, &mut App) + 'static,
) {
    let visit = visit_from(arguments);
    let meeting = folders.as_ref().map_or(Meeting::Alone, |folders| {
        meet(&folders.meeting, &room_of_this_display(), &visit)
    });
    if matches!(meeting, Meeting::HandedOver) {
        return;
    }
    let shelves = folders.as_ref().map(Shelves::in_folders);
    let mut paths = visit.paths.into_iter();
    let first = paths.next();
    let rest: Vec<_> = paths.collect();
    let reading = Reading::start(shelves.as_ref(), first);
    let (sender, visits) = unbounded::<(Visit, Option<Answer>)>();
    let is_first = matches!(meeting, Meeting::First(_));
    if let Meeting::First(host) = meeting {
        let sender = sender.clone();
        host.welcome(move |visit, answer| sender.unbounded_send((visit, Some(answer))).is_ok());
    }
    let application = gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed);
    crate::fonts_ahead::stop();
    application.on_open_urls(move |addresses| {
        let paths = addresses.iter().filter_map(|address| {
            let address = url::Url::parse(address).ok()?;
            address.to_file_path().ok()
        });
        let visit = visit_from(paths);
        let _ = sender.unbounded_send((visit, None));
    });
    let has_failed = Rc::new(Cell::new(false));
    let failure = has_failed.clone();
    application.run(move |cx: &mut App| {
        if let Err(error) = prepare(cx) {
            eprintln!("recto: {error}");
        }
        recognize_with(
            Setup {
                store: folders.as_ref().and_then(|own| own.recognized.clone()),
                ..Setup::default()
            },
            cx,
        );
        cx.set_global(Homes(folders));
        follow_reduced_motion(cx);
        let Reading { stored, first } = reading;
        let (stored, plan) = stored.recv().unwrap_or_default();
        let options = options(stored.window, cx);
        if let Some(shelves) = shelves {
            shelves.put_to_use(&stored.settings, stored.memory, cx);
        }
        let opened = cx.open_window(options, move |window, cx| {
            avoid_an_invisible_window(window, cx);
            let early = plan
                .first
                .as_ref()
                .map(|path| (path.clone(), first.recv_timeout(PATIENCE)));
            let recto = new_recto(window, cx);
            recto.update(cx, |recto, cx| {
                recto.lay_asleep(plan.asleep, cx);
                match early {
                    Some((path, Ok(result))) => recto.open_ready(&path, result, window, cx),
                    Some((path, Err(RecvTimeoutError::Timeout))) => {
                        recto.open_awaited(&path, first, window, cx);
                    }
                    Some((path, Err(RecvTimeoutError::Disconnected))) => {
                        recto.open(path, window, cx);
                    }
                    None => {}
                }
                for path in rest {
                    recto.open(path, window, cx);
                }
                if is_first {
                    recto.restore_unsaved(window, cx);
                }
            });
            when_ready(&recto, window, cx);
            recto
        });
        cx.spawn(async move |cx| {
            if let Err(error) = opened.await {
                failure.set(true);
                tell_that_no_window_opens(error, cx).await;
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.spawn(async move |cx| receive_visits(visits, cx).await)
            .detach();
    });
    if has_failed.get() {
        std::process::exit(1);
    }
}

async fn tell_that_no_window_opens(error: impl Display, cx: &mut AsyncApp) {
    eprintln!("recto: no window can be opened: {error:#}");
    if !cfg!(target_os = "linux") {
        return;
    }
    eprintln!(
        "recto: drawing needs Vulkan or OpenGL, \
         on Debian and Ubuntu from the packages mesa-vulkan-drivers and libegl1"
    );
    cx.update(|cx| {
        let texts = texts_of(Keeper::preferences(cx));
        cx.set_app_identity(APP_ID, NAME);
        cx.show_system_notification(SystemNotification {
            tag: "no-window".into(),
            title: texts.start_failed_title().into(),
            body: texts.start_failed_drivers().into(),
            actions: Vec::new(),
        });
    });
    cx.background_executor()
        .timer(TIME_TO_DELIVER_A_NOTICE)
        .await;
}

struct Reading {
    stored: Receiver<(Stored, Plan)>,
    first: Receiver<FirstFile>,
}

impl Reading {
    fn start(shelves: Option<&Shelves>, path: Option<PathBuf>) -> Self {
        let own = shelves.map(|shelves| Shelves {
            settings: shelves.settings.clone(),
            memory: shelves.memory.clone(),
        });
        let (stored_sender, stored) = channel();
        let (first_sender, first) = channel();
        let work = move || {
            let (stored, history, preferences) = Stored::read(own.as_ref());
            let session = if preferences.reopens {
                history.session.clone()
            } else {
                Session::default()
            };
            let plan = Plan::new(path, session);
            let first = plan.first.clone();
            let _ = stored_sender.send((stored, plan));
            if let Some(first) = first {
                let foresight = history.sight.map(|sight| {
                    let frame = usual_frame(history.window.unwrap_or(USUAL_SHAPE));
                    Foresight::of(frame, sight, history.reading_of(&first), &preferences)
                });
                let _ = first_sender.send(open_file(&first, None, foresight));
            }
        };
        let _ = thread::Builder::new().name("recto-open".into()).spawn(work);
        Self { stored, first }
    }
}

pub fn own_frame() -> Option<bool> {
    static WANTED: LazyLock<Option<bool>> =
        LazyLock::new(|| std::env::var(OWN_FRAME).ok().map(|wanted| wanted != "0"));
    *WANTED
}

fn options(shape: Option<WindowShape>, cx: &App) -> WindowOptions {
    let shape = shape.unwrap_or(USUAL_SHAPE);
    let whole = cx
        .primary_display()
        .map_or(LARGEST, |display| display.bounds().size);
    let edge = |wanted: f32, least: Pixels, most: Pixels| px(wanted).min(most).max(least);
    let wanted = size(
        edge(shape.width, LEAST.width, whole.width),
        edge(shape.height, LEAST.height, whole.height),
    );
    let bounds = Bounds::centered(None, wanted, cx);
    WindowOptions {
        window_bounds: Some(if shape.is_maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        }),
        titlebar: Some(TitlebarOptions {
            title: Some(SharedString::from(NAME)),
            appears_transparent: DRAWS_ITS_TITLEBAR,
            traffic_light_position: Some(point(px(22.0), px(29.0))),
        }),
        app_owns_titlebar_drag: cfg!(target_os = "macos"),
        window_decorations: (own_frame() == Some(true)).then_some(WindowDecorations::Client),
        app_id: Some(APP_ID.to_owned()),
        window_min_size: Some(LEAST),
        inactive_frame_interval: None,
        ..WindowOptions::default()
    }
}

fn new_recto(window: &mut Window, cx: &mut App) -> Entity<Recto> {
    let texts = texts_of(Keeper::preferences(cx));
    let homes = cx.try_global::<Homes>().and_then(|homes| homes.0.clone());
    cx.new(|cx| {
        let mut recto = Recto::new(texts, window, cx);
        if let Some(folders) = homes {
            recto.keep_signatures_in(folders.signatures);
            recto.keep_recovery_copies_in(folders.recovery);
            recto.remember_printing_in(&folders.memory);
        }
        recto.print_with(Arc::new(ThisComputer));
        recto
    })
}

pub fn open_new_window(paths: Vec<PathBuf>, cx: &mut App) {
    let shape = Memory::history(cx).window;
    let opened = cx.open_window(options(shape, cx), move |window, cx| {
        let recto = new_recto(window, cx);
        recto.update(cx, |recto, cx| {
            for path in paths {
                recto.open(path, window, cx);
            }
        });
        recto
    });
    cx.spawn(async move |_| {
        if let Err(error) = opened.await {
            eprintln!("recto: {error}");
        }
    })
    .detach();
}

async fn receive_visits(mut visits: UnboundedReceiver<(Visit, Option<Answer>)>, cx: &mut AsyncApp) {
    while let Some((visit, answer)) = visits.next().await {
        if answer.as_ref().is_some_and(|answer| !answer.is_awaited()) {
            continue;
        }
        cx.update(|cx| welcome(visit, cx));
        if let Some(answer) = answer {
            answer.taken();
        }
    }
}

fn welcome(visit: Visit, cx: &mut App) {
    let Visit { paths, new_window } = visit;
    let window = (!new_window).then(|| seen_window(cx)).flatten();
    let Some(window) = window else {
        open_new_window(paths, cx);
        return;
    };
    cx.activate(true);
    let _ = window.update(cx, |recto, window, cx| {
        for path in paths {
            recto.open(path, window, cx);
        }
        window.activate_window();
    });
}

fn seen_window(cx: &mut App) -> Option<WindowHandle<Recto>> {
    let mut windows: Vec<_> = cx.active_window().into_iter().collect();
    windows.extend(cx.window_stack().unwrap_or_default());
    windows.extend(cx.windows());
    windows
        .into_iter()
        .filter_map(|window| window.downcast::<Recto>())
        .find(|window| {
            window
                .update(cx, |recto, window, _| {
                    let is_seen = CAN_COME_FORWARD || window.visibility().is_visible();
                    is_seen && !recto.waits_for_an_answer()
                })
                .unwrap_or(false)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_become_absolute_paths() {
        let visit = visit_from(["a.pdf", "--new-window", "/b.pdf"].map(PathBuf::from));
        assert!(visit.new_window);
        assert_eq!(visit.paths.len(), 2);
        assert!(visit.paths.iter().all(|path| path.is_absolute()));
        assert!(visit.paths[0].ends_with("a.pdf"));
    }

    #[test]
    fn a_way_back_in_a_path_is_taken_out() {
        let folder = std::env::temp_dir();
        let folder = if cfg!(windows) {
            folder
        } else {
            folder.canonicalize().expect("a folder")
        };
        let around = folder
            .join("..")
            .join(folder.file_name().unwrap_or_default());
        let visit = visit_from([around.join("a.pdf")]);
        assert_eq!(visit.paths, [folder.join("a.pdf")]);
    }

    #[test]
    fn a_way_back_through_a_missing_folder_is_left_to_the_system() {
        let (missing, wanted) = if cfg!(windows) {
            (r"C:\nowhere\at\..\all.pdf", r"C:\nowhere\all.pdf")
        } else {
            ("/nowhere/at/../all.pdf", "/nowhere/at/../all.pdf")
        };
        let visit = visit_from([PathBuf::from(missing)]);
        assert_eq!(visit.paths, [PathBuf::from(wanted)]);
    }
}
