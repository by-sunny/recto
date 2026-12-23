use crate::arrangement::PageLayout;
use crate::storage::Entries;
use crate::turns::Turns;
use crate::viewport::{Fit, ReadingPlace};
use serde_json::{Map, Value, json};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

const DOCUMENTS: &str = "documents";
const SESSION: &str = "session";
const CURRENT: &str = "current";
const WINDOW: &str = "window";
const SIGHT: &str = "sight";
const SCALES: RangeInclusive<f64> = 0.5..=8.0;
const MOST_DOCUMENTS: usize = 200;
const LONGEST_SESSION: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub place: ReadingPlace,
    pub layout: PageLayout,
    pub turns: Turns,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Remembered {
    pub path: PathBuf,
    pub opened: u64,
    pub reading: Option<Reading>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Session {
    pub paths: Vec<PathBuf>,
    pub current: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowShape {
    pub width: f32,
    pub height: f32,
    pub is_maximized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sight {
    pub scale: f32,
    pub has_dark_pages: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct History {
    pub window: Option<WindowShape>,
    pub sight: Option<Sight>,
    pub documents: Vec<Remembered>,
    pub session: Session,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Opened { path: PathBuf, at: u64 },
    Read { path: PathBuf, reading: Reading },
    Forget(PathBuf),
    Clear,
    Session(Session),
    Window(WindowShape),
    Sight(Sight),
}

fn rounded(value: f64) -> f64 {
    (value * 100_000.0).round() / 100_000.0
}

impl Reading {
    pub fn rounded(self) -> Self {
        let place = self.place;
        Self {
            place: ReadingPlace {
                down: rounded(place.down),
                across: rounded(place.across),
                zoom: if place.fit == Fit::Free {
                    rounded(place.zoom)
                } else {
                    1.0
                },
                ..place
            },
            ..self
        }
    }

    fn read(entry: &Map<String, Value>) -> Option<Self> {
        let number = |key: &str| entry.get(key).and_then(Value::as_f64);
        let (fit, zoom) = match entry.get("zoom") {
            Some(Value::String(fit)) if fit == "width" => (Fit::Width, 1.0),
            Some(Value::String(fit)) if fit == "page" => (Fit::Page, 1.0),
            Some(Value::Number(zoom)) => (Fit::Free, zoom.as_f64()?),
            _ => (Fit::Automatic, 1.0),
        };
        let layout = entry.get("layout").and_then(Value::as_str);
        Some(Self {
            place: ReadingPlace {
                page: usize::try_from(entry.get("page")?.as_u64()?)
                    .ok()?
                    .checked_sub(1)?,
                fitted: entry
                    .get("fitted")
                    .or(entry.get("page"))
                    .and_then(Value::as_u64)
                    .and_then(|page| usize::try_from(page).ok())
                    .map_or(0, |page| page.saturating_sub(1)),
                down: number("down").unwrap_or(0.0),
                across: number("across").unwrap_or(0.5),
                fit,
                zoom,
            },
            layout: PageLayout::ALL
                .into_iter()
                .find(|known| Some(known.tag()) == layout)
                .unwrap_or_default(),
            turns: Turns::from_quarters(
                entry.get("turned").and_then(Value::as_i64).unwrap_or(0) / 90,
            ),
        })
    }

    fn write(&self, entry: &mut Map<String, Value>) {
        let place = &self.place;
        let zoom = match place.fit {
            Fit::Automatic => json!("automatic"),
            Fit::Width => json!("width"),
            Fit::Page => json!("page"),
            Fit::Free => json!(rounded(place.zoom)),
        };
        for (key, value) in [
            ("page", json!(place.page + 1)),
            ("down", json!(rounded(place.down))),
            ("across", json!(rounded(place.across))),
            ("zoom", zoom),
            ("layout", json!(self.layout.tag())),
            ("turned", json!(self.turns.quarters() * 90)),
        ] {
            entry.insert(key.to_owned(), value);
        }
        if place.fitted == place.page {
            entry.shift_remove("fitted");
        } else {
            entry.insert("fitted".to_owned(), json!(place.fitted + 1));
        }
    }
}

fn path_of(entry: &Value) -> Option<&str> {
    entry.get("path")?.as_str()
}

fn opened_at(entry: &Value) -> u64 {
    entry.get("opened").and_then(Value::as_u64).unwrap_or(0)
}

fn list<'a>(entries: &'a mut Entries, key: &str) -> Option<&'a mut Vec<Value>> {
    let slot = entries
        .entry(key.to_owned())
        .or_insert_with(|| Value::Array(Vec::new()));
    if !slot.is_array() {
        *slot = Value::Array(Vec::new());
    }
    slot.as_array_mut()
}

fn entry_of<'a>(entries: &'a mut Entries, path: &Path) -> Option<&'a mut Map<String, Value>> {
    let name = path.to_str()?;
    let documents = list(entries, DOCUMENTS)?;
    documents
        .iter_mut()
        .find(|entry| path_of(entry) == Some(name))?
        .as_object_mut()
}

