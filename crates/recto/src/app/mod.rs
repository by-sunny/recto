mod busy;
mod casing;
mod commands;
mod edit;
mod files;
mod foot;
mod frame;
mod holding;
mod kit;
mod links;
mod notices;
mod ordering;
mod pages;
mod panel;
mod parts;
mod present;
mod print;
mod rail;
mod reading;
mod recognizing;
mod recollection;
mod searching;
mod shortcuts;
mod side;
mod start;
mod top;
mod viewing;

use crate::actions;
use crate::chrome::{Chrome, Mode, Rect, Shade, TabId, Tool};
use crate::controls::{Control, Controls};
use crate::field::{Field, Kind};
use crate::glass::Pane;
use crate::history::{Sight, WindowShape};
use crate::keeper::Keeper;
use crate::lettering::Face;
use crate::look::Look;
use crate::memory::Memory;
use crate::motion::Metronome;
use crate::patches::Patches;
use crate::preferences::Preferences;
use crate::recognition::Recognition;
use crate::session::{Picture, Stage, Tab};
use crate::whirl::Landing;
use gpui::{
    App, Context, Entity, EntityId, ExternalPaths, FocusHandle, Focusable, Pixels, SharedString,
    Size, Subscription, Task, Window, prelude::*,
};
use recto_i18n::Texts;
use recto_render::Update;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub use casing::WindowFrame;
pub(crate) use edit::display::{Facts, rehearse as rehearse_editing};
pub use edit::keys as edit_actions;
pub(crate) use edit::messages::Hints;
pub(crate) use edit::recovering::Sheltered;
pub(crate) use edit::saving::Saves;
pub(crate) use frame::usual_frame;
pub(crate) use pages::thumbnail_edge;
pub use panel::Page;
pub(crate) use searching::Finding;
pub use side::SideView;

const REST_AFTER: Duration = Duration::from_millis(1700);

