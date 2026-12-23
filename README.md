<p align="center">
  <img src="packaging/icons/icon.svg" width="112" alt="">
</p>

<h1 align="center">Recto</h1>

<p align="center">
  A calm and fast PDF viewer, written completely in Rust.<br>
  For Linux, Windows and macOS.
</p>

<p align="center">
  <a href="https://github.com/by-sunny/recto/actions/workflows/check.yml"><img src="https://github.com/by-sunny/recto/actions/workflows/check.yml/badge.svg?branch=main" alt="Tests"></a>
  <img src="https://img.shields.io/badge/licence-GPL%203.0-3b6ea5" alt="Licence: GPL 3.0">
  <img src="https://img.shields.io/badge/pure-Rust-8a4b2a" alt="Pure Rust">
</p>

<p align="center">
  <a href="#annotate">Features</a> |
  <a href="#speed">Speed</a> |
  <a href="#privacy">Privacy</a> |
  <a href="#installation">Installation</a> |
  <a href="#keyboard">Keyboard</a> |
  <a href="#how-it-is-built">How it is built</a>
</p>

<p align="center">
  <img src="docs/hero.webp" alt="The word Recto is marked letter by letter in four colours while the page around it changes, then text is marked, circled and commented">
</p>

Recto opens a document almost immediately and then stays out of the way. The page has the whole window, and the few controls float above it on glass. It reads, searches, annotates, fills in forms, signs and prints, and everything it adds is stored in the PDF itself.

https://github.com/user-attachments/assets/6874f82b-552a-4209-a4dc-428827fc5ca2

## Annotate

The tools flow out of the pen button and settle beside the page. You can highlight and underline text, draw freely, write on the page and leave notes. A list in the sidebar shows everything you marked and takes you back to it.

<p align="center">
  <img src="docs/reading.webp" alt="A page in Recto with highlights, a drawing and a note">
</p>

Recto only adds to the end of the file. The original content stays exactly as it was, and other PDF programs show your annotations too.

## Search, even in handwriting

The search answers while you type. Many documents, such as scans, photographed worksheets or lecture notes, contain only pictures of text. Recto reads these pages in the background, on your own computer, and then you can search, select and copy their words like any others.

<p align="center">
  <img src="docs/handwriting.webp" alt="The word stomata found three times in a handwritten notebook page">
</p>

Handwriting and formulas are difficult, so single letters can be wrong. The search tolerates small mistakes for that reason.

## Fill in and sign

Forms can be filled in directly on the page. A signature is drawn, typed or loaded from a picture, and then moved to its place.

<p align="center">
  <img src="docs/form.webp" alt="A filled in form with a signature">
</p>

## Read in the dark

Dark pages keep the colours of pictures and highlights recognisable instead of simply inverting everything. The whole interface follows your system or your own choice.

<p align="center">
  <img src="docs/dark.webp" alt="Dark pages with search results and the list of annotations">
</p>

## One page, two pages, or a stage

Pages scroll continuously, stand alone or lie side by side like an open book. A presentation mode shows them on the full screen. Documents open in tabs, and Recto returns to the place where you stopped reading.

<p align="center">
  <img src="docs/pages.webp" alt="Two pages side by side with page previews in the sidebar">
</p>

The interface is available in English, German, French, Spanish, Italian, Brazilian Portuguese, Polish and Turkish.

## Speed

Speed is the reason Recto is written in Rust. These values were measured on a laptop with an Intel Core Ultra 5 125H and a document of 477 pages.

| What | Measured |
|---|---|
| First page visible after the start | 0.13 seconds (median of 20 starts), about 0.25 seconds for the first start after booting |
| Scrolling | 120 frames per second |
| Searching all 477 pages | less than 0.1 seconds |

Reading the text in a scan takes about one second per page. It happens in the background and does not slow down scrolling.

## Privacy

Recto has no account and no telemetry, and it never connects to the internet. A web link in a document is shown with its full address before your browser opens it. Scripts inside a PDF are never run. Documents are opened and drawn in a separate process, which protects the window from damaged or malicious files.

## Installation

