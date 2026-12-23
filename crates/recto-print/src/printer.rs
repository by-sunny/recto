use crate::job::Job;
use crate::layout::{Delivery, Layout};
use crate::pages::Pages;
use crate::paper::Paper;
use kurbo::Rect;

#[derive(Debug, Clone, PartialEq)]
pub struct Printer {
    pub id: String,
    pub name: String,
    pub location: Option<String>,
    pub is_default: bool,
    pub state: PrinterState,
    pub abilities: Abilities,
    pub(crate) address: PrinterAddress,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PrinterAddress {
    Installed { uri: String },
    Nearby { device: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterState {
    Ready,
    Busy,
    Paused,
    RefusesJobs,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Abilities {
    pub papers: Vec<Paper>,
    pub default_paper: usize,
    pub color: bool,
    pub choose_grayscale: bool,
    pub usually_grayscale: bool,
    pub double_sided: bool,
    pub usually_double_sided: bool,
    pub most_copies: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    #[default]
    Automatic,
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Scaling {
    #[default]
    FitToPaper,
    Percent(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub pages: Pages,
    pub copies: u32,
    pub paper: Paper,
    pub orientation: Orientation,
    pub scaling: Scaling,
    pub double_sided: bool,
    pub grayscale: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetView {
    pub width: f64,
    pub height: f64,
    pub page: PageOnSheet,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageOnSheet {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Printer {
    pub fn is_connected(&self) -> bool {
        matches!(self.address, PrinterAddress::Installed { .. })
    }

    #[doc(hidden)]
    pub fn pretended(name: &str, is_connected: bool, abilities: Abilities) -> Self {
        let address = if is_connected {
            PrinterAddress::Installed { uri: String::new() }
        } else {
            PrinterAddress::Nearby {
                device: String::new(),
            }
        };
        Self {
            id: name.replace(' ', "_"),
            name: name.to_owned(),
            location: None,
            is_default: false,
            state: PrinterState::Ready,
            abilities,
            address,
        }
    }
}

impl Settings {
    pub fn view_of(&self, job: &Job, page: usize) -> SheetView {
        let layout = Layout {
            delivery: Delivery::AsRead,
            ..Layout::on_paper(&self.paper, self.orientation, self.scaling)
        };
        let size = job.page_size(page);
        let arranged = layout.arrange(&[size]);
        let whole = Rect::new(0.0, 0.0, size.width, size.height);
        let area = arranged
            .places
            .first()
            .map_or(Rect::ZERO, |place| place.transform_rect_bbox(whole));
        SheetView {
            width: arranged.size.width,
            height: arranged.size.height,
            page: PageOnSheet {
                left: area.x0,
                top: arranged.size.height - area.y1,
                width: area.width(),
                height: area.height(),
            },
        }
    }

    pub fn suited_to(printer: &Printer, job: &Job) -> Self {
        Self {
            pages: Pages::All,
            copies: 1,
            paper: suited_paper(&printer.abilities, job).unwrap_or_else(Paper::a4),
            orientation: Orientation::Automatic,
            scaling: Scaling::FitToPaper,
            double_sided: printer.abilities.usually_double_sided,
            grayscale: printer.abilities.usually_grayscale,
        }
    }
}

fn suited_paper(abilities: &Abilities, job: &Job) -> Option<Paper> {
    let papers = &abilities.papers;
    let default = papers.get(abilities.default_paper).or(papers.first())?;
    let is_loaded = |paper: &&Paper| paper.loaded && !paper.borderless;
    if default.loaded || !papers.iter().any(|paper| paper.loaded) {
        return Some(default.clone());
    }
    let page = job.page_size(job.current_page);
    let same_size = papers
        .iter()
        .filter(is_loaded)
        .find(|paper| paper.has_size_of(page));
    same_size
        .or_else(|| papers.iter().find(is_loaded))
        .or(Some(default))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::shapes_and_turns;

    fn abilities(papers: &[(&str, bool)], default_paper: usize) -> Abilities {
        Abilities {
            papers: papers
                .iter()
                .map(|(id, loaded)| Paper {
                    loaded: *loaded,
                    ..Paper::from_standard_name(id).unwrap()
                })
                .collect(),
            default_paper,
            color: false,
            choose_grayscale: false,
            usually_grayscale: false,
            double_sided: false,
            usually_double_sided: false,
            most_copies: 1,
        }
    }

    fn chosen(papers: &[(&str, bool)], default_paper: usize) -> Option<String> {
        let job = Job::new(shapes_and_turns().document(), "Test");
        suited_paper(&abilities(papers, default_paper), &job).map(|paper| paper.id)
    }

    const A4: &str = "iso_a4_210x297mm";
    const A5: &str = "iso_a5_148x210mm";
    const LETTER: &str = "na_letter_8.5x11in";

    #[test]
    fn the_paper_of_the_printer_wins_unless_it_is_not_loaded() {
        assert_eq!(
            chosen(&[(A4, false), (LETTER, false)], 1).as_deref(),
            Some(LETTER)
        );
        assert_eq!(
            chosen(&[(A4, true), (LETTER, true)], 1).as_deref(),
            Some(LETTER)
        );
        assert_eq!(
            chosen(&[(A5, true), (A4, true), (LETTER, false)], 2).as_deref(),
            Some(A4)
        );
        assert_eq!(
            chosen(&[(A5, true), (A4, false), (LETTER, false)], 2).as_deref(),
            Some(A5)
        );
        assert_eq!(chosen(&[(A4, false)], 7).as_deref(), Some(A4));
        assert_eq!(chosen(&[], 0), None);
    }
}
