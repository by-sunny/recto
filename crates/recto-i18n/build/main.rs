mod catalog;
mod generate;
mod plural;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    println!("cargo::rerun-if-changed=languages");
    println!("cargo::rerun-if-changed=build");
    match write_texts() {
        Ok(()) => ExitCode::SUCCESS,
        Err(what) => {
            println!("cargo::error={what}");
            ExitCode::FAILURE
        }
    }
}

fn write_texts() -> Result<(), String> {
    let folder = std::env::var("CARGO_MANIFEST_DIR").map_err(|error| error.to_string())?;
    let output = std::env::var("OUT_DIR").map_err(|error| error.to_string())?;
    let files = catalog::read_languages(&Path::new(&folder).join("languages"))?;
    let reference = catalog::reference_of(&files)?;
    let flaws = reference.problems(reference);
    if !flaws.is_empty() {
        let lines: Vec<_> = flaws.iter().map(ToString::to_string).collect();
        return Err(lines.join("; "));
    }
    let mut unusable = Vec::new();
    for file in &files {
        for problem in file.problems(reference) {
            println!("cargo::warning={problem}, the English text is used");
            unusable.push(problem);
        }
    }
    let code = generate::generate(&files, reference, &unusable);
    std::fs::write(Path::new(&output).join("texts.rs"), code).map_err(|error| error.to_string())
}
