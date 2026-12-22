use sha2::{Digest, Sha256};
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=models");
    println!("cargo:rerun-if-changed=models.sha256");
    if std::env::var_os("CARGO_FEATURE_EMBEDDED_MODELS").is_none() {
        return;
    }
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("models");
    for line in include_str!("models.sha256").lines() {
        let (expected, name) = line.split_once("  ").expect("each line names a file");
        let path = folder.join(name);
        let content = std::fs::read(&path).unwrap_or_else(|error| {
            panic!(
                "{} is missing ({error}), run: cargo run --release -p recto-ocr --example prepare_models",
                path.display()
            )
        });
        let digest: String = Sha256::digest(&content)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            digest,
            expected,
            "{} is not the expected file",
            path.display()
        );
        let variable = name.split('.').next().unwrap_or_default().to_uppercase();
        println!("cargo:rustc-env=RECTO_{variable}={}", path.display());
    }
}
