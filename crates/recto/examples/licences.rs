use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

type Outcome<T> = Result<T, Box<dyn Error>>;

const SYSTEMS: [&str; 3] = [
    "x86_64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-apple-darwin",
];
const PREFERRED: [&str; 9] = [
    "MIT",
    "Zlib",
    "ISC",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "0BSD",
    "Unicode-3.0",
    "Apache-2.0",
    "Unlicense",
];
const SHORTEST_LICENCE: usize = 200;
const BSD: &str = "Copyright (c) {authors}

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS \"AS IS\" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.";
const NAMED_ASSETS: [(&str, &str, &str); 4] = [
    (
        "hayro-jpeg2000/LICENSE.txt",
        "Small ICC colour profiles",
        "CC0-1.0",
    ),
    ("LICENSE_FOXIT", "Foxit fonts", "BSD-3-Clause"),
    ("CGATS_LICENSE.txt", "CGATS001 colour profile", "CC0-1.0"),
    (
        "hayro-cmap/LICENSE.txt",
        "Adobe CMap resources",
        "BSD-3-Clause",
    ),
];

#[derive(Default)]
struct Collection {
    components: BTreeMap<(String, String), (String, usize)>,
    texts: Vec<String>,
    known: HashMap<String, usize>,
}

impl Collection {
    fn text(&mut self, text: &str) -> usize {
        let lines: Vec<_> = text.lines().map(str::trim_end).collect();
        let text = lines.join("\n").trim().to_owned();
        *self.known.entry(text.clone()).or_insert_with(|| {
            self.texts.push(text);
            self.texts.len() - 1
        })
    }

    fn add(&mut self, name: &str, version: &str, licence: &str, text: &str) {
        let text = self.text(text);
        self.components.insert(
            (name.to_owned(), version.to_owned()),
            (licence.to_owned(), text),
        );
    }

    fn to_json(&self) -> Value {
        let components: Vec<_> = self
            .components
            .iter()
            .map(|((name, version), (licence, text))| json!([name, version, licence, text]))
            .collect();
        json!({"components": components, "texts": self.texts})
    }
}

fn metadata(system: &str) -> Outcome<Value> {
    let output = Command::new("cargo")
        .args([
            "metadata",
            "--format-version",
            "1",
            "--filter-platform",
            system,
        ])
        .output()?;
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn text_of<'a>(entry: &'a Value, key: &str) -> &'a str {
    entry.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn list<'a>(entry: &'a Value, key: &str) -> &'a [Value] {
    entry
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn shipped(system: &str) -> Outcome<HashSet<(String, String)>> {
    let output = Command::new("cargo")
        .args(["tree", "--package", "recto", "--target", system])
        .args(["--edges", "normal,no-proc-macro", "--prefix", "none"])
        .args(["--format", "{p}"])
        .output()?;
    let lines = String::from_utf8(output.stdout)?;
    Ok(lines
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let (name, version) = (words.next()?, words.next()?);
            let version = version.strip_prefix('v')?;
            (!name.starts_with("recto")).then(|| (name.to_owned(), version.to_owned()))
        })
        .collect())
}

fn licence_files(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            path.is_file()
                && ["licen", "copying", "unlicense", "notice"]
                    .iter()
                    .any(|part| name.contains(part))
        })
        .collect();
    files.sort();
    files
}

fn chosen(expression: &str) -> &'static str {
    let parts: Vec<_> = expression
        .split(|character: char| character == '/' || character.is_whitespace())
        .map(|part| part.trim_matches(['(', ')']))
        .collect();
    PREFERRED
        .into_iter()
        .find(|licence| parts.contains(licence))
        .unwrap_or("")
}

fn matches_licence(path: &Path, licence: &str) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mark = match licence {
        "MIT" => "mit",
        "Zlib" => "zlib",
        "Apache-2.0" => "apache",
        "Unlicense" => "unlicense",
        "BSD-2-Clause" | "BSD-3-Clause" | "0BSD" => "bsd",
        "Unicode-3.0" => "unicode",
        _ => return false,
    };
    name.contains(mark)
}

