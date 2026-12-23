use super::Page;
use super::Recto;
use super::edit::saving::quit_when_all_agree;
use crate::actions::{
    ActualSize, CloseTab, CopySelection, Escape, Find, FindNext, FindPrevious, FirstPage, FitPage,
    FitWidth, FocusNext, FocusPrevious, GoToPage, HidePointer, LastPage, MoveTabBack,
    MoveTabForward, NewWindow, NextPage, NextSlide, NextTab, OpenFile, Present, PreviousPage,
    PreviousSlide, PreviousTab, Print, Quit, ReopenTab, ScreenDown, ScreenUp, ScrollDown,
    ScrollLeft, ScrollRight, ScrollUp, SelectAllText, ShowContinuous, ShowInfo, ShowSettings,
    ShowShortcuts, ShowSinglePage, ShowTwoPages, ShowTwoPagesWithCover, ToggleBlack,
    ToggleControls, ToggleFullScreen, ToggleMarkup, ToggleMenu, ToggleSidebar, TurnLeft, TurnRight,
    ZoomIn, ZoomOut,
};
use crate::arrangement::PageLayout;
use crate::chrome::Mode;
use crate::controls::Control;
use crate::field::{Field, FieldEvent};
use crate::memory::Memory;
use crate::session::Reader;
use crate::viewport::{Fit, Spot, ZOOM_STEP};
use gpui::{Context, Div, Entity, Focusable, Window, prelude::*};
use recto_document::Target;

const LINE_SCROLL: f64 = 60.0;
const SCREEN_OVERLAP: f64 = 48.0;

