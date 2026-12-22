use super::{Recto, Tab};
use crate::arrangement::PageLayout;
use crate::viewport::Fit;
use crate::whirl::Whirl;
use gpui::{Context, Window};

impl Recto {
    pub(super) fn is_dark(&self, window: &Window) -> bool {
        self.preferences.appearance.is_dark(window.appearance())
    }

    pub(super) fn fit(&mut self, fit: Fit, cx: &mut Context<Self>) {
        self.stir(cx);
        self.with_reader(|reader| reader.viewport.fit_to(fit, &reader.pages));
        cx.notify();
    }

    pub fn page_layout(&self) -> Option<PageLayout> {
        Some(self.current_tab()?.reader()?.pages.layout())
    }

    pub fn quarter_turns(&self) -> Option<i64> {
        Some(self.current_tab()?.reader()?.pages.turns().quarters())
    }

    pub fn arrange_pages(&mut self, layout: PageLayout, cx: &mut Context<Self>) {
        if self.page_layout().is_none_or(|known| known == layout) {
            return;
        }
        self.stir(cx);
        self.hide_selection_bar(cx);
        self.close_link(cx);
        self.with_reader(|reader| reader.arrange(layout));
        self.soften_if_still();
        cx.notify();
    }

    pub fn turn_view(&mut self, to_the_right: bool, window: &Window, cx: &mut Context<Self>) {
        self.stir(cx);
        self.hide_selection_bar(cx);
        self.close_link(cx);
        let flats = if self.still {
            Vec::new()
        } else {
            self.flats(window)
        };
        let forgotten = self.with_reader(|reader| {
            match &mut reader.whirl {
                Some(whirl) => whirl.go_on(to_the_right),
                None if flats.is_empty() => {}
                None => reader.whirl = Some(Whirl::new(flats, to_the_right)),
            }
            reader.turn(to_the_right)
        });
        for picture in forgotten.unwrap_or_default() {
            cx.drop_image(picture, None);
        }
        self.refresh_thumbnails();
        self.soften_if_still();
        cx.notify();
    }

    pub fn present(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn soften_if_still(&mut self) {
        if self.still {
            self.chrome.arrival.jump(0.0);
            self.chrome.arrival.aim(1.0);
        }
    }

    pub(super) fn note_reading(&mut self, cx: &mut Context<Self>) {
        let noted = self
            .current_tab()
            .filter(|tab| tab.leaves_trace)
            .and_then(|tab: &Tab| Some((tab.path.clone(), tab.reader()?.reading())));
        if let Some((path, reading)) = noted {
            crate::memory::Memory::read(&path, reading, cx);
        }
    }
}
