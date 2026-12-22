use std::path::{Path, PathBuf};

pub const OWN_FOLDER: &str = "RECTO_HOME";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum System {
    Linux,
    Mac,
    Windows,
}

const HERE: System = if cfg!(target_os = "macos") {
    System::Mac
} else if cfg!(windows) {
    System::Windows
} else {
    System::Linux
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    pub settings: PathBuf,
    pub memory: PathBuf,
    pub meeting: PathBuf,
}

impl Folders {
    pub fn of_this_user() -> Option<Self> {
        Self::find(HERE, std::env::home_dir(), |name| {
            std::env::var_os(name).map(PathBuf::from)
        })
    }

    pub fn inside(folder: &Path) -> Self {
        Self {
            settings: folder.to_owned(),
            memory: folder.to_owned(),
            meeting: folder.to_owned(),
        }
    }

    fn find(
        system: System,
        home: Option<PathBuf>,
        variable: impl Fn(&str) -> Option<PathBuf>,
    ) -> Option<Self> {
        let absolute = |name: &str| variable(name).filter(|path| path.has_root());
        if let Some(own) = absolute(OWN_FOLDER) {
            return Some(Self::inside(&own));
        }
        let home = home.filter(|home| home.has_root());
        let at_home = |rest: &[&str]| {
            let mut path = home.clone()?;
            path.extend(rest);
            Some(path)
        };
        match system {
            System::Linux => {
                let below = |name: &str, usual: &[&str]| {
                    Some(absolute(name).or_else(|| at_home(usual))?.join("recto"))
                };
                let memory = below("XDG_STATE_HOME", &[".local", "state"])?;
                Some(Self {
                    settings: below("XDG_CONFIG_HOME", &[".config"])?,
                    meeting: below("XDG_RUNTIME_DIR", &[".local", "state"])?,
                    memory,
                })
            }
            System::Mac => at_home(&["Library", "Application Support", "Recto"])
                .map(|path| Self::inside(&path)),
            System::Windows => {
                let settings = absolute("APPDATA").or_else(|| at_home(&["AppData", "Roaming"]))?;
                let memory = absolute("LOCALAPPDATA").or_else(|| at_home(&["AppData", "Local"]))?;
                Some(Self {
                    settings: settings.join("Recto"),
                    memory: memory.join("Recto"),
                    meeting: memory.join("Recto"),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(system: System, variables: &[(&str, &str)]) -> Option<Folders> {
        Folders::find(system, Some(PathBuf::from("/home/ada")), |name| {
            variables
                .iter()
                .find(|(known, _)| *known == name)
                .map(|(_, value)| PathBuf::from(value))
        })
    }

    #[test]
    fn linux_follows_the_desktop_rules() {
        let usual = find(System::Linux, &[]).expect("a home folder");
        assert_eq!(usual.settings, Path::new("/home/ada/.config/recto"));
        assert_eq!(usual.memory, Path::new("/home/ada/.local/state/recto"));
        assert_eq!(usual.meeting, usual.memory);
        let moved = find(
            System::Linux,
            &[
                ("XDG_CONFIG_HOME", "/conf"),
                ("XDG_STATE_HOME", "relative/is/ignored"),
                ("XDG_RUNTIME_DIR", "/run/user/1000"),
            ],
        )
        .expect("a home folder");
        assert_eq!(moved.settings, Path::new("/conf/recto"));
        assert_eq!(moved.memory, Path::new("/home/ada/.local/state/recto"));
        assert_eq!(moved.meeting, Path::new("/run/user/1000/recto"));
    }

    #[test]
    fn mac_and_windows_use_their_own_places() {
        let mac = find(System::Mac, &[("XDG_CONFIG_HOME", "/conf")]).expect("a home folder");
        assert_eq!(
            mac.settings,
            Path::new("/home/ada/Library/Application Support/Recto")
        );
        let windows = find(
            System::Windows,
            &[("APPDATA", "/roaming"), ("LOCALAPPDATA", "/local")],
        )
        .expect("a home folder");
        assert_eq!(windows.settings, Path::new("/roaming/Recto"));
        assert_eq!(windows.memory, Path::new("/local/Recto"));
    }

    #[test]
    fn a_folder_of_ones_own_replaces_everything() {
        let own = find(System::Linux, &[(OWN_FOLDER, "/try/out")]);
        assert_eq!(own, Some(Folders::inside(Path::new("/try/out"))));
        assert_eq!(Folders::find(System::Linux, None, |_| None), None);
    }
}