The packages are on the [release page](https://github.com/by-sunny/recto/releases/latest).

| System | File |
|---|---|
| Windows 10 and 11 | `…-setup.exe` installs Recto for your user account, `….zip` runs without installation |
| Debian, Ubuntu | `….deb` |
| Fedora, AlmaLinux | `….rpm` |
| Other Linux systems | `….AppImage`, or `….tar.gz` with an install script |
| macOS 12 or newer | `…-apple-silicon.dmg` or `…-intel.dmg` |

Installing Recto does not change which program opens your PDF files. The programs are not signed yet. Windows therefore shows a warning at the first start, and macOS asks you to allow Recto in the system settings under Privacy & Security. An AppImage has to be made executable once.

### Building it yourself

Recto needs a current stable version of [Rust](https://rustup.rs).

```sh
git clone https://github.com/by-sunny/recto
cd recto
cargo build --release -p recto
```

The program is then in `target/release`. On Debian and Ubuntu these packages are needed first:

```sh
sudo apt install pkg-config libfontconfig-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev
```

## Keyboard

| Keys | Action |
|---|---|
| <kbd>Ctrl</kbd> <kbd>F</kbd> | Search |
| <kbd>Ctrl</kbd> <kbd>E</kbd> | Show the annotation tools |
| <kbd>H</kbd>, <kbd>D</kbd>, <kbd>T</kbd>, <kbd>N</kbd>, <kbd>S</kbd> | Highlight, draw, text, note, signature |
| <kbd>F9</kbd> | Sidebar |
| <kbd>Ctrl</kbd> <kbd>L</kbd> | Go to a page |
| <kbd>Ctrl</kbd> <kbd>2</kbd>, <kbd>3</kbd> | Fit the width or the whole page |
| <kbd>Ctrl</kbd> <kbd>4</kbd> to <kbd>7</kbd> | Continuous, single page, two pages, two pages with a cover |
| <kbd>F5</kbd> | Presentation |

On macOS, use <kbd>⌘</kbd> instead of <kbd>Ctrl</kbd>. <kbd>F1</kbd> shows all shortcuts.

## Current state

Recto is young. It is tested on Linux and Windows with every change. On macOS every package is started on a real Mac automatically, but nobody has worked with it there for longer yet.

- Pages cannot be moved, deleted or merged yet. This is the next larger step.
- Totals that a form calculates with a script do not update, because Recto runs no scripts.
- Digital signatures are not checked. A signature placed with Recto is a picture, not a certificate.

If something looks or behaves wrong, please open an [issue](https://github.com/by-sunny/recto/issues). A file that shows the problem helps the most, provided that you may share it.

## How it is built

Recto consists of small crates that can be read and tested on their own.

| Crate | Task |
|---|---|
| `recto` | The window: glass, motion, tabs, tools and settings |
| `recto-document` | Opening files, contents, links and passwords |
| `recto-render` | Drawing pages in a separate process |
| `recto-text` | Selecting, copying and searching text |
| `recto-ocr` | Reading text in pictures |
| `recto-edit` | Annotations, forms, signatures and saving |
| `recto-print` | Printing |
| `recto-i18n` | The eight languages |

Pages are drawn by [hayro](https://github.com/LaurenzV/hayro), and the window is made with [GPUI](https://github.com/zed-industries/gpui). Text in pictures is read by the PP-OCR models of PaddlePaddle, which run on [rten](https://github.com/robertknight/rten). Recto would not exist without these projects.

## Contributing

Help is welcome, whether it is an idea, a bug report, a translation or code. The interface texts are in `crates/recto-i18n/languages`, and native speakers can improve them without knowing Rust. Please open an issue before you start on a larger change, so that nobody works on the same thing twice.

A change is ready when these commands pass:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets
cargo test --workspace
```

Everything you contribute is published under the licence of Recto.

## Licence

Recto is free software under the [GNU General Public License](LICENSE), version 3 or any later version. You may use, study, change and share it. Whoever passes on a changed version has to make its source code available under the same licence, so Recto and everything built from it stays open.

The licences of all included components are listed in the program under About.
