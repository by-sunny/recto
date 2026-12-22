use std::fs;
use std::path::{Path, PathBuf};

fn given(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn own_folder(on_windows: &str, on_linux: &str, usual_on_linux: &str) -> Option<PathBuf> {
    let base = if cfg!(target_os = "windows") {
        given(on_windows)
    } else if cfg!(target_os = "macos") {
        given("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        given(on_linux).or_else(|| given("HOME").map(|home| home.join(usual_on_linux)))
    };
    base.map(|base| base.join("recto"))
}

pub fn for_state(name: &str) -> Option<PathBuf> {
    own_folder("LOCALAPPDATA", "XDG_STATE_HOME", ".local/state").map(|base| base.join(name))
}

pub fn for_data(name: &str) -> Option<PathBuf> {
    own_folder("APPDATA", "XDG_DATA_HOME", ".local/share").map(|base| base.join(name))
}

pub fn create_private(folder: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(folder)
}
