use super::Page;
use crate::arrangement::PageLayout;
use crate::lettering::{Face, Lettering};
use crate::preferences::{Appearance, OpeningZoom};
use gpui::{SharedString, Window};
use recto_i18n::Language;
use std::path::PathBuf;

pub const INSET: f32 = 12.0;
pub const CHECK_ROOM: f32 = 22.0;
pub const CHEVRON_ROOM: f32 = 16.0;
pub const SWITCH_WIDTH: f32 = 36.0;
pub const SWITCH_HEIGHT: f32 = 21.0;
pub const SEGMENT_HEIGHT: f32 = 26.0;
pub const SEGMENT_PADDING: f32 = 11.0;
pub const TRACK_WIDTH: f32 = 124.0;
pub const NAME_WIDTH: f32 = 178.0;
pub const FACT_LINE: f32 = 18.0;
pub const TEXT_LINE: f32 = 18.0;
const BETWEEN: f32 = 24.0;
const ROW: f32 = 32.0;
const FORM_ROW: f32 = 38.0;
const RULE: f32 = 10.5;
const KEYS_ROW: f32 = 26.0;
const HEADING: f32 = 30.0;
const FACT_PADDING: f32 = 7.0;
pub const FACE: Face = Face::PLAIN;
pub const LICENCE_FACE: Face = Face::PLAIN.sized(12.0);

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Open,
    OpenRecent(PathBuf),
    Save,
    SaveAs,
    SaveCopy,
    Print,
    ClearRecent,
    Show(Page),
    FitWidth,
    FitPage,
    ActualSize,
    Arrange(PageLayout),
    TurnLeft,
    TurnRight,
    DarkPages,
    FullScreen,
    HideControls,
    Present,
    Language(Option<Language>),
    Appearance(Appearance),
    Glass,
    Motion,
    OpeningZoom(OpeningZoom),
    OpeningLayout(PageLayout),
    Reopen,
    Name,
    Restore,
    Recognize,
    ForgetRecognized,
    ShowInFolder,
    Visit(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mark {
    #[default]
    None,
    Room,
    Switched(bool),
    Chosen(bool),
}

impl Mark {
    pub fn is_set(self) -> bool {
        matches!(self, Self::Switched(true) | Self::Chosen(true))
    }

    pub fn takes_room(self) -> bool {
        self != Self::None
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Rule,
    Space(f32),
    Row {
        label: SharedString,
        hint: SharedString,
        mark: Mark,
        goes_on: bool,
    },
    Switch {
        label: SharedString,
        on: bool,
    },
    Segments {
        label: SharedString,
        options: Vec<(SharedString, Act)>,
        chosen: usize,
    },
    Slider {
        label: SharedString,
        from: SharedString,
        to: SharedString,
        share: f32,
    },
    Name {
        label: SharedString,
    },
    Fact {
        label: SharedString,
        lines: Vec<SharedString>,
    },
    Keys {
        label: SharedString,
        keys: SharedString,
    },
    Heading(SharedString),
    Text {
        text: SharedString,
        face: Face,
        centered: bool,
        is_second: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub kind: Kind,
    pub act: Option<Act>,
    pub column: usize,
    pub is_form: bool,
}

impl Item {
    fn new(kind: Kind, act: Option<Act>) -> Self {
        Self {
            kind,
            act,
            column: 0,
            is_form: false,
        }
    }

    pub fn rule() -> Self {
        Self::new(Kind::Rule, None)
    }

    pub fn space(height: f32) -> Self {
        Self::new(Kind::Space(height), None)
    }

    pub fn row(label: impl Into<SharedString>, hint: impl Into<SharedString>, act: Act) -> Self {
        let kind = Kind::Row {
            label: label.into(),
            hint: hint.into(),
            mark: Mark::None,
            goes_on: matches!(act, Act::Show(_)),
        };
        Self::new(kind, Some(act))
    }

    pub fn switched(self, is_on: bool) -> Self {
        self.marked(Mark::Switched(is_on))
    }

    pub fn chosen(self, is_chosen: bool) -> Self {
        self.marked(Mark::Chosen(is_chosen))
    }

    pub fn indented(self) -> Self {
        self.marked(Mark::Room)
    }

    fn marked(self, mark: Mark) -> Self {
        let kind = match self.kind {
            Kind::Row {
                label,
                hint,
                goes_on,
                ..
            } => Kind::Row {
                label,
                hint,
                mark,
                goes_on,
            },
            other => other,
        };
        Self { kind, ..self }
    }

    pub fn note(label: impl Into<SharedString>) -> Self {
        let kind = Kind::Row {
            label: SharedString::default(),
            hint: label.into(),
            mark: Mark::None,
            goes_on: false,
        };
        Self::new(kind, None)
    }

    pub fn switch(label: impl Into<SharedString>, on: bool, act: Act) -> Self {
        let label = label.into();
        Self::new(Kind::Switch { label, on }, Some(act))
    }

    pub fn segments(
        label: impl Into<SharedString>,
        options: Vec<(SharedString, Act)>,
        chosen: usize,
    ) -> Self {
        let act = options.get(chosen).map(|(_, act)| act.clone());
        let kind = Kind::Segments {
            label: label.into(),
            options,
            chosen,
        };
        Self::new(kind, act)
    }

    pub fn slider(
        label: impl Into<SharedString>,
        (from, to): (&'static str, &'static str),
        share: f32,
        act: Act,
    ) -> Self {
        let kind = Kind::Slider {
            label: label.into(),
            from: from.into(),
            to: to.into(),
            share,
        };
        Self::new(kind, Some(act))
    }

    pub fn name(label: impl Into<SharedString>) -> Self {
        let label = label.into();
        Self::new(Kind::Name { label }, Some(Act::Name))
    }

    pub fn fact(label: impl Into<SharedString>, lines: Vec<SharedString>) -> Self {
        let label = label.into();
        Self::new(Kind::Fact { label, lines }, None)
    }

    pub fn keys(label: impl Into<SharedString>, keys: impl Into<SharedString>) -> Self {
        let kind = Kind::Keys {
            label: label.into(),
            keys: keys.into(),
        };
        Self::new(kind, None)
    }

    pub fn heading(text: impl Into<SharedString>) -> Self {
        Self::new(Kind::Heading(text.into()), None)
    }

    pub fn text(text: impl Into<SharedString>, face: Face, is_second: bool) -> Self {
        let kind = Kind::Text {
            text: text.into(),
            face,
            centered: false,
            is_second,
        };
        Self::new(kind, None)
    }

    pub fn centered(self) -> Self {
        let kind = match self.kind {
            Kind::Text {
                text,
                face,
                is_second,
                ..
            } => Kind::Text {
                text,
                face,
                centered: true,
                is_second,
            },
            other => other,
        };
        Self { kind, ..self }
    }

    pub fn in_column(self, column: usize) -> Self {
        Self { column, ..self }
    }

    pub fn in_form(self) -> Self {
        Self {
            is_form: true,
            ..self
        }
    }

    pub fn is_choosable(&self) -> bool {
        self.act.is_some()
    }

    pub fn height(&self) -> f32 {
        match &self.kind {
            Kind::Rule => RULE,
            Kind::Space(height) => *height,
            Kind::Row { .. }
            | Kind::Switch { .. }
            | Kind::Segments { .. }
            | Kind::Slider { .. }
            | Kind::Name { .. } => {
                if self.is_form {
                    FORM_ROW
                } else {
                    ROW
                }
            }
            Kind::Fact { lines, .. } => lines.len().max(1) as f32 * FACT_LINE + FACT_PADDING,
            Kind::Keys { .. } => KEYS_ROW,
            Kind::Heading(_) => HEADING,
            Kind::Text { face, .. } => (face.size * 1.45).max(TEXT_LINE),
        }
    }

    pub fn natural_width(&self, window: &Window) -> f32 {
        let width =
            |text: &SharedString, face| Lettering::shape(text.clone(), face, window).width();
        let content = match &self.kind {
            Kind::Rule | Kind::Space(_) | Kind::Fact { .. } => 0.0,
            Kind::Row {
                label,
                hint,
                mark,
                goes_on,
            } => {
                let room = if mark.takes_room() { CHECK_ROOM } else { 0.0 }
                    + if *goes_on { CHEVRON_ROOM } else { 0.0 };
                let between = if hint.is_empty() { 0.0 } else { BETWEEN };
                width(label, FACE) + between + width(hint, FACE) + room
            }
            Kind::Switch { label, .. } => width(label, FACE) + BETWEEN + SWITCH_WIDTH,
            Kind::Segments { label, options, .. } => {
                let options: f32 = options
                    .iter()
                    .map(|(option, _)| width(option, Face::STRONG) + SEGMENT_PADDING * 2.0)
                    .sum();
                width(label, FACE) + BETWEEN + options
            }
            Kind::Slider {
                label, from, to, ..
            } => {
                let ends = width(from, FACE) + width(to, FACE) + 20.0;
                width(label, FACE) + BETWEEN + ends + TRACK_WIDTH
            }
            Kind::Name { label } => width(label, FACE) + BETWEEN + NAME_WIDTH,
            Kind::Keys { label, keys } => width(label, FACE) + BETWEEN + width(keys, FACE),
            Kind::Heading(text) => width(text, Face::STRONG),
            Kind::Text { text, face, .. } => width(text, *face),
        };
        content + INSET * 2.0
    }

    pub fn spoken_label(&self) -> Option<SharedString> {
        match &self.kind {
            Kind::Row { label, hint, .. } if label.is_empty() => Some(hint.clone()),
            Kind::Row { label, .. }
            | Kind::Switch { label, .. }
            | Kind::Segments { label, .. }
            | Kind::Slider { label, .. }
            | Kind::Name { label }
            | Kind::Fact { label, .. }
            | Kind::Keys { label, .. }
            | Kind::Heading(label) => Some(label.clone()),
            Kind::Text { text, .. } => Some(text.clone()),
            Kind::Rule | Kind::Space(_) => None,
        }
    }
}

pub fn wrapped(
    text: &str,
    room: f32,
    face: Face,
    most: usize,
    window: &Window,
) -> Vec<SharedString> {
    let fits = |line: &str| Lettering::shape(line.to_owned(), face, window).width() <= room;
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if let Some(line) = lines.last_mut() {
            let longer = format!("{line} {word}");
            if fits(&longer) {
                *line = longer;
                continue;
            }
        }
        let mut rest = word;
        loop {
            if lines.len() > most {
                break;
            }
            if fits(rest) {
                lines.push(rest.to_owned());
                break;
            }
            let ends: Vec<_> = rest
                .char_indices()
                .map(|(index, _)| index)
                .skip(1)
                .collect();
            let fitting = ends.partition_point(|end| fits(&rest[..*end]));
            let Some(end) = ends.get(fitting.max(1) - 1) else {
                lines.push(rest.to_owned());
                break;
            };
            let end = rest[..*end]
                .rfind(['/', '\\'])
                .filter(|slash| *slash > 0)
                .map_or(*end, |slash| slash + 1);
            lines.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
        if lines.len() > most {
            break;
        }
    }
    if lines.len() > most {
        lines.truncate(most);
        if let Some(last) = lines.last_mut() {
            last.push('…');
        }
    }
    lines.into_iter().map(SharedString::from).collect()
}