fn texts_for(folder: &Path, expression: &str, authors: &str, usual: &Map<String, Value>) -> String {
    let files = licence_files(folder);
    let read = |path: &PathBuf| fs::read_to_string(path).unwrap_or_default();
    if expression.contains("AND") && !files.is_empty() {
        return files.iter().map(read).collect::<Vec<_>>().join("\n\n\n");
    }
    let licence = chosen(expression);
    let fitting = files.iter().find(|path| matches_licence(path, licence));
    let only = || files.first().filter(|_| files.len() == 1);
    if let Some(text) = fitting
        .or_else(only)
        .map(read)
        .filter(|text| text.len() > SHORTEST_LICENCE)
    {
        return text;
    }
    if let Some(text) = usual.get(licence).and_then(Value::as_str) {
        return text.replace("{authors}", authors);
    }
    files
        .first()
        .map(read)
        .unwrap_or_else(|| expression.to_owned())
}

fn main() -> Outcome<()> {
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    let apache = fs::read_to_string(own.join("../../LICENSE-APACHE"))?;
    let mit = fs::read_to_string(own.join("../../LICENSE-MIT"))?;
    let mit: String = mit
        .lines()
        .map(|line| {
            if line.starts_with("Copyright") {
                "Copyright (c) {authors}"
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut usual = Map::new();
    usual.insert("Apache-2.0".into(), apache.into());
    usual.insert("MIT".into(), mit.into());
    usual.insert("BSD-3-Clause".into(), BSD.into());
    let mut collection = Collection::default();
    let mut packages = BTreeMap::new();
    for system in SYSTEMS {
        let shipped = shipped(system)?;
        for package in list(&metadata(system)?, "packages") {
            let key = (
                text_of(package, "name").to_owned(),
                text_of(package, "version").to_owned(),
            );
            if shipped.contains(&key) {
                packages.insert(key, package.clone());
            }
        }
    }
    for package in packages.values() {
        let (name, version) = (text_of(package, "name"), text_of(package, "version"));
        let expression = text_of(package, "license");
        let folder = Path::new(text_of(package, "manifest_path"))
            .parent()
            .unwrap_or(Path::new("."));
        let authors: Vec<_> = list(package, "authors")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let authors = if authors.is_empty() {
            format!("the {name} developers")
        } else {
            authors.join(", ")
        };
        let text = texts_for(folder, expression, &authors, &usual);
        collection.add(name, version, expression, &text);
        for path in licence_files(&folder.join("assets")) {
            let file = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let (title, licence) = NAMED_ASSETS
                .iter()
                .find(|(key, ..)| *key == file || *key == format!("{name}/{file}"))
                .map_or((format!("{name}, {file}"), ""), |(_, title, licence)| {
                    ((*title).to_owned(), *licence)
                });
            collection.add(&title, "", licence, &fs::read_to_string(&path)?);
        }
    }
    let inter = fs::read_to_string(own.join("assets/fonts/OFL.txt"))?;
    collection.add("Inter", "4.1", "OFL-1.1", &inter);
    let caveat = fs::read_to_string(own.join("assets/fonts/OFL-Caveat.txt"))?;
    collection.add("Caveat", "2.000", "OFL-1.1", &caveat);
    let liberation = fs::read_to_string(own.join("../recto-edit/assets/fonts/LICENSE"))?;
    collection.add("Liberation Fonts", "2.1.5", "OFL-1.1", &liberation);
    let models = own.join("../recto-ocr/models");
    let [origin, licence] =
        ["ORIGIN.txt", "LICENSE.txt"].map(|name| fs::read_to_string(models.join(name)));
    let text = format!("{}\n\n\n{}", origin?.trim(), licence?.trim());
    collection.add("PP-OCRv6 (modified)", "", "Apache-2.0", &text);
    let target = own.join("assets/licences.json");
    let written = serde_json::to_string(&collection.to_json())?;
    if std::env::args().any(|argument| argument == "--check") {
        if fs::read_to_string(&target)?.trim() != written {
            return Err(
                "the list of licences is out of date, run this example without --check".into(),
            );
        }
        return Ok(());
    }
    fs::write(&target, written + "\n")?;
    println!(
        "{} components, {} texts",
        collection.components.len(),
        collection.texts.len()
    );
    Ok(())
}
