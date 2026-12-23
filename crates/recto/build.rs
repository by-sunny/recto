use std::error::Error;
use std::path::{Path, PathBuf};

const ICONS: [&str; 2] = ["icon.ico", "document/document.ico"];

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/icons");
    let icons = ICONS.map(|name| folder.join(name).components().collect::<PathBuf>());
    for icon in &icons {
        println!("cargo:rerun-if-changed={}", icon.display());
    }
    let script = PathBuf::from(std::env::var("OUT_DIR")?).join("recto.rc");
    std::fs::write(&script, resources(&icons)?)?;
    embed_resource::compile(&script, embed_resource::NONE).manifest_required()?;
    Ok(())
}

fn resources(icons: &[PathBuf]) -> Result<String, Box<dyn Error>> {
    let mut script = String::from("#pragma code_page(65001)\n");
    for (index, icon) in icons.iter().enumerate() {
        let path = icon.to_str().ok_or("the path of an icon is not readable")?;
        let path = path.replace('\\', "\\\\");
        script += &format!("{} ICON \"{path}\"\n", index + 1);
    }
    let version = env!("CARGO_PKG_VERSION");
    let numbers = [
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
        "0",
    ]
    .join(",");
    let author = env!("CARGO_PKG_AUTHORS");
    script += &format!(
        r#"1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "{author}"
            VALUE "FileDescription", "Recto"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "recto"
            VALUE "LegalCopyright", "Copyright (c) 2026 {author}"
            VALUE "OriginalFilename", "recto.exe"
            VALUE "ProductName", "Recto"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    );
    Ok(script)
}
