use std::path::PathBuf;

fn main() {
    recto_render::initialize();
    recto::launch(std::env::args_os().skip(1).map(PathBuf::from), |_, _, _| ());
}
