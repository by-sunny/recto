use crate::app::{Recto, prepare};
use crate::session::{Opened, Refusal, open_file};
use crate::system::follow_reduced_motion;
use gpui::{
    App, AppContext, Bounds, Entity, QuitMode, SharedString, TitlebarOptions, Window, WindowBounds,
    WindowOptions, px, size,
};
use recto_i18n::Texts;
use std::path::PathBuf;
use std::thread::{self, JoinHandle};

const NAME: &str = "Recto";
const APP_ID: &str = "recto";

type Opening = (PathBuf, JoinHandle<Result<Opened, Refusal>>);

fn start_opening(path: PathBuf) -> Option<Opening> {
    let source = path.clone();
    thread::Builder::new()
        .name("recto-open".into())
        .spawn(move || open_file(&source, None))
        .ok()
        .map(|opening| (path, opening))
}

pub fn launch(
    paths: impl IntoIterator<Item = PathBuf>,
    when_ready: impl FnOnce(&Entity<Recto>, &mut Window, &mut App) + 'static,
) {
    let mut paths = paths
        .into_iter()
        .map(|path| std::path::absolute(&path).unwrap_or(path));
    let first = paths.next().and_then(start_opening);
    let rest: Vec<_> = paths.collect();
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            if let Err(error) = prepare(cx) {
                eprintln!("recto: {error}");
            }
            follow_reduced_motion(cx);
            open_window(Texts::for_system(), first, rest, when_ready, cx);
        });
}

fn open_window(
    texts: Texts,
    first: Option<Opening>,
    rest: Vec<PathBuf>,
    when_ready: impl FnOnce(&Entity<Recto>, &mut Window, &mut App) + 'static,
    cx: &mut App,
) {
    let bounds = Bounds::centered(None, size(px(1280.0), px(860.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(SharedString::from(NAME)),
            ..TitlebarOptions::default()
        }),
        app_id: Some(APP_ID.to_owned()),
        window_min_size: Some(size(px(480.0), px(360.0))),
        inactive_frame_interval: None,
        ..WindowOptions::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        let recto = cx.new(|cx| {
            let mut recto = Recto::new(texts, window, cx);
            if let Some((path, opening)) = first
                && let Ok(result) = opening.join()
            {
                recto.open_ready(&path, result, window, cx);
            }
            for path in rest {
                recto.open(path, window, cx);
            }
            recto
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
}