impl Recto {
    pub(super) fn listen_to_actions(&self, root: Div, cx: &mut Context<Self>) -> Div {
        root.on_action(cx.listener(|app, _: &OpenFile, window, cx| app.choose_files(window, cx)))
            .on_action(cx.listener(|app, _: &CloseTab, window, cx| app.close_current(window, cx)))
            .on_action(cx.listener(|app, _: &ReopenTab, window, cx| app.reopen(window, cx)))
            .on_action(cx.listener(|app, _: &NextTab, window, cx| app.step_tab(1, window, cx)))
            .on_action(cx.listener(|app, _: &PreviousTab, window, cx| app.step_tab(-1, window, cx)))
            .on_action(cx.listener(|app, _: &MoveTabForward, _, cx| app.shift_tab(1, cx)))
            .on_action(cx.listener(|app, _: &MoveTabBack, _, cx| app.shift_tab(-1, cx)))
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.defer(quit_when_all_agree)))
            .on_action(cx.listener(|app, _: &Find, window, cx| app.start_search(window, cx)))
            .on_action(cx.listener(|app, _: &FindNext, window, cx| app.step_hit(1, window, cx)))
            .on_action(
                cx.listener(|app, _: &FindPrevious, window, cx| app.step_hit(-1, window, cx)),
            )
            .on_action(cx.listener(|app, _: &ZoomIn, _, cx| app.zoom_by(ZOOM_STEP, cx)))
            .on_action(cx.listener(|app, _: &ZoomOut, _, cx| app.zoom_by(1.0 / ZOOM_STEP, cx)))
            .on_action(cx.listener(|app, _: &ActualSize, _, cx| app.actual_size(cx)))
            .on_action(cx.listener(|app, _: &FitWidth, _, cx| app.fit_width(cx)))
            .on_action(cx.listener(|app, _: &FitPage, _, cx| app.fit(Fit::Page, cx)))
            .on_action(cx.listener(|app, _: &ShowContinuous, _, cx| {
                app.arrange_pages(PageLayout::Continuous, cx);
            }))
            .on_action(cx.listener(|app, _: &ShowSinglePage, _, cx| {
                app.arrange_pages(PageLayout::Single, cx);
            }))
            .on_action(cx.listener(|app, _: &ShowTwoPages, _, cx| {
                app.arrange_pages(PageLayout::Pairs, cx);
            }))
            .on_action(cx.listener(|app, _: &ShowTwoPagesWithCover, _, cx| {
                app.arrange_pages(PageLayout::PairsWithCover, cx);
            }))
            .on_action(
                cx.listener(|app, _: &TurnLeft, window, cx| app.turn_view(false, window, cx)),
            )
            .on_action(
                cx.listener(|app, _: &TurnRight, window, cx| app.turn_view(true, window, cx)),
            )
            .on_action(cx.listener(|_, _: &NewWindow, _, cx| {
                cx.defer(|cx| crate::launch::open_new_window(Vec::new(), cx));
            }))
            .on_action(cx.listener(|app, _: &Print, window, cx| app.print_document(window, cx)))
            .on_action(cx.listener(|app, _: &Present, window, cx| app.present(window, cx)))
            .on_action(cx.listener(|app, _: &NextSlide, _, cx| app.step_slide(1, cx)))
            .on_action(cx.listener(|app, _: &PreviousSlide, _, cx| app.step_slide(-1, cx)))
            .on_action(cx.listener(|app, _: &ToggleBlack, _, cx| app.toggle_black(cx)))
            .on_action(|_: &HidePointer, _, _| ())
            .on_action(cx.listener(|app, _: &ShowSettings, window, cx| {
                app.toggle_panel(Page::Settings, window, cx);
            }))
            .on_action(cx.listener(|app, _: &ToggleMenu, window, cx| app.toggle_menu(window, cx)))
            .on_action(cx.listener(|app, _: &ShowShortcuts, window, cx| {
                app.toggle_panel(Page::Shortcuts, window, cx);
            }))
            .on_action(cx.listener(|app, _: &ShowInfo, window, cx| {
                if app.has_document() {
                    app.toggle_panel(Page::Info, window, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &NextPage, _, cx| app.turn_pages(1, cx)))
            .on_action(cx.listener(|app, _: &PreviousPage, _, cx| app.turn_pages(-1, cx)))
            .on_action(cx.listener(|app, _: &FirstPage, _, cx| app.go_to_page(0, cx)))
            .on_action(cx.listener(|app, _: &LastPage, _, cx| app.go_to_page(usize::MAX, cx)))
            .on_action(cx.listener(|app, _: &ScrollDown, _, cx| app.roll(0.0, LINE_SCROLL, cx)))
            .on_action(cx.listener(|app, _: &ScrollUp, _, cx| app.roll(0.0, -LINE_SCROLL, cx)))
            .on_action(cx.listener(|app, _: &ScrollRight, _, cx| app.roll(LINE_SCROLL, 0.0, cx)))
            .on_action(cx.listener(|app, _: &ScrollLeft, _, cx| app.roll(-LINE_SCROLL, 0.0, cx)))
            .on_action(cx.listener(|app, _: &ScreenDown, _, cx| app.turn_screens(1.0, cx)))
            .on_action(cx.listener(|app, _: &ScreenUp, _, cx| app.turn_screens(-1.0, cx)))
            .on_action(
                cx.listener(|app, _: &GoToPage, window, cx| app.edit_page_number(window, cx)),
            )
            .on_action(cx.listener(|app, _: &ToggleSidebar, _, cx| app.toggle_side(cx)))
            .on_action(
                cx.listener(|app, _: &ToggleMarkup, window, cx| app.toggle_markup(window, cx)),
            )
            .on_action(cx.listener(|app, _: &ToggleControls, _, cx| {
                app.hide_controls(!app.controls_hidden, cx);
            }))
            .on_action(cx.listener(|_, _: &ToggleFullScreen, window, _| window.toggle_fullscreen()))
            .on_action(cx.listener(|app, _: &CopySelection, _, cx| app.copy_selection(cx)))
            .on_action(cx.listener(|app, _: &SelectAllText, _, cx| app.select_all_text(cx)))
            .on_action(cx.listener(|app, _: &Escape, window, cx| app.escape(window, cx)))
            .on_action(cx.listener(|app, _: &FocusNext, window, cx| {
                if app.enter_form(true, window, cx) {
                    return;
                }
                app.shows_page_focus = true;
                app.stir(cx);
                window.focus_next(cx);
            }))
            .on_action(cx.listener(|app, _: &FocusPrevious, window, cx| {
                if app.enter_form(false, window, cx) {
                    return;
                }
                app.shows_page_focus = true;
                app.stir(cx);
                window.focus_prev(cx);
            }))
    }

    pub(super) fn press(&mut self, control: Control, window: &mut Window, cx: &mut Context<Self>) {
        self.stir(cx);
        if !Self::is_panel_control(control) {
            self.close_menu(cx);
        }
        match control {
            Control::Sidebar => self.toggle_side(cx),
            Control::Tab(id) => self.activate(id, window, cx),
            Control::CloseTab(id) => self.close(id, window, cx),
            Control::Search => self.start_search(window, cx),
            Control::Pen => self.toggle_markup(window, cx),
            Control::More => self.toggle_menu(window, cx),
            Control::PreviousHit => self.step_hit(-1, window, cx),
            Control::NextHit => self.step_hit(1, window, cx),
            Control::CloseSearch => self.set_mode(Mode::Read, window, cx),
            Control::PageNumber => self.edit_page_number(window, cx),
            Control::ZoomOut => self.zoom_by(1.0 / ZOOM_STEP, cx),
            Control::ZoomIn => self.zoom_by(ZOOM_STEP, cx),
            Control::Tool(tool) => {
                self.pick_tool(tool, window, cx);
            }
            Control::Shade(shade) => {
                self.pick_shade(shade, window, cx);
            }
            Control::Undo => self.step_back(window, cx),
            Control::Entry(index) => self.choose_entry(index, window, cx),
            Control::Segment(index, option) => self.choose_segment(index, option, window, cx),
            Control::Back => self.leave_page(window, cx),
            Control::Window(button) => self.press_window_button(button, window, cx),
            Control::MarkWith(shade) => self.highlight_selection(shade, cx),
            Control::Edit(control) => self.press_edit(control, window, cx),
            Control::Print(control) => self.press_print(control, window, cx),
            Control::CopySelection => self.copy_selection(cx),
            Control::ShowPages => self.show_side(super::SideView::Pages, cx),
            Control::ShowContents => self.show_side(super::SideView::Contents, cx),
            Control::Thumbnail(page) => self.go_to_page(page, cx),
            Control::Section(row) => self.follow_section(row, cx),
            Control::Unfold(row) => self.unfold_section(row, cx),
            Control::ChooseFile => self.choose_files(window, cx),
            Control::RecentDocument(index) => {
                if let Some(path) = self.recent_path(index, cx) {
                    self.open(path, window, cx);
                }
            }
            Control::ForgetRecent(index) => {
                if let Some(path) = self.recent_path(index, cx) {
                    Memory::forget(&path, cx);
                }
            }
            Control::ClearRecent => Memory::clear(cx),
            Control::Unlock => self.unlock(window, cx),
            Control::Retry(page) => self.retry_page(page, cx),
            Control::OpenLink => {
                self.open_shown_link(cx);
                self.focus.focus(window, cx);
            }
            Control::CopyLink => {
                self.copy_shown_link(cx);
                self.focus.focus(window, cx);
            }
        }
    }

    pub fn set_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        let before = self.mode;
        self.mode = mode;
        self.drop_marking();
        self.finish_writing(window, cx);
        self.let_go(cx);
        self.desk.form.has_refused = false;
        self.close_menu(cx);
        self.hide_selection_bar(cx);
        if before == Mode::Search {
            self.finish_search(cx);
        }
        if mode == Mode::Search {
            self.search_field
                .update(cx, |field, cx| field.set_text("", cx));
            self.search_field.focus_handle(cx).focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
        self.stir(cx);
        cx.notify();
    }

    fn start_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_document() || self.is_presenting() {
            return;
        }
        self.hide_controls(false, cx);
        if self.mode == Mode::Search {
            self.search_field.focus_handle(cx).focus(window, cx);
            self.search_field.update(cx, Field::select_all);
        } else {
            self.set_mode(Mode::Search, window, cx);
        }
    }

    fn toggle_markup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_document() || self.is_presenting() {
            return;
        }
        let mode = if self.mode == Mode::Markup {
            Mode::Read
        } else {
            Mode::Markup
        };
        self.set_mode(mode, window, cx);
    }

    pub(super) fn hide_controls(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if self.controls_hidden != hidden && !self.is_presenting() {
            self.controls_hidden = hidden;
            self.editing_page &= !hidden;
            self.close_menu(cx);
            self.stir(cx);
            cx.notify();
        }
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_asking() {
            self.leave_edit(window, cx);
        } else if self.is_presenting() {
            self.stop_presenting(window, cx);
        } else if self.panel.is_open() {
            self.leave_page(window, cx);
        } else if self.close_link(cx) || self.leave_edit(window, cx) {
            self.focus.focus(window, cx);
        } else if self.controls_hidden {
            self.hide_controls(false, cx);
        } else if self.mode != Mode::Read {
            self.set_mode(Mode::Read, window, cx);
        } else if self.clear_selection(cx) {
            self.focus.focus(window, cx);
        } else if window.is_fullscreen() {
            window.toggle_fullscreen();
        } else {
            self.focus.focus(window, cx);
        }
    }

    pub(super) fn with_reader<R>(&mut self, change: impl FnOnce(&mut Reader) -> R) -> Option<R> {
        self.current_tab_mut()
            .and_then(super::Tab::reader_mut)
            .map(change)
    }

    pub(super) fn zoom_by(&mut self, factor: f64, cx: &mut Context<Self>) {
        if self.is_presenting() {
            return;
        }
        self.stir(cx);
        self.with_reader(|reader| reader.viewport.zoom_by(factor, None, &reader.pages));
        cx.notify();
    }

    pub(super) fn actual_size(&mut self, cx: &mut Context<Self>) {
        if self.is_presenting() {
            return;
        }
        self.stir(cx);
        self.with_reader(|reader| reader.viewport.zoom_to(1.0, None, &reader.pages));
        cx.notify();
    }

    pub(super) fn fit_width(&mut self, cx: &mut Context<Self>) {
        if self.is_presenting() {
            return;
        }
        self.stir(cx);
        self.with_reader(|reader| reader.viewport.fit_to(Fit::Width, &reader.pages));
        cx.notify();
    }

    pub fn go_to_page(&mut self, page: usize, cx: &mut Context<Self>) {
        if self.is_presenting() {
            self.show_slide(page, cx);
            return;
        }
        self.stir(cx);
        self.with_reader(|reader| {
            let page = page.min(reader.pages.last_page());
            let goal = reader.viewport.page_position(page, &reader.pages);
            reader.viewport.scroll_on_page(page, goal, &reader.pages);
        });
        cx.notify();
    }

    fn turn_pages(&mut self, step: isize, cx: &mut Context<Self>) {
        let page = self.with_reader(|reader| {
            let page = reader.viewport.goal_page(&reader.pages);
            reader.pages.beside(page, step)
        });
        if let Some(page) = page {
            self.go_to_page(page, cx);
        }
    }

    fn roll(&mut self, across: f64, down: f64, cx: &mut Context<Self>) {
        self.stir(cx);
        self.with_reader(|reader| {
            reader
                .viewport
                .step_by(Spot::new(across, down), &reader.pages);
        });
        cx.notify();
    }

    fn turn_screens(&mut self, step: f64, cx: &mut Context<Self>) {
        let height = self.with_reader(|reader| {
            let frame = reader.viewport.frame();
            frame.height - frame.top - SCREEN_OVERLAP
        });
        if let Some(height) = height {
            self.roll(0.0, height.max(LINE_SCROLL) * step, cx);
        }
    }

    pub(super) fn follow(&mut self, target: &Target, cx: &mut Context<Self>) {
        let Some(page) = self.with_reader(|reader| reader.page()) else {
            return;
        };
        match target {
            Target::Page(destination) => {
                let destination = *destination;
                self.stir(cx);
                self.with_reader(|reader| reader.go_to(destination));
                cx.notify();
            }
            Target::NextPage => self.go_to_page(page + 1, cx),
            Target::PreviousPage => self.go_to_page(page.saturating_sub(1), cx),
            Target::FirstPage => self.go_to_page(0, cx),
            Target::LastPage => self.go_to_page(usize::MAX, cx),
            Target::Uri(address) => self.show_link(address, cx),
        }
    }

    pub(super) fn retry_page(&mut self, page: usize, cx: &mut Context<Self>) {
        self.with_reader(|reader| reader.renderer.retry(page));
        cx.notify();
    }

    pub(super) fn edit_page_number(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_presenting() {
            return;
        }
        let Some(page) = self.with_reader(|reader| reader.page()) else {
            return;
        };
        self.hide_controls(false, cx);
        self.editing_page = true;
        self.page_field
            .update(cx, |field, cx| field.set_text(&(page + 1).to_string(), cx));
        self.page_field.focus_handle(cx).focus(window, cx);
        self.stir(cx);
        cx.notify();
    }

    pub(super) fn page_number_changed(
        &mut self,
        field: &Entity<Field>,
        event: &FieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            FieldEvent::Changed => cx.notify(),
            FieldEvent::Submitted { .. } => {
                let page = field.read(cx).text().parse::<usize>().ok();
                self.stop_editing_page(window, cx);
                if let Some(page) = page {
                    self.go_to_page(page.saturating_sub(1), cx);
                }
            }
            FieldEvent::Left => self.stop_editing_page(window, cx),
        }
    }

    fn stop_editing_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_page = false;
        self.focus.focus(window, cx);
        cx.notify();
    }
}
