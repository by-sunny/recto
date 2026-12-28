use super::items::{Act, INSET, Item, LICENCE_FACE, wrapped};
use super::{Page, Sheet};
use crate::app::Recto;
use crate::app::start::folders_of;
use crate::arrangement::PageLayout;
use crate::facts::{Facts, millimetres_of_pixels};
use crate::glass::{CLEAREST, MOST_FROSTED};
use crate::lettering::Face;
use crate::preferences::{Appearance, OpeningZoom};
use crate::session::{Tab, title_of};
use crate::viewport::Fit;
use gpui::{Context, SharedString, Window};
use recto_i18n::Language;

const MOST_RECENT: usize = 10;
const NARROWEST_MENU: f32 = 224.0;
const NARROWEST_LIST: f32 = 300.0;
const WIDEST_LIST: f32 = 420.0;
const FORM_WIDTH: f32 = 384.0;
const FACTS_WIDTH: f32 = 400.0;
const ABOUT_WIDTH: f32 = 300.0;
const COMPONENTS_WIDTH: f32 = 380.0;
const LICENCE_WIDTH: f32 = 470.0;
const MOST_FACT_LINES: usize = 4;
const ROOM_FOR_TWO_COLUMNS: f32 = 640.0;
const ABOVE_NAME: f32 = 14.0;
const NAME_FACE: Face = Face::STRONG.sized(22.0);
const HINT_FACE: Face = Face::PLAIN.sized(12.0);
const MOST_HINT_LINES: usize = 4;
const BELOW_HINT: f32 = 6.0;
const REPOSITORY: &str = "https://github.com/by-sunny/recto";
const PROBLEMS: &str = "https://github.com/by-sunny/recto/issues";

pub(super) fn width_range(page: Page) -> (f32, f32) {
    match page {
        Page::Menu | Page::View => (NARROWEST_MENU, WIDEST_LIST),
        Page::Recent => (NARROWEST_LIST, WIDEST_LIST),
        Page::Settings => (FORM_WIDTH, 480.0),
        Page::Language | Page::OpeningZoom | Page::OpeningLayout => (NARROWEST_LIST, FORM_WIDTH),
        Page::Shortcuts => (NARROWEST_LIST, 360.0),
        Page::Info => (FACTS_WIDTH, FACTS_WIDTH),
        Page::About => (ABOUT_WIDTH, 420.0),
        Page::Components => (COMPONENTS_WIDTH, COMPONENTS_WIDTH),
        Page::Licence(_) => (LICENCE_WIDTH, LICENCE_WIDTH),
    }
}

pub(super) fn layout_name(texts: recto_i18n::Texts, layout: PageLayout) -> &'static str {
    match layout {
        PageLayout::Continuous => texts.view_continuous(),
        PageLayout::Single => texts.view_single_page(),
        PageLayout::Pairs => texts.view_two_pages(),
        PageLayout::PairsWithCover => texts.view_two_pages_cover(),
    }
}

fn zoom_name(texts: recto_i18n::Texts, zoom: OpeningZoom) -> &'static str {
    match zoom {
        OpeningZoom::ActualSize => texts.view_actual_size(),
        OpeningZoom::Width => texts.view_fit_width(),
        OpeningZoom::Page => texts.view_fit_page(),
    }
}

impl Recto {
    pub(super) fn title_of_page(&self, page: Page) -> Option<SharedString> {
        let texts = self.texts;
        let title = match page {
            Page::Menu => return None,
            Page::Recent => texts.file_open_recent(),
            Page::View => texts.menu_view(),
            Page::Settings => texts.settings_title(),
            Page::Language => texts.settings_language(),
            Page::OpeningZoom => texts.settings_default_zoom(),
            Page::OpeningLayout => texts.settings_default_layout(),
            Page::Shortcuts => texts.shortcuts_title(),
            Page::Info => texts.info_title(),
            Page::About if self.panel.returns() => "",
            Page::About => return None,
            Page::Components => texts.about_components(),
            Page::Licence(component) => {
                let name = self
                    .panel
                    .licences
                    .as_ref()
                    .and_then(|licences| licences.components.get(component))
                    .map(|component| component.name.clone())
                    .unwrap_or_default();
                return Some(name.into());
            }
        };
        Some(title.into())
    }