#[derive(Default)]
struct Panes {
    left: Rc<RefCell<Pane>>,
    right: Rc<RefCell<Pane>>,
    foot: Rc<RefCell<Pane>>,
    kit: Rc<RefCell<Pane>>,
    menu: Rc<RefCell<Pane>>,
    quick: Rc<RefCell<Pane>>,
    card: Rc<RefCell<Pane>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Shown {
    window: Size<Pixels>,
    scale: f32,
}

pub struct Recto {
    id: EntityId,
    texts: Texts,
    preferences: Preferences,
    reads_pictures: bool,
    tabs: Vec<Tab>,
    current: Option<TabId>,
    next_tab: u64,
    closed: Vec<PathBuf>,
    mode: Mode,
    tool: Tool,
    shade: Shade,
    side_open: bool,
    side: side::Side,
    controls_hidden: bool,
    chrome: Chrome,
    controls: Controls,
    pressed: Option<Control>,
    muted: Option<Control>,
    metronome: Metronome,
    panes: Panes,
    patches: Rc<RefCell<Patches>>,
    landing: Landing,
    unneeded: Vec<Picture>,
    turning: Option<viewing::WaitingTurns>,
    shows_page_focus: bool,
    panel: panel::Panel,
    rail: rail::Rail,
    casing: casing::Casing,
    shape: Option<WindowShape>,
    sight: Option<Sight>,
    pretended_frame: Option<WindowFrame>,
    moves_window_from: Option<gpui::Point<Pixels>>,
    held_tab: Option<ordering::HeldTab>,
    tabs_left: f32,
    busy: busy::Busy,
    presentation: Option<present::Presentation>,
    left_early_at: Option<Instant>,
    search_field: Entity<Field>,
    page_field: Entity<Field>,
    password_field: Entity<Field>,
    author_field: Entity<Field>,
    editing_page: bool,
    unseen_focus: Option<FocusHandle>,
    foot_hovered: bool,
    resting: bool,
    stirred_at: Instant,
    rest: Option<Task<()>>,
    arriving: Option<ExternalPaths>,
    drag: Option<reading::Drag>,
    under: reading::Under,
    pointer: Option<gpui::Point<Pixels>>,
    aside: SharedString,
    last_shown: top::LastShown,
    quick: Option<Rect>,
    quick_open: bool,
    link: Option<links::LinkCard>,
    link_open: bool,
    link_anchor: Rect,
    notice_shown: Option<notices::Notice>,
    shown: Option<Shown>,
    still: bool,
    pinched: f64,
    fully_drawn: bool,
    window_title: SharedString,
    desk: edit::Desk,
    printing: print::Printing,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Recto {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Recto {
    pub fn new(texts: Texts, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search_field = cx.new(|cx| Field::new(Kind::Plain, cx));
        let page_field = cx.new(|cx| {
            Field::new(Kind::Number, cx)
                .with_face(Face::STRONG_NUMBER)
                .centered()
        });
        let password_field = cx.new(|cx| Field::new(Kind::Secret, cx));
        let author_field = cx.new(|cx| Field::new(Kind::Plain, cx));
        let preferences = Keeper::preferences(cx).clone();
        author_field.update(cx, |field, cx| field.set_text(&preferences.author, cx));
        let focus = cx.focus_handle().tab_stop(true);
        let subscriptions = vec![
            cx.subscribe_in(&search_field, window, Self::search_changed),
            cx.subscribe_in(&page_field, window, Self::page_number_changed),
            cx.subscribe_in(&password_field, window, Self::password_changed),
            cx.subscribe_in(&author_field, window, Self::author_changed),
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
            cx.observe_global_in::<Keeper>(window, Self::follow_preferences),
            cx.observe_global_in::<Memory>(window, |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, Self::window_activated),
            cx.observe_window_bounds(window, Self::note_window),
            cx.on_app_quit(Self::quitting),
            cx.on_release(Self::released),
            edit::early::keep_early_keys(window, cx),
        ];
        focus.focus(window, cx);
        edit::guard_window(window, cx);
        let reads_pictures = preferences.recognizes && Recognition::room(cx).is_some();
        let app = Self {
            id: cx.entity_id(),
            texts,
            preferences,
            reads_pictures,
            tabs: Vec::new(),
            current: None,
            next_tab: 0,
            closed: Vec::new(),
            mode: Mode::Read,
            tool: Tool::Highlight,
            shade: Shade::Yellow,
            side_open: false,
            side: side::Side::default(),
            controls_hidden: false,
            chrome: Chrome::default(),
            controls: Controls::default(),
            pressed: None,
            muted: None,
            metronome: Metronome::default(),
            panes: Panes::default(),
            patches: Rc::default(),
            landing: Landing::default(),
            unneeded: Vec::new(),
            turning: None,
            shows_page_focus: false,
            panel: panel::Panel::default(),
            rail: rail::Rail::default(),
            casing: casing::Casing::default(),
            shape: None,
            sight: None,
            pretended_frame: None,
            moves_window_from: None,
            held_tab: None,
            tabs_left: 0.0,
            busy: busy::Busy::default(),
            presentation: None,
            left_early_at: None,
            search_field,
            page_field,
            password_field,
            author_field,
            editing_page: false,
            unseen_focus: None,
            foot_hovered: false,
            resting: false,
            stirred_at: cx.background_executor().now(),
            rest: None,
            arriving: None,
            drag: None,
            under: reading::Under::default(),
            pointer: None,
            aside: SharedString::default(),
            last_shown: top::LastShown::default(),
            quick: None,
            quick_open: false,
            link: None,
            link_open: false,
            link_anchor: Rect::new(0.0, 0.0, 0.0, 0.0),
            notice_shown: None,
            shown: None,
            still: false,
            pinched: 1.0,
            fully_drawn: false,
            window_title: SharedString::default(),
            desk: edit::Desk::default(),
            printing: print::Printing::default(),
            focus,
            _subscriptions: subscriptions,
        };
        app.describe_fields(cx);
        crate::menus::show(texts, cx);
        app
    }

    fn describe_fields(&self, cx: &mut Context<Self>) {
        let texts = self.texts;
        for (field, label, placeholder) in [
            (
                &self.search_field,
                texts.search_field(),
                texts.search_open(),
            ),
            (&self.page_field, texts.page_number(), ""),
            (
                &self.password_field,
                texts.password_field(),
                texts.password_field(),
            ),
            (
                &self.author_field,
                texts.settings_author(),
                texts.settings_author_none(),
            ),
        ] {
            field.update(cx, |field, _| field.describe(label, placeholder));
        }
    }

    fn follow_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Keeper::preferences(cx).clone();
        if now.language != self.preferences.language {
            self.texts = texts_of(&now);
            crate::menus::show(self.texts, cx);
            self.describe_fields(cx);
        }
        let written = self.author_field.read(cx).text().trim().to_owned();
        let is_being_written = self.author_field.read(cx).is_focused(window);
        if now.author != written && !is_being_written {
            self.author_field
                .update(cx, |field, cx| field.set_text(&now.author, cx));
        }
        if now.author != self.preferences.author {
            for reader in self.tabs.iter_mut().filter_map(Tab::reader_mut) {
                reader.sign_as(&now.author);
            }
        }
        let is_switched = now.recognizes != self.preferences.recognizes;
        self.preferences = now;
        if is_switched {
            self.follow_recognition_setting(cx);
        }
        cx.notify();
    }

    fn window_activated(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_window_active() {
            Keeper::look_for_changes(cx);
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn shade(&self) -> Shade {
        self.shade
    }

    pub fn chrome(&self) -> &Chrome {
        &self.chrome
    }

    pub fn tab_titles(&self) -> Vec<SharedString> {
        self.tabs.iter().map(|tab| tab.title.clone()).collect()
    }

    pub fn current_title(&self) -> Option<SharedString> {
        self.current_tab().map(|tab| tab.title.clone())
    }

    pub fn page_position(&self) -> Option<(usize, usize)> {
        let reader = self.current_tab()?.reader()?;
        Some((reader.page(), reader.pages.page_count()))
    }

    pub fn shows_failure(&self) -> bool {
        self.current_tab()
            .is_some_and(|tab| matches!(tab.stage, Stage::Failed(_)))
    }

    pub fn section_count(&self) -> usize {
        let reader = self.current_tab().and_then(Tab::reader);
        reader.map_or(0, |reader| reader.contents.len())
    }

    pub fn zoom(&self) -> Option<f64> {
        Some(self.current_tab()?.reader()?.viewport.zoom())
    }

    pub fn depth(&self) -> Option<f64> {
        Some(self.current_tab()?.reader()?.viewport.position().y)
    }

    pub fn file_size(&self) -> Option<u64> {
        Some(self.current_tab()?.reader()?.file_size())
    }

    pub fn awaits_drop(&self) -> bool {
        self.arriving.is_some()
    }

    pub fn is_fully_drawn(&self) -> bool {
        self.fully_drawn
    }

    pub fn side_view(&self) -> SideView {
        self.side.view
    }

    pub fn focused_control(&self, window: &Window) -> Option<Control> {
        self.controls.focused(window)
    }

    pub fn preferences(&self) -> &Preferences {
        &self.preferences
    }

    pub fn set_preferences(&mut self, preferences: Preferences, cx: &mut Context<Self>) {
        Keeper::change(cx, |known| *known = preferences);
    }

    fn position_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    pub fn current_tab(&self) -> Option<&Tab> {
        self.tabs.iter().find(|tab| Some(tab.id) == self.current)
    }

    fn current_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs
            .iter_mut()
            .find(|tab| Some(tab.id) == self.current)
    }

    fn hear(&mut self, tab: TabId, update: Update, cx: &mut Context<Self>) {
        if update == Update::Examined {
            self.read_contents(tab, cx);
            if self
                .reader_of(tab)
                .is_some_and(|reader| reader.edits.is_some())
            {
                self.prepare_edits(tab, cx);
            }
            self.begin_postponed_printing(tab, cx);
            cx.notify();
            return;
        }
        if self.current != Some(tab) {
            return;
        }
        let Some(reader) = self.current_tab().and_then(Tab::reader) else {
            return;
        };
        let visible = reader.viewport.visible_pages(&reader.pages);
        let concerns_view = match update {
            Update::Picture { page } | Update::Glass { page } | Update::Failed { page } => {
                visible.contains(&page)
            }
            Update::Thumbnail { page } => visible.contains(&page) || self.side.shows(page),
            Update::Examined => false,
        };
        if concerns_view {
            cx.notify();
        }
    }

    fn stir(&mut self, cx: &mut Context<Self>) {
        Recognition::note_activity(cx);
        self.keep_awake(cx);
    }

    fn keep_awake(&mut self, cx: &mut Context<Self>) {
        self.stirred_at = cx.background_executor().now();
        if self.resting {
            self.resting = false;
            cx.notify();
        }
        if self.rest.is_some() {
            return;
        }
        self.rest = Some(cx.spawn(async move |app, cx| {
            loop {
                let now = cx.background_executor().now();
                let Ok(wait) = app.read_with(cx, |app, _| {
                    REST_AFTER.saturating_sub(now.saturating_duration_since(app.stirred_at))
                }) else {
                    return;
                };
                if wait.is_zero() {
                    break;
                }
                cx.background_executor().timer(wait).await;
            }
            let _ = app.update(cx, |app, cx| {
                app.rest = None;
                app.resting = true;
                app.rail.rest();
                app.note_reading(cx);
                cx.notify();
            });
        }));
    }

    fn has_document(&self) -> bool {
        self.current_tab().and_then(Tab::reader).is_some()
    }

    fn is_locked(&self) -> bool {
        self.current_tab()
            .is_some_and(|tab| matches!(tab.stage, Stage::Locked { .. }))
    }
}

pub fn texts_of(preferences: &Preferences) -> Texts {
    preferences
        .language
        .map_or_else(Texts::for_system, Texts::new)
}

pub fn prepare(cx: &mut App) -> gpui::Result<()> {
    crate::lettering::load_fonts(cx)?;
    Look::install(cx);
    Keeper::install(cx);
    Memory::install(cx);
    Recognition::install(cx);
    actions::bind_keys(cx);
    crate::field::bind_keys(cx);
    crate::writer::bind_keys(cx);
    edit::keys::bind_keys(cx);
    Ok(())
}
