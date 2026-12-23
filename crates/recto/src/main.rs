#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() {
    recto::complaints::start();
    recto_render::initialize_for(recto::DUTIES);
    recto_ocr::initialize();
    recto::fonts_ahead::start();
    let paths = std::env::args_os().skip(1).map(PathBuf::from);
    recto::launch(paths, |_, _, _| {});
}
