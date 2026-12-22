#[cfg(not(windows))]
mod scenes;

#[cfg(not(windows))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    scenes::run()
}

#[cfg(windows)]
fn main() {
    eprintln!("the studio needs a renderer without a window, which exists on Linux and macOS");
}