impl Change {
    pub fn replaces(&self, known: &Self) -> bool {
        match (self, known) {
            (Self::Clear, known) => !matches!(known, Self::Window(_) | Self::Sight(_)),
            (Self::Window(_), Self::Window(_))
            | (Self::Sight(_), Self::Sight(_))
            | (Self::Session(_), Self::Session(_)) => true,
            (Self::Read { path, .. }, Self::Read { path: known, .. }) => path == known,
            (
                Self::Forget(path),
                Self::Opened { path: known, .. }
                | Self::Read { path: known, .. }
                | Self::Forget(known),
            ) => path == known,
            _ => false,
        }
    }

    pub fn apply(&self, entries: &mut Entries) {
        match self {
            Self::Opened { path, at } => {
                let Some(name) = path.to_str() else {
                    return;
                };
                if entry_of(entries, path).is_none()
                    && let Some(documents) = list(entries, DOCUMENTS)
                {
                    documents.push(json!({"path": name}));
                }
                if let Some(entry) = entry_of(entries, path) {
                    entry.insert("opened".to_owned(), json!(at));
                }
                if let Some(documents) = list(entries, DOCUMENTS) {
                    documents.sort_by_key(|entry| std::cmp::Reverse(opened_at(entry)));
                    documents.truncate(MOST_DOCUMENTS);
                }
            }
            Self::Read { path, reading } => {
                if let Some(entry) = entry_of(entries, path) {
                    reading.write(entry);
                }
            }
            Self::Forget(path) => {
                let name = path.to_str();
                if let Some(documents) = list(entries, DOCUMENTS) {
                    documents.retain(|entry| path_of(entry) != name);
                }
                if let Some(session) = list(entries, SESSION) {
                    session.retain(|known| known.as_str() != name);
                }
            }
            Self::Clear => {
                for key in [DOCUMENTS, SESSION, CURRENT] {
                    entries.shift_remove(key);
                }
            }
            Self::Session(session) => {
                let paths: Vec<_> = session
                    .paths
                    .iter()
                    .filter_map(|path| path.to_str())
                    .take(LONGEST_SESSION)
                    .collect();
                entries.insert(SESSION.to_owned(), json!(paths));
                entries.insert(CURRENT.to_owned(), json!(session.current));
            }
            Self::Window(shape) => {
                let shape = json!({
                    "width": shape.width.round(),
                    "height": shape.height.round(),
                    "maximized": shape.is_maximized,
                });
                entries.insert(WINDOW.to_owned(), shape);
            }
            Self::Sight(sight) => {
                let sight = json!({
                    "scale": rounded(f64::from(sight.scale)),
                    "dark-pages": sight.has_dark_pages,
                });
                entries.insert(SIGHT.to_owned(), sight);
            }
        }
    }
}

