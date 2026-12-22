use crate::app::{Recto, prepare, texts_of};
use crate::history::{History, Session};
use crate::keeper::Keeper;
use crate::meeting::{Answer, Meeting, Visit, meet, room_of_this_display};
use crate::memory::Memory;
use crate::preferences::Preferences;
use crate::session::{Opened, Refusal, open_file};
use crate::storage::{Entries, Folders, Shelf};
use crate::system::follow_reduced_motion;
use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use futures_util::StreamExt;
use gpui::{
    App, AppContext, AsyncApp, Bounds, Entity, QuitMode, SharedString, TitlebarOptions, Window,
    WindowBounds, WindowDecorations, WindowHandle, WindowOptions, point, px, size,
};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};

const NAME: &str = "Recto";
const APP_ID: &str = "recto";
const OWN_FRAME: &str = "RECTO_OWN_FRAME";
const DRAWS_ITS_TITLEBAR: bool = cfg!(any(windows, target_os = "macos"));

type FirstFile = (PathBuf, Result<Opened, Refusal>);

struct Shelves {
    settings: Shelf,
    memory: Shelf,
}

#[derive(Default)]
struct Beginning {
    settings: Entries,
    memory: Entries,
    first: Option<FirstFile>,
    asleep: Session,
}

impl Shelves {
    fn in_folders(folders: &Folders) -> Self {
        Self {
            settings: Shelf::new(&folders.settings, "settings"),
            memory: Shelf::new(&folders.memory, "history"),
        }
    }

    fn put_to_use(self, settings: &Entries, memory: Entries, cx: &mut App) {
        Keeper::use_shelf(self.settings, settings, cx);
        Memory::use_shelf(self.memory, memory, cx);
    }
}

impl Beginning {
    fn read(shelves: Option<&Shelves>, path: Option<PathBuf>) -> Self {
        let (settings, memory) = shelves
            .map(|shelves| (shelves.settings.read(), shelves.memory.read()))
            .unwrap_or_default();
        let mut asleep = Session::default();
        if Preferences::read(&settings).reopens {
            asleep = History::read(&memory).session;
            asleep.paths.retain(|known| Some(known) != path.as_ref());
        }
        let path = path.or_else(|| {
            let current = asleep.current.min(asleep.paths.len().saturating_sub(1));
            asleep.current = current;
            asleep.paths.get(current).cloned()
        });
        let first = path.map(|path| {
            let result = open_file(&path, None);
            (path, result)
        });
        Self {
            settings,
            memory,
            first,
            asleep,
        }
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
            visit.paths.push(path);
        }
    }
    visit
}

pub fn launch(
    arguments: impl IntoIterator<Item = PathBuf>,
    when_ready: impl FnOnce(&Entity<Recto>, &mut Window, &mut App) + 'static,
) {
    let visit = visit_from(arguments);
    let folders = Folders::of_this_user();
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
    let beginning = start_reading(shelves.as_ref(), first);
    let (sender, visits) = unbounded::<(Visit, Option<Answer>)>();
    if let Meeting::First(host) = meeting {
        let sender = sender.clone();
        host.welcome(move |visit, answer| sender.unbounded_send((visit, Some(answer))).is_ok());
    }
    let application = gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed);
    application.on_open_urls(move |addresses| {
        let paths = addresses.iter().filter_map(|address| {
            let address = url::Url::parse(address).ok()?;
            address.to_file_path().ok()
        });
        let visit = visit_from(paths);
        let _ = sender.unbounded_send((visit, None));
    });
    application.run(move |cx: &mut App| {
        if let Err(error) = prepare(cx) {
            eprintln!("recto: {error}");
        }
        follow_reduced_motion(cx);
        let opened = cx.open_window(options(cx), move |window, cx| {
            let beginning = beginning.join();
            if let Some(shelves) = shelves {
                shelves.put_to_use(&beginning.settings, beginning.memory, cx);
            }
            let recto = new_recto(window, cx);
            recto.update(cx, |recto, cx| {
                recto.lay_asleep(beginning.asleep, cx);
                if let Some((path, result)) = beginning.first {
                    recto.open_ready(&path, result, window, cx);
                }
                for path in rest {
                    recto.open(path, window, cx);
                }
            });
            when_ready(&recto, window, cx);
            recto
        });
        cx.spawn(async move |cx| {
            if let Err(error) = opened.await {
                eprintln!("recto: {error}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.spawn(async move |cx| receive_visits(visits, cx).await)
            .detach();
    });
}

enum Reading {
    Running(JoinHandle<Beginning>),
    Done(Box<Beginning>),
}

impl Reading {
    fn join(self) -> Beginning {
        match self {
            Self::Running(reading) => reading.join().unwrap_or_default(),
            Self::Done(beginning) => *beginning,
        }
    }
}

fn start_reading(shelves: Option<&Shelves>, first: Option<PathBuf>) -> Reading {
    let own = shelves.map(|shelves| Shelves {
        settings: shelves.settings.clone(),
        memory: shelves.memory.clone(),
    });
    let path = first.clone();
    thread::Builder::new()
        .name("recto-open".into())
        .spawn(move || Beginning::read(own.as_ref(), path))
        .map_or_else(
            |_| Reading::Done(Box::new(Beginning::read(shelves, first))),
            Reading::Running,
        )
}

fn options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(1280.0), px(860.0)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(SharedString::from(NAME)),
            appears_transparent: DRAWS_ITS_TITLEBAR,
            traffic_light_position: Some(point(px(22.0), px(29.0))),
        }),
        app_owns_titlebar_drag: cfg!(target_os = "macos"),
        window_decorations: std::env::var_os(OWN_FRAME).map(|_| WindowDecorations::Client),
        app_id: Some(APP_ID.to_owned()),
        window_min_size: Some(size(px(480.0), px(360.0))),
        inactive_frame_interval: None,
        ..WindowOptions::default()
    }
}

fn new_recto(window: &mut Window, cx: &mut App) -> Entity<Recto> {
    let texts = texts_of(Keeper::preferences(cx));
    cx.new(|cx| Recto::new(texts, window, cx))
}

pub fn open_new_window(paths: Vec<PathBuf>, cx: &mut App) {
    let opened = cx.open_window(options(cx), move |window, cx| {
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
                .update(cx, |_, window, _| window.visibility().is_visible())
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
}
