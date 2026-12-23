use crate::app::{Recto, Tab};
use gpui::Context;
use recto_document::{PagePoint, PageRect};
use recto_edit::{AnnotationContent, Quad};
use recto_text::{SearchMatch, TextQuad};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

const INSET: f32 = 1.0;

fn quad_of(area: PageRect) -> TextQuad {
    let at = |x, y| PagePoint { x, y };
    let (left, right) = (area.left + INSET, area.right - INSET);
    let (top, bottom) = (area.top + INSET, area.bottom - INSET);
    TextQuad {
        top_start: at(left, top),
        top_end: at(right, top),
        bottom_end: at(right, bottom),
        bottom_start: at(left, bottom),
    }
}

fn text_quad(quad: &Quad) -> TextQuad {
    TextQuad {
        top_start: quad.top_left,
        top_end: quad.top_right,
        bottom_end: quad.bottom_right,
        bottom_start: quad.bottom_left,
    }
}

pub(in crate::app) fn plain_letters(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for character in text
        .nfkd()
        .filter(|character| !is_combining_mark(*character))
    {
        let replacement = match character {
            'ß' | 'ẞ' => "ss",
            'æ' | 'Æ' => "ae",
            'œ' | 'Œ' => "oe",
            'ø' | 'Ø' => "o",
            'ł' | 'Ł' => "l",
            'đ' | 'Đ' => "d",
            'ı' | 'İ' => "i",
            '’' | '‘' | '‚' => "'",
            '“' | '”' | '„' | '«' | '»' => "\"",
            '–' | '—' | '‐' => "-",
            other if other.is_whitespace() => {
                if !plain.ends_with(' ') {
                    plain.push(' ');
                }
                continue;
            }
            other => {
                plain.extend(other.to_lowercase());
                continue;
            }
        };
        plain.push_str(replacement);
    }
    plain
}

impl Recto {
    pub(in crate::app) fn matches_in_edits(&self, query: &str) -> Vec<SearchMatch> {
        let query = plain_letters(query);
        let query = query.trim();
        let Some(edits) = self.edits().filter(|_| !query.is_empty()) else {
            return Vec::new();
        };
        let contains = |text: &str| plain_letters(text).contains(query);
        let found = |page: usize, areas: Vec<TextQuad>| SearchMatch {
            page,
            range: 0..0,
            areas,
            context: Default::default(),
        };
        let mut matches = Vec::new();
        for field in edits.fields() {
            let text = field.display_text();
            if text.is_empty() || !contains(&text) {
                continue;
            }
            for widget in field.widgets.iter().filter(|widget| widget.visible) {
                matches.push(found(widget.page, vec![quad_of(widget.area)]));
            }
        }
        for annotation in edits.catalogue.all() {
            let has_text = match &annotation.content {
                AnnotationContent::Text(text) => contains(&text.text),
                _ => !annotation.comment.is_empty() && contains(&annotation.comment),
            };
            if !has_text {
                continue;
            }
            let areas = match &annotation.content {
                AnnotationContent::Markup { quads, .. } => quads.iter().map(text_quad).collect(),
                content => content.area().map(quad_of).into_iter().collect(),
            };
            matches.push(found(annotation.page, areas));
        }
        matches.sort_by_key(|found| found.page);
        matches
    }

    pub(in crate::app) fn explain_missing_text(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self
            .current
            .filter(|_| self.found_nothing() && !self.can_recognize())
        else {
            return;
        };
        let known = self
            .current_tab()
            .and_then(Tab::reader)
            .map(|reader| (reader.has_text, reader.texts.clone()));
        let Some((has_text, layers)) = known else {
            return;
        };
        match has_text {
            Some(true) => {}
            Some(false) => self.tell(self.texts.search_no_text(), None, cx),
            None => {
                let looking = cx.background_executor().spawn(async move {
                    (0..layers.page_count())
                        .any(|page| layers.get(page).is_some_and(|layer| !layer.is_empty()))
                });
                cx.spawn(async move |app, cx| {
                    let has_text = looking.await;
                    let _ = app.update(cx, |app, cx| {
                        if let Some(reader) = app.reader_of(id) {
                            reader.has_text = Some(has_text);
                        }
                        let is_searching = app.mode == crate::chrome::Mode::Search;
                        if app.current == Some(id) && !has_text && is_searching {
                            app.explain_missing_text(cx);
                        }
                    });
                })
                .detach();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_compared_without_accents_and_case() {
        assert_eq!(plain_letters("Straße\u{a0} ŁÓDŹ"), "strasse lodz");
        assert_eq!(plain_letters("İstanbul „Çay“"), "istanbul \"cay\"");
        assert_eq!(plain_letters("e\u{301}te\u{301}"), "ete");
    }
}
