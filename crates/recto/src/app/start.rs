use super::Recto;
use super::frame::Scene;
use super::parts::{Touchable, drawing, place};
use crate::chrome::Rect;
use crate::controls::Control;
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::memory::Memory;
use crate::motion::{mix, unit};
use crate::session::title_of;
use crate::theme::laid_over;
use gpui::{AnyElement, App, Context, Role, SharedString, Window, fill, prelude::*, px};
use std::borrow::Cow;
use std::path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf, Prefix};

const MOST_ROWS: usize = 7;
const WIDTH: f32 = 420.0;
const ROW: f32 = 34.0;
const HEADING: f32 = 34.0;
const ABOVE: f32 = 40.0;
const INSET: f32 = 12.0;
const RADIUS: f32 = 10.0;
const CLOSE: f32 = 22.0;
const LEAST_AROUND: f32 = 70.0;
const MOST_COMPARED: usize = 10;
const MOST_LEVELS: usize = 4;

fn name_of_drive(drive: Prefix<'_>) -> Cow<'_, str> {
    match drive {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            format!("{}:", char::from(letter)).into()
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
            r"\\{}\{}",
            server.to_string_lossy(),
            share.to_string_lossy()
        )
        .into(),
        Prefix::Verbatim(name) | Prefix::DeviceNS(name) => name.to_string_lossy(),
    }
}

fn folder_of(path: &Path, levels: usize) -> SharedString {
    let folders: Vec<_> = path
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .filter_map(|part| match part {
            Component::Prefix(drive) => Some(name_of_drive(drive.kind())),
            Component::Normal(name) => Some(name.to_string_lossy()),
            _ => None,
        })
        .collect();
    let shown = &folders[folders.len().saturating_sub(levels)..];
    crate::facts::harmless(&shown.join(MAIN_SEPARATOR_STR)).into()
}

pub(super) fn folders_of<'a>(paths: impl Iterator<Item = &'a PathBuf>) -> Vec<SharedString> {
    let paths: Vec<_> = paths.take(MOST_COMPARED).collect();
    let looks_like = |path: &Path, other: &Path, levels: usize| {
        path != other
            && path.file_name() == other.file_name()
            && folder_of(path, levels) == folder_of(other, levels)
    };
    paths
        .iter()
        .map(|path| {
            let levels = (1..MOST_LEVELS)
                .find(|levels| !paths.iter().any(|other| looks_like(path, other, *levels)))
                .unwrap_or(MOST_LEVELS);
            folder_of(path, levels)
        })
        .collect()
}

impl Recto {
    fn recent_rows(&self, room: f32, cx: &App) -> usize {
        if !self.tabs.is_empty() {
            return 0;
        }
        let known = Memory::history(cx).documents.len().min(MOST_ROWS);
        let fitting = ((room - ABOVE - HEADING - LEAST_AROUND) / ROW).max(0.0) as usize;
        known.min(fitting)
    }

    pub(super) fn recent_height(&self, room: f32, cx: &App) -> f32 {
        match self.recent_rows(room, cx) {
            0 => 0.0,
            rows => ABOVE + HEADING + rows as f32 * ROW,
        }
    }

    pub(super) fn recent_documents(
        &mut self,
        top: f32,
        room: f32,
        scene: &Scene,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let rows = self.recent_rows(room, cx);
        if rows == 0 {
            return None;
        }
        let paths: Vec<PathBuf> = Memory::history(cx)
            .documents
            .iter()
            .take(rows)
            .map(|document| document.path.clone())
            .collect();
        let palette = scene.palette;
        let width = WIDTH.min(scene.room.width - 40.0);
        let area = Rect::new(
            (scene.room.width - width) / 2.0,
            top + ABOVE,
            width,
            HEADING + rows as f32 * ROW,
        );
        let heading = Lettering::shape(self.texts.welcome_recent(), Face::STRONG, window);
        let clear = self.texts.file_recent_clear();
        let clear_text = Lettering::shape(clear, Face::PLAIN, window);
        let clear_width = clear_text.width() + INSET * 2.0;
        let clear = Touchable {
            rect: Rect::new(width - clear_width, 2.0, clear_width, HEADING - 6.0),
            radius: RADIUS,
            tip: false,
            contained: true,
            ..Touchable::round(Control::ClearRecent, clear, 0.0, 0.0)
        };
        let clear = self.touchable(
            clear,
            move |bounds, feel, window, _| {
                let left = bounds.left() + px(INSET);
                let color = crate::theme::blend(palette.second, palette.ink, feel.warmth);
                clear_text.paint(left, bounds.center().y, Ink::new(color), window);
            },
            window,
            cx,
        );
        let mut documents = Vec::new();
        for (index, (path, folder)) in paths.iter().zip(folders_of(paths.iter())).enumerate() {
            let rect = Rect::new(0.0, HEADING + index as f32 * ROW, width, ROW);
            let names = (title_of(path), folder);
            documents.push(self.recent_document(index, names, rect, scene, window, cx));
        }
        Some(
            place(area)
                .id("recent")
                .role(Role::List)
                .aria_label(self.texts.welcome_recent())
                .opacity(unit(self.chrome.notice.value() * 1.6))
                .child(drawing(move |bounds, window, _| {
                    let left = bounds.left() + px(INSET);
                    let middle = bounds.top() + px(HEADING / 2.0 - 1.0);
                    heading.paint(left, middle, Ink::new(palette.ink), window);
                }))
                .child(clear)
                .children(documents)
                .into_any_element(),
        )
    }

