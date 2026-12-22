use std::path::PathBuf;

fn main() {
    recto_render::initialize();
    let paths = std::env::args_os().skip(1).map(PathBuf::from);
    recto::launch(paths, |recto, window, cx| {
        recto.update(cx, |recto, cx| recto.use_system_folders(window, cx));
    });
}