impl History {
    pub fn read(entries: &Entries) -> Self {
        let documents = entries
            .get(DOCUMENTS)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                Some(Remembered {
                    path: PathBuf::from(path_of(entry)?),
                    opened: opened_at(entry),
                    reading: entry.as_object().and_then(Reading::read),
                })
            })
            .take(MOST_DOCUMENTS)
            .collect();
        let paths = entries
            .get(SESSION)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|path| path.as_str().map(PathBuf::from))
            .take(LONGEST_SESSION)
            .collect();
        let current = entries.get(CURRENT).and_then(Value::as_u64).unwrap_or(0);
        let window = entries.get(WINDOW).and_then(|shape| {
            let edge = |key: &str| {
                shape
                    .get(key)
                    .and_then(Value::as_f64)
                    .map(|edge| edge as f32)
            };
            Some(WindowShape {
                width: edge("width")?,
                height: edge("height")?,
                is_maximized: shape.get("maximized").and_then(Value::as_bool) == Some(true),
            })
        });
        let sight = entries.get(SIGHT).and_then(|sight| {
            let scale = sight.get("scale").and_then(Value::as_f64)?;
            SCALES.contains(&scale).then(|| Sight {
                scale: scale as f32,
                has_dark_pages: sight.get("dark-pages").and_then(Value::as_bool) == Some(true),
            })
        });
        Self {
            window,
            sight,
            documents,
            session: Session {
                paths,
                current: usize::try_from(current).unwrap_or(0),
            },
        }
    }

    pub fn reading_of(&self, path: &Path) -> Option<Reading> {
        self.documents
            .iter()
            .find(|document| document.path == path)?
            .reading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(page: usize) -> Reading {
        Reading {
            place: ReadingPlace {
                fitted: 2,
                page,
                down: 0.25,
                across: 0.5,
                fit: Fit::Free,
                zoom: 1.44,
            },
            layout: PageLayout::Pairs,
            turns: Turns::Left,
        }
    }

    fn opened(name: &str, at: u64) -> Change {
        Change::Opened {
            path: PathBuf::from(name),
            at,
        }
    }

    fn after(changes: &[Change]) -> (Entries, History) {
        let mut entries = Entries::new();
        for change in changes {
            change.apply(&mut entries);
        }
        let history = History::read(&entries);
        (entries, history)
    }

    #[test]
    fn remembers_where_reading_stopped() {
        let (_, history) = after(&[
            opened("/a.pdf", 1),
            opened("/b.pdf", 2),
            Change::Read {
                path: PathBuf::from("/a.pdf"),
                reading: reading(6),
            },
        ]);
        assert_eq!(history.reading_of(Path::new("/a.pdf")), Some(reading(6)));
        assert_eq!(history.reading_of(Path::new("/b.pdf")), None);
        assert_eq!(history.documents[0].path, Path::new("/b.pdf"));
    }

    #[test]
    fn a_document_without_an_entry_leaves_no_trace() {
        let (entries, _) = after(&[Change::Read {
            path: PathBuf::from("/secret.pdf"),
            reading: reading(3),
        }]);
        assert!(!Value::Object(entries).to_string().contains("secret"));
    }

    #[test]
    fn forgetting_and_clearing_leave_nothing_behind() {
        let session = Change::Session(Session {
            paths: vec![PathBuf::from("/a.pdf"), PathBuf::from("/b.pdf")],
            current: 1,
        });
        let (_, history) = after(&[
            opened("/a.pdf", 1),
            opened("/b.pdf", 2),
            session.clone(),
            Change::Forget(PathBuf::from("/a.pdf")),
        ]);
        assert_eq!(history.documents.len(), 1);
        assert_eq!(history.session.paths, [PathBuf::from("/b.pdf")]);
        let (entries, history) = after(&[opened("/a.pdf", 1), session, Change::Clear]);
        assert_eq!(history, History::default());
        assert!(entries.is_empty());
    }

    #[test]
    fn the_last_sight_is_known_unless_it_is_nonsense() {
        let sight = Sight {
            scale: 1.25,
            has_dark_pages: true,
        };
        let (mut entries, history) = after(&[Change::Sight(sight)]);
        assert_eq!(history.sight, Some(sight));
        for scale in [json!(0), json!(1.0e9), json!("large"), Value::Null] {
            entries.insert(SIGHT.to_owned(), json!({ "scale": scale }));
            assert_eq!(History::read(&entries).sight, None);
        }
    }

    #[test]
    fn the_oldest_documents_make_room() {
        let changes: Vec<_> = (0..250)
            .map(|index| opened(&format!("/{index}.pdf"), index))
            .collect();
        let (_, history) = after(&changes);
        assert_eq!(history.documents.len(), MOST_DOCUMENTS);
        assert_eq!(history.documents[0].path, Path::new("/249.pdf"));
    }

    #[test]
    fn nonsense_in_the_file_is_skipped() {
        let entries = json!({
            "documents": [
                3, null, {"path": 4}, {"path": "/a.pdf", "page": -3, "zoom": {}},
                {"path": "/b.pdf", "page": 0},
                {"path": "/c.pdf", "page": 2, "turned": 1e300, "layout": "circle", "new": true},
            ],
            "session": "none",
            "current": -1,
        });
        let mut entries = entries.as_object().cloned().unwrap_or_default();
        let history = History::read(&entries);
        assert_eq!(history.documents.len(), 3);
        assert_eq!(history.documents[0].reading, None);
        assert_eq!(history.documents[1].reading, None);
        let third = history.documents[2].reading.expect("a place");
        assert_eq!(
            (third.place.page, third.layout),
            (1, PageLayout::Continuous)
        );
        opened("/c.pdf", 9).apply(&mut entries);
        Change::Session(Session::default()).apply(&mut entries);
        let whole = Value::Object(entries).to_string();
        assert!(whole.contains("\"new\":true"), "{whole}");
    }
}