    fn recent_document(
        &mut self,
        index: usize,
        (title, folder): (SharedString, SharedString),
        rect: Rect,
        scene: &Scene,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = scene.palette;
        let name = Lettering::shape(title.clone(), Face::PLAIN, window);
        let place_name = Lettering::shape(folder.clone(), Face::PLAIN, window);
        let over = self
            .controls
            .warmth(Control::RecentDocument(index))
            .max(self.controls.warmth(Control::ForgetRecent(index)));
        let what = Touchable {
            role: Role::ListItem,
            rect,
            radius: RADIUS,
            glow: false,
            contained: true,
            ..Touchable::round(Control::RecentDocument(index), title.clone(), 0.0, 0.0)
        }
        .hinted(folder);
        let what = Touchable { tip: false, ..what };
        let row = self.touchable(
            what,
            move |bounds, feel, window, _| {
                let strength = if feel.pressed {
                    crate::theme::faded(palette.press, 1.0)
                } else {
                    crate::theme::faded(palette.hover, over)
                };
                window.paint_quad(fill(bounds, strength).corner_radii(px(RADIUS)));
                let middle = bounds.center().y;
                let right = bounds.right() - px(INSET + mix(0.0, CLOSE, over));
                let whole = bounds.size.width.as_f32() - INSET * 2.0 - CLOSE * over;
                let most = (whole * 0.4).max(whole - name.width() - 28.0);
                let shown = place_name.width().min(most);
                let mut pen = Ink::new(palette.second);
                if place_name.width() > most {
                    pen = pen.fading(most, 18.0);
                }
                place_name.paint(right - px(shown), middle, pen, window);
                let room = whole - shown - 16.0;
                let mut pen = Ink::new(palette.ink);
                if name.width() > room {
                    pen = pen.fading(room, 18.0);
                }
                name.paint(bounds.left() + px(INSET), middle, pen, window);
            },
            window,
            cx,
        );
        let forget = Touchable {
            rect: Rect::new(
                rect.width - CLOSE - 6.0,
                (rect.height - CLOSE) / 2.0,
                CLOSE,
                CLOSE,
            ),
            radius: CLOSE / 2.0,
            ..Touchable::round(
                Control::ForgetRecent(index),
                self.texts.file_recent_forget(),
                0.0,
                0.0,
            )
        };
        let forget = self.touchable(
            forget,
            move |bounds, _, window, _| {
                Stamp {
                    flow: over,
                    scale: 0.62,
                    opacity: over,
                    ..Stamp::new(Icon::Close, laid_over(palette.ink, palette.canvas))
                }
                .paint(bounds.center(), window);
            },
            window,
            cx,
        );
        row.child(forget).into_any_element()
    }

    pub(super) fn recent_path(&self, index: usize, cx: &App) -> Option<PathBuf> {
        let documents = &Memory::history(cx).documents;
        documents.get(index).map(|document| document.path.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders(paths: &[&str]) -> Vec<SharedString> {
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        folders_of(paths.iter())
    }

    #[test]
    fn files_of_the_same_name_are_told_apart_by_their_folders() {
        let (paths, wanted) = if cfg!(windows) {
            (
                [
                    r"C:\Scans\a.pdf",
                    r"D:\Scans\a.pdf",
                    r"\\server\Ablage\a.pdf",
                    r"C:\Scans\b.pdf",
                ],
                [r"C:\Scans", r"D:\Scans", r"\\server\Ablage", "Scans"],
            )
        } else {
            (
                [
                    "/one/Scans/a.pdf",
                    "/two/Scans/a.pdf",
                    "/a.pdf",
                    "/one/Scans/b.pdf",
                ],
                ["one/Scans", "two/Scans", "", "Scans"],
            )
        };
        assert_eq!(folders(&paths), wanted);
    }

    #[test]
    fn drives_have_the_names_that_windows_shows() {
        let (server, share) = ("server".as_ref(), "Ablage".as_ref());
        assert_eq!(name_of_drive(Prefix::Disk(b'D')), "D:");
        assert_eq!(name_of_drive(Prefix::VerbatimDisk(b'D')), "D:");
        assert_eq!(
            name_of_drive(Prefix::UNC(server, share)),
            r"\\server\Ablage"
        );
        assert_eq!(
            name_of_drive(Prefix::VerbatimUNC(server, share)),
            r"\\server\Ablage"
        );
    }
}
