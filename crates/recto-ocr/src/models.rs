use rten::{LoadError, Model, ModelOptions};
use std::path::{Path, PathBuf};

const FINDER: &str = "finder.onnx";
const READER: &str = "reader.onnx";
const ALPHABET: &str = "alphabet.txt";
const LARGEST_MODEL: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum Weights {
    Owned(Vec<u8>),
    Embedded(&'static [u8]),
}

impl Weights {
    pub(crate) fn load(self, options: &ModelOptions) -> Result<Model, LoadError> {
        match self {
            Self::Owned(bytes) => options.load(bytes),
            Self::Embedded(bytes) => options.load_static_slice(bytes),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Models {
    pub finder: Weights,
    pub reader: Weights,
    pub alphabet: String,
}

#[derive(Debug, Clone, Default)]
pub enum ModelSource {
    #[default]
    Usual,
    Folder(PathBuf),
}

impl ModelSource {
    pub(crate) fn open(&self) -> Option<Models> {
        match self {
            Self::Folder(folder) => Models::in_folder(folder).ok(),
            Self::Usual => embedded().or_else(|| {
                usual_folders()
                    .iter()
                    .find_map(|at| Models::in_folder(at).ok())
            }),
        }
    }
}

impl Models {
    pub fn in_folder(folder: &Path) -> std::io::Result<Self> {
        let read = |name: &str| {
            let path = folder.join(name);
            if std::fs::metadata(&path)?.len() > LARGEST_MODEL {
                return Err(std::io::ErrorKind::FileTooLarge.into());
            }
            std::fs::read(path)
        };
        Ok(Self {
            finder: Weights::Owned(read(FINDER)?),
            reader: Weights::Owned(read(READER)?),
            alphabet: String::from_utf8(read(ALPHABET)?)
                .map_err(|_| std::io::ErrorKind::InvalidData)?,
        })
    }
}

#[cfg(feature = "embedded-models")]
fn embedded() -> Option<Models> {
    Some(Models {
        finder: Weights::Embedded(include_bytes!(env!("RECTO_FINDER"))),
        reader: Weights::Embedded(include_bytes!(env!("RECTO_READER"))),
        alphabet: include_str!(env!("RECTO_ALPHABET")).to_owned(),
    })
}

#[cfg(not(feature = "embedded-models"))]
fn embedded() -> Option<Models> {
    None
}

fn usual_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    folders.extend(std::env::var_os("RECTO_MODELS").map(PathBuf::from));
    if let Ok(program) = std::env::current_exe()
        && let Some(folder) = program.parent()
    {
        folders.push(folder.join("models"));
        folders.push(folder.join("../share/recto/models"));
        folders.push(folder.join("../Resources/models"));
    }
    if cfg!(debug_assertions) {
        folders.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("models"));
    }
    folders
}