    pub(super) fn items_of(
        &mut self,
        page: Page,
        room: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<Item> {
        match page {
            Page::Menu => self.menu_items(),
            Page::Recent => self.recent_items(cx),
            Page::View => self.view_items(window),
            Page::Settings => self.settings_items(room, window, cx),
            Page::Language => self.language_items(),
            Page::OpeningZoom => OpeningZoom::ALL
                .map(|zoom| {
                    Item::row(zoom_name(self.texts, zoom), "", Act::OpeningZoom(zoom))
                        .chosen(self.preferences.opening_zoom == zoom)
                })
                .to_vec(),
            Page::OpeningLayout => PageLayout::ALL
                .map(|layout| {
                    let name = layout_name(self.texts, layout);
                    Item::row(name, "", Act::OpeningLayout(layout))
                        .chosen(self.preferences.opening_layout == layout)
                })
                .to_vec(),
            Page::Shortcuts => self.shortcut_items(room >= ROOM_FOR_TWO_COLUMNS),
            Page::Info => self.info_items(room, window),
            Page::About => self.about_items(room, window),
            Page::Components => self.component_items(),
            Page::Licence(component) => self.licence_items(component, room, window),
        }
    }

    fn menu_items(&self) -> Vec<Item> {
        let texts = self.texts;
        let mut items = vec![Item::row(texts.file_open(), self.keys("O"), Act::Open)];
        if !self.tabs.is_empty() {
            items.push(Item::row(
                texts.file_open_recent(),
                "",
                Act::Show(Page::Recent),
            ));
        }
        items.push(Item::rule());
        if self.has_document() {
            items.extend([
                Item::row(texts.file_save(), self.keys("S"), Act::Save),
                Item::row(texts.file_save_as(), self.keys_with_shift("S"), Act::SaveAs),
                Item::row(texts.file_save_copy(), "", Act::SaveCopy),
                Item::row(texts.print_open(), self.keys("P"), Act::Print),
                Item::rule(),
                Item::row(texts.menu_view(), "", Act::Show(Page::View)),
                Item::row(texts.view_presentation(), "F5", Act::Present),
                Item::row(texts.info_title(), "", Act::Show(Page::Info)),
                Item::rule(),
            ]);
        }
        items.extend([
            Item::row(texts.settings_title(), "", Act::Show(Page::Settings)),
            Item::row(texts.shortcuts_title(), "", Act::Show(Page::Shortcuts)),
            Item::row(texts.about_title(), "", Act::Show(Page::About)),
        ]);
        items
    }

    fn recent_items(&self, cx: &Context<Self>) -> Vec<Item> {
        let texts = self.texts;
        let documents = &crate::memory::Memory::history(cx).documents;
        if documents.is_empty() {
            return vec![Item::note(texts.file_recent_empty())];
        }
        let mut items: Vec<_> = documents
            .iter()
            .take(MOST_RECENT)
            .zip(folders_of(documents.iter().map(|document| &document.path)))
            .map(|(document, folder)| {
                Item::row(
                    title_of(&document.path),
                    folder,
                    Act::OpenRecent(document.path.clone()),
                )
            })
            .collect();
        items.push(Item::rule());
        items.push(Item::row(texts.file_recent_clear(), "", Act::ClearRecent));
        items
    }

    fn view_items(&self, window: &Window) -> Vec<Item> {
        let texts = self.texts;
        let Some(reader) = self.current_tab().and_then(Tab::reader) else {
            return Vec::new();
        };
        let fit = reader.viewport.fit();
        let is_actual = matches!(fit, Fit::Free | Fit::Automatic)
            && (reader.viewport.target_zoom() - 1.0).abs() < 1e-3;
        let layout = reader.pages.layout();
        let mut items = vec![
            Item::row(texts.view_fit_width(), self.keys("2"), Act::FitWidth)
                .chosen(fit == Fit::Width),
            Item::row(texts.view_fit_page(), self.keys("3"), Act::FitPage).chosen(fit == Fit::Page),
            Item::row(texts.view_actual_size(), self.keys("1"), Act::ActualSize).chosen(is_actual),
            Item::rule(),
        ];
        for (known, key) in PageLayout::ALL.into_iter().zip(["4", "5", "6", "7"]) {
            items.push(
                Item::row(
                    layout_name(texts, known),
                    self.keys(key),
                    Act::Arrange(known),
                )
                .chosen(known == layout),
            );
        }
        items.extend([
            Item::rule(),
            Item::row(
                texts.view_rotate_left(),
                self.keys_with_shift("R"),
                Act::TurnLeft,
            )
            .indented(),
            Item::row(texts.view_rotate_right(), self.keys("R"), Act::TurnRight).indented(),
            Item::rule(),
        ]);
        if self.is_dark(window) {
            items.push(
                Item::row(texts.view_dark_pages(), "", Act::DarkPages)
                    .switched(self.preferences.dark_pages),
            );
        }
        items.extend([
            Item::row(texts.view_full_screen(), "F11", Act::FullScreen)
                .switched(window.is_fullscreen()),
            Item::row(
                texts.view_hide_controls(),
                self.keys_with_shift("H"),
                Act::HideControls,
            )
            .indented(),
        ]);
        items
    }

    fn settings_items(&self, room: f32, window: &Window, cx: &Context<Self>) -> Vec<Item> {
        let texts = self.texts;
        let chosen = &self.preferences;
        let language = chosen
            .language
            .map_or(texts.settings_language_system(), Language::name);
        let appearances = Appearance::ALL.map(|appearance| {
            let name = match appearance {
                Appearance::System => texts.settings_appearance_system(),
                Appearance::Light => texts.settings_appearance_light(),
                Appearance::Dark => texts.settings_appearance_dark(),
            };
            (SharedString::from(name), Act::Appearance(appearance))
        });
        let frost = (chosen.frost - CLEAREST) / (MOST_FROSTED - CLEAREST);
        let mut items = vec![
            Item::row(
                texts.settings_language(),
                language,
                Act::Show(Page::Language),
            ),
            Item::segments(
                texts.settings_appearance(),
                appearances.to_vec(),
                chosen.appearance as usize,
            ),
            Item::switch(
                texts.settings_dark_pages(),
                chosen.dark_pages,
                Act::DarkPages,
            ),
            Item::slider(
                texts.settings_glass(),
                (texts.settings_glass_clear(), texts.settings_glass_frosted()),
                frost,
                Act::Glass,
            ),
            Item::switch(texts.settings_reduce_motion(), self.still, Act::Motion),
            Item::rule(),
            Item::row(
                texts.settings_default_zoom(),
                zoom_name(texts, chosen.opening_zoom),
                Act::Show(Page::OpeningZoom),
            ),
            Item::row(
                texts.settings_default_layout(),
                layout_name(texts, chosen.opening_layout),
                Act::Show(Page::OpeningLayout),
            ),
            Item::switch(texts.settings_reopen(), chosen.reopens, Act::Reopen),
            Item::name(texts.settings_author()),
            Item::rule(),
        ];
        items.extend(self.recognition_items(room, window));
        items.extend([
            Item::rule(),
            Item::row(texts.settings_restore(), "", Act::Restore),
        ]);
        if let Some(reason) = crate::keeper::Keeper::failure(cx) {
            items.push(Item::note(texts.settings_failed(&reason)));
        }
        items.into_iter().map(Item::in_form).collect()
    }

    fn recognition_items(&self, room: f32, window: &Window) -> Vec<Item> {
        let texts = self.texts;
        let room = room.min(FORM_WIDTH) - INSET * 2.0 - super::PADDING * 2.0;
        let hint = texts.settings_recognition_hint();
        let mut items = vec![Item::switch(
            texts.settings_recognition(),
            self.preferences.recognizes,
            Act::Recognize,
        )];
        items.extend(
            wrapped(hint, room, HINT_FACE, MOST_HINT_LINES, window)
                .into_iter()
                .map(|line| Item::text(line, HINT_FACE, true)),
        );
        items.extend([
            Item::space(BELOW_HINT),
            Item::row(
                texts.settings_recognition_forget(),
                "",
                Act::ForgetRecognized,
            ),
        ]);
        items
    }

    fn language_items(&self) -> Vec<Item> {
        let chosen = self.preferences.language;
        let system = Item::row(
            self.texts.settings_language_system(),
            Language::from_system().name(),
            Act::Language(None),
        )
        .chosen(chosen.is_none());
        let known = Language::ALL.into_iter().map(|language| {
            Item::row(language.name(), "", Act::Language(Some(language)))
                .chosen(chosen == Some(language))
        });
        [system, Item::rule()].into_iter().chain(known).collect()
    }

    fn shortcut_items(&self, in_two_columns: bool) -> Vec<Item> {
        let texts = self.texts;
        let line = |label: &'static str, keys: SharedString| Item::keys(label, keys);
        let files = [
            Item::heading(texts.shortcuts_files()),
            line(texts.file_open(), self.keys("O")),
            line(texts.file_new_window(), self.keys("N")),
            line(texts.file_save(), self.keys("S")),
            line(texts.file_save_as(), self.keys_with_shift("S")),
            line(texts.print_open(), self.keys("P")),
            line(texts.file_close_tab(), self.keys("W")),
            line(texts.file_reopen_tab(), self.keys_with_shift("T")),
            line(texts.file_next_tab(), self.control_keys(texts.key_tab())),
            line(texts.info_title(), self.keys("I")),
            line(texts.settings_title(), self.keys(",")),
            line(texts.menu_quit(), self.keys("Q")),
        ];
        let search = [
            Item::heading(texts.shortcuts_search()),
            line(texts.search_field(), self.keys("F")),
            line(texts.search_next(), "↓  F3".into()),
            line(
                texts.search_previous(),
                format!("↑  {}", self.shifted("F3")).into(),
            ),
        ];
        let annotating = [
            Item::heading(texts.shortcuts_annotating()),
            line(texts.annotate_start(), self.keys("E")),
            line(texts.annotate_highlight(), "H".into()),
            line(texts.annotate_underline(), "U".into()),
            line(texts.annotate_strike_out(), "K".into()),
            line(texts.annotate_squiggly(), "W".into()),
            line(texts.annotate_draw(), "D".into()),
            line(texts.annotate_text(), "T".into()),
            line(texts.annotate_note(), "N".into()),
            line(texts.annotate_signature(), "S".into()),
            line(texts.edit_undo(), self.keys("Z")),
            line(texts.edit_redo(), self.keys_with_shift("Z")),
        ];
        let reading = [
            Item::heading(texts.shortcuts_reading()),
            line(texts.page_next(), "→".into()),
            line(texts.page_previous(), "←".into()),
            line(texts.page_first(), texts.key_home().into()),
            line(texts.page_last(), texts.key_end().into()),
            line(texts.page_go_to(), self.keys("L")),
            line(texts.view_zoom_in(), self.keys("+")),
            line(texts.view_zoom_out(), self.keys("-")),
            line(texts.view_actual_size(), self.keys("1")),
            line(texts.view_fit_width(), self.keys("2")),
            line(texts.view_fit_page(), self.keys("3")),
            line(texts.view_layout(), self.keys("4 – 7")),
            line(texts.view_rotate_right(), self.keys("R")),
            line(texts.view_rotate_left(), self.keys_with_shift("R")),
            line(texts.text_select_all(), self.keys("A")),
            line(texts.text_copy(), self.keys("C")),
            line(texts.sidebar_show(), "F9".into()),
            line(texts.view_hide_controls(), self.keys_with_shift("H")),
            line(texts.view_full_screen(), "F11".into()),
            line(texts.view_presentation(), "F5".into()),
        ];
        let presenting = [
            Item::heading(texts.view_presentation()),
            line(texts.view_black_screen(), "B".into()),
        ];
        let column = usize::from(in_two_columns);
        let left = files.into_iter().chain(annotating);
        let right = reading.into_iter().chain(search).chain(presenting);
        left.chain(right.map(|item| item.in_column(column)))
            .collect()
    }

    fn info_items(&mut self, room: f32, window: &Window) -> Vec<Item> {
        let texts = self.texts;
        let Some((tab, reader)) = self
            .tabs
            .iter()
            .find(|tab| Some(tab.id) == self.current)
            .and_then(|tab| Some((tab, tab.reader()?)))
        else {
            return Vec::new();
        };
        if self
            .panel
            .facts
            .as_ref()
            .is_none_or(|(id, _)| *id != tab.id)
        {
            let facts = Facts::of(&reader.document, &tab.path);
            self.panel.facts = Some((tab.id, facts));
        }
        let Some((_, facts)) = &self.panel.facts else {
            return Vec::new();
        };
        let page = reader.pages.page(reader.page());
        let size = page.map(|extent| {
            texts.info_page_dimensions(
                millimetres_of_pixels(extent.width) as usize,
                millimetres_of_pixels(extent.height) as usize,
            )
        });
        let folder = facts.folder.to_string_lossy();
        let entries = [
            (texts.info_file(), Some(facts.file.clone())),
            (texts.info_folder(), Some(crate::facts::harmless(&folder))),
            (texts.info_size(), Some(texts.file_size(reader.file_size()))),
            (
                texts.sidebar_pages(),
                Some(reader.pages.page_count().to_string()),
            ),
            (texts.info_page_size(), size),
            (texts.info_document_title(), facts.title.clone()),
            (texts.info_author(), facts.author.clone()),
            (texts.info_subject(), facts.subject.clone()),
            (texts.info_keywords(), facts.keywords.clone()),
            (
                texts.info_created(),
                facts.created.and_then(|moment| texts.date_time(moment)),
            ),
            (
                texts.info_modified(),
                facts.changed.and_then(|moment| texts.date_time(moment)),
            ),
            (texts.info_program(), facts.program.clone()),
            (texts.info_producer(), facts.producer.clone()),
            (
                texts.info_version(),
                Some(facts.version.clone()).filter(|version| !version.is_empty()),
            ),
            (
                texts.info_encryption(),
                tab.is_protected
                    .then(|| texts.info_encryption_password().to_owned()),
            ),
            (
                texts.info_signature(),
                reader
                    .facts
                    .as_ref()
                    .is_some_and(|facts| facts.signatures.is_signed())
                    .then(|| texts.info_signature_unchecked().to_owned()),
            ),
        ];
        let shown: Vec<_> = entries
            .into_iter()
            .filter_map(|(label, value)| Some((label, value?)))
            .collect();
        let labels = shown.iter().map(|(label, _)| *label);
        let column = Sheet::fact_column(labels, window);
        let room = room.min(FACTS_WIDTH) - INSET * 2.0 - column - super::PADDING * 2.0;
        let mut items: Vec<_> = shown
            .into_iter()
            .map(|(label, value)| {
                let lines = wrapped(&value, room, super::items::FACE, MOST_FACT_LINES, window);
                Item::fact(label, lines)
            })
            .collect();
        items.push(Item::rule());
        items.push(Item::row(
            texts.file_show_in_folder(),
            "",
            Act::ShowInFolder,
        ));
        items
    }

    fn about_items(&self, room: f32, window: &Window) -> Vec<Item> {
        let texts = self.texts;
        let room = room.min(ABOUT_WIDTH) - INSET * 2.0 - super::PADDING * 2.0;
        let version = texts.about_version(env!("CARGO_PKG_VERSION"));
        let above = if self.panel.returns() {
            0.0
        } else {
            ABOVE_NAME
        };
        let mut items = vec![
            Item::space(above),
            Item::text("Recto", NAME_FACE, false).centered(),
            Item::text(version, Face::PLAIN, true).centered(),
            Item::space(10.0),
        ];
        items.extend(
            wrapped(texts.about_license(), room, Face::PLAIN, 4, window)
                .into_iter()
                .map(|line| Item::text(line, Face::PLAIN, true).centered()),
        );
        items.extend([
            Item::space(8.0),
            Item::rule(),
            Item::row(texts.about_components(), "", Act::Show(Page::Components)),
            Item::row(texts.about_source(), "", Act::Visit(REPOSITORY)),
            Item::row(texts.about_report(), "", Act::Visit(PROBLEMS)),
        ]);
        items
    }

    fn component_items(&mut self) -> Vec<Item> {
        let licences = self
            .panel
            .licences
            .get_or_insert_with(crate::licences::read);
        licences
            .components
            .iter()
            .enumerate()
            .map(|(index, component)| {
                let name = format!("{} {}", component.name, component.version);
                let licence = component.licence.clone();
                Item::row(name, licence, Act::Show(Page::Licence(index)))
            })
            .collect()
    }

    fn licence_items(&mut self, component: usize, room: f32, window: &Window) -> Vec<Item> {
        if self
            .panel
            .licence_lines
            .as_ref()
            .is_none_or(|(known, _)| *known != component)
        {
            let room = room.min(LICENCE_WIDTH) - INSET * 2.0 - super::PADDING * 2.0;
            let licences = self
                .panel
                .licences
                .get_or_insert_with(crate::licences::read);
            let text = licences
                .components
                .get(component)
                .and_then(|component| licences.texts.get(component.text))
                .map(String::as_str)
                .unwrap_or_default();
            let mut lines = Vec::new();
            for paragraph in text.split("\n\n") {
                if !lines.is_empty() {
                    lines.push(SharedString::default());
                }
                lines.extend(wrapped(paragraph, room, LICENCE_FACE, usize::MAX, window));
            }
            self.panel.licence_lines = Some((component, lines));
        }
        self.panel
            .licence_lines
            .as_ref()
            .map(|(_, lines)| {
                lines
                    .iter()
                    .map(|line| Item::text(line.clone(), LICENCE_FACE, false))
                    .collect()
            })
            .unwrap_or_default()
    }
}
