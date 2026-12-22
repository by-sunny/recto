#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() {
    recto_render::initialize();
    let paths = std::env::args_os().skip(1).map(PathBuf::from);
    recto::launch(paths, |_, _, _| {});
}
