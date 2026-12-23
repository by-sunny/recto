use crate::chrome::{Shade, TabId, Tool};
use crate::markup::beads::EditControl;
use crate::motion::{Beat, Spring, advance_all};
use crate::printing::PrintControl;
use gpui::{App, FocusHandle, Window, WindowButton};
use std::collections::HashMap;

const HOVER_RESPONSE: f32 = 0.16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    Sidebar,
    Tab(TabId),
    CloseTab(TabId),
    Search,
    Pen,
    More,
    PreviousHit,
    NextHit,
    CloseSearch,
    PageNumber,
    ZoomOut,
    ZoomIn,
    Tool(Tool),
    Shade(Shade),
    Undo,
    Entry(usize),
    Segment(usize, usize),
    Back,
    Window(WindowButton),
    MarkWith(Shade),
    CopySelection,
    ShowPages,
    ShowContents,
    Thumbnail(usize),
    Section(usize),
    Unfold(usize),
    ChooseFile,
    RecentDocument(usize),
    ForgetRecent(usize),
    ClearRecent,
    Unlock,
    Retry(usize),
    OpenLink,
    CopyLink,
    Edit(EditControl),
    Print(PrintControl),
}

#[derive(Default)]
pub struct Controls {
    hover: HashMap<Control, Spring>,
    focus: HashMap<Control, FocusHandle>,
}

impl Controls {
    pub fn focus(&mut self, control: Control, cx: &App) -> FocusHandle {
        self.focus
            .entry(control)
            .or_insert_with(|| {
                let is_reached_by_tab = !matches!(control, Control::Window(_));
                cx.focus_handle().tab_stop(is_reached_by_tab)
            })
            .clone()
    }

    pub fn focused(&self, window: &Window) -> Option<Control> {
        self.focus
            .iter()
            .find(|(_, focus)| focus.is_focused(window))
            .map(|(control, _)| *control)
    }

    pub fn hover(&mut self, control: Control, over: bool) {
        self.hover
            .entry(control)
            .or_insert_with(|| Spring::share(0.0, HOVER_RESPONSE))
            .aim(if over { 1.0 } else { 0.0 });
    }

    pub fn warmth(&self, control: Control) -> f32 {
        self.hover.get(&control).map_or(0.0, Spring::value)
    }

    pub fn is_hovered(&self, control: Control) -> bool {
        self.hover
            .get(&control)
            .is_some_and(|hover| hover.target() > 0.5)
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        let moving = advance_all(self.hover.values_mut(), beat);
        self.hover
            .retain(|_, spring| spring.is_moving() || spring.target() > 0.0);
        moving
    }

    pub fn forget(&mut self, gone: impl Fn(Control) -> bool) {
        self.hover.retain(|control, _| !gone(*control));
        self.focus.retain(|control, _| !gone(*control));
    }
}
