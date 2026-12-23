use super::{Choice, Entries, orientation_name};
use crate::compose::Composition;
use crate::job::{Failure, Job, Outcome, SentJob};
use crate::layout::{
    Delivery, Fit, Grid, GridOrder, Layout, PagesPerSheet, Sheet, Size, sensible_factor,
};
use crate::paper::{Margins, Paper};
use crate::printer::Orientation;
use std::path::PathBuf;

const MOST_REPEATED_COPIES: usize = 999;

pub(super) struct Order {
    pub composition: Composition,
    pub outcome: Outcome,
}

struct SettingsReader<'a> {
    entries: &'a Entries,
}

impl SettingsReader<'_> {
    fn text(&self, name: &str) -> Option<&str> {
        self.entries
            .get(name)
            .and_then(|value| <&str>::try_from(value).ok())
    }

    fn number(&self, name: &str) -> Option<f64> {
        let value = self.entries.get(name)?;
        f64::try_from(value)
            .ok()
            .or_else(|| self.text(name)?.trim().parse().ok())
            .filter(|number| number.is_finite())
    }

    fn names_a_printer_without_abilities(&self) -> bool {
        self.entries.contains_key("printer")
            && !self.entries.keys().any(|name| name.starts_with("cups-"))
    }

    fn is_on(&self, name: &str) -> bool {
        matches!(self.text(name), Some("true" | "yes"))
    }
}

impl Order {
    pub fn read(choice: &Choice, job: &Job, first_page: Size) -> Result<Self, Failure> {
        let settings = SettingsReader {
            entries: &choice.settings,
        };
        let target = settings.text("output-uri").and_then(path_of_file);
        let mut pages = chosen_pages(&settings, job);
        if pages.is_empty() {
            return Err(Failure::NoPages);
        }
        let number_up = settings
            .number("number-up")
            .map_or(1, |number| number as u32);
        let applied_by_system = settings.entries.contains_key("cups-number-up");
        let grid = if applied_by_system {
            Grid::default()
        } else {
            Grid {
                pages: PagesPerSheet::from_number(number_up),
                order: settings
                    .text("number-up-layout")
                    .map(GridOrder::from_name)
                    .unwrap_or_default(),
            }
        };
        if target.is_some() || settings.names_a_printer_without_abilities() {
            pages = arranged_copies(pages, &settings, grid.pages.count());
        }
        let layout = Layout {
            sheet: sheet_of(&choice.paper),
            orientation: chosen_orientation(choice, first_page),
            fit: Fit::WithinMargins,
            factor: sensible_factor(settings.number("scale").unwrap_or(100.0) / 100.0),
            delivery: if target.is_some() {
                Delivery::AsRead
            } else {
                Delivery::AsFed
            },
            grid,
        };
        let layout = match (&target, layout.sheet) {
            (Some(_), Some(sheet)) => Layout {
                sheet: Some(Sheet {
                    size: sheet.size,
                    margins: Margins::default(),
                }),
                ..layout
            },
            _ => layout,
        };
        Ok(Self {
            composition: Composition {
                pages,
                layout,
                quarter_turns: job.quarter_turns,
                annotations: job.annotations,
            },
            outcome: target.map_or_else(|| Outcome::Sent(SentJob::default()), Outcome::Saved),
        })
    }
}

fn chosen_pages(settings: &SettingsReader<'_>, job: &Job) -> Vec<usize> {
    let count = job.document.page_count();
    match settings.text("print-pages") {
        Some("current" | "selection") => vec![job.current_page.min(count.saturating_sub(1))],
        Some("ranges") => {
            let ranges = settings.text("page-ranges").unwrap_or_default();
            ranges
                .split(',')
                .filter_map(|range| read_range(range.trim(), count))
                .flatten()
                .collect()
        }
        _ => (0..count).collect(),
    }
}

fn read_range(range: &str, count: usize) -> Option<std::ops::Range<usize>> {
    let (first, last) = match range.split_once('-') {
        Some((first, "")) => (first.parse().ok()?, count),
        Some((first, last)) => (first.parse().ok()?, last.parse::<usize>().ok()?),
        None => (range.parse().ok()?, range.parse().ok()?),
    };
    Some(first..last.saturating_add(1).min(count))
}

fn arranged_copies(
    pages: Vec<usize>,
    settings: &SettingsReader<'_>,
    per_sheet: usize,
) -> Vec<usize> {
    let skipped = match settings.text("page-set") {
        Some("even") => Some(0),
        Some("odd") => Some(1),
        _ => None,
    };
    let mut sheets: Vec<&[usize]> = pages
        .chunks(per_sheet)
        .enumerate()
        .filter(|(index, _)| skipped.is_none_or(|skipped| index % 2 != skipped))
        .map(|(_, sheet)| sheet)
        .collect();
    if settings.is_on("reverse") {
        sheets.reverse();
    }
    let copies = settings
        .number("n-copies")
        .map_or(1, |copies| copies as usize);
    let copies = copies.clamp(1, MOST_REPEATED_COPIES);
    if settings.is_on("collate") || copies == 1 {
        sheets.concat().repeat(copies)
    } else {
        sheets
            .into_iter()
            .flat_map(|sheet| sheet.repeat(copies))
            .collect()
    }
}

fn chosen_orientation(choice: &Choice, first_page: Size) -> Orientation {
    let settings = SettingsReader {
        entries: &choice.settings,
    };
    let paper = SettingsReader {
        entries: &choice.paper,
    };
    let chosen = paper
        .text("Orientation")
        .or_else(|| settings.text("orientation"));
    match chosen {
        Some(name) if name.ends_with(orientation_name(first_page)) => Orientation::Automatic,
        Some(name) if name.ends_with("landscape") => Orientation::Landscape,
        Some(name) if name.ends_with("portrait") => Orientation::Portrait,
        _ => Orientation::Automatic,
    }
}

fn sheet_of(entries: &Entries) -> Option<Sheet> {
    let paper = SettingsReader { entries };
    let edge = |name: &str| {
        paper
            .number(name)
            .filter(|edge| *edge > 5.0 && *edge < 20_000.0)
    };
    let margin = |name: &str| paper.number(name).unwrap_or(0.0);
    let paper = Paper::new("", edge("Width")?, edge("Height")?).with_margins(Margins {
        left: margin("MarginLeft"),
        top: margin("MarginTop"),
        right: margin("MarginRight"),
        bottom: margin("MarginBottom"),
    });
    Some(Sheet::from(&paper))
}

fn path_of_file(uri: &str) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let encoded = uri.strip_prefix("file://")?.as_bytes();
    let mut path = Vec::with_capacity(encoded.len());
    let mut rest = encoded;
    while let Some((&byte, after)) = rest.split_first() {
        let digits = after
            .get(..2)
            .filter(|_| byte == b'%')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        if let Some(decoded) = digits {
            path.push(decoded);
            rest = &after[2..];
        } else {
            path.push(byte);
            rest = after;
        }
    }
    path.starts_with(b"/")
        .then(|| PathBuf::from(OsString::from_vec(path)))
}
