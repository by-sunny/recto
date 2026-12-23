use crate::app::thumbnail_edge;
use crate::arrangement::{Arrangement, PIXELS_PER_POINT, PageLayout};
use crate::history::{Reading, Sight};
use crate::markup::inks::dark_page;
use crate::preferences::{OpeningZoom, Preferences};
use crate::turns::Turns;
use crate::viewport::{Fit, Frame, Viewport};
use recto_document::{Document, PageRect};
use recto_render::{PageArea, Renderer, View};

#[derive(Debug, Clone, Copy)]
pub struct Foresight {
    pub frame: Frame,
    pub sight: Sight,
    pub reading: Option<Reading>,
    pub zoom: OpeningZoom,
    pub layout: PageLayout,
}

impl Foresight {
    pub fn of(
        frame: Frame,
        sight: Sight,
        reading: Option<Reading>,
        preferences: &Preferences,
    ) -> Self {
        Self {
            frame,
            sight,
            reading,
            zoom: preferences.opening_zoom,
            layout: preferences.opening_layout,
        }
    }

    pub fn arrangement(&self, document: &Document) -> Arrangement {
        let layout = match self.reading {
            None => self.layout,
            Some(reading) if reading.turns == Turns::None => reading.layout,
            Some(_) => PageLayout::default(),
        };
        Arrangement::of(document, layout, Turns::None)
    }

    pub fn draw_ahead<I: Clone + Send + 'static>(
        &self,
        renderer: &Renderer<I>,
        document: &Document,
        pages: &Arrangement,
    ) {
        if self
            .reading
            .is_some_and(|reading| reading.turns != Turns::None)
        {
            return;
        }
        renderer.set_colors(self.sight.has_dark_pages.then(dark_page));
        renderer.show(View {
            visible: self.first_view(document, pages),
            thumbnail_edge: thumbnail_edge(self.sight.scale),
            fills_idle_time: false,
            ..View::default()
        });
    }

    fn first_view(&self, document: &Document, pages: &Arrangement) -> Vec<PageArea> {
        let viewport = first_viewport(self.frame, self.reading, self.zoom, pages);
        let per_point = viewport.zoom() * PIXELS_PER_POINT;
        viewport
            .visible_pages(pages)
            .filter_map(|page| {
                let size = document.page_size(page)?;
                let top = viewport.page_origin(page, pages).y;
                let depth = |y: f64| ((y - top) / per_point) as f32;
                Some(PageArea {
                    page,
                    area: PageRect {
                        left: 0.0,
                        top: depth(0.0).max(0.0),
                        right: size.width,
                        bottom: depth(self.frame.height).min(size.height),
                    },
                    scale: per_point as f32 * self.sight.scale,
                })
            })
            .collect()
    }
}

pub fn first_viewport(
    frame: Frame,
    reading: Option<Reading>,
    zoom: OpeningZoom,
    pages: &Arrangement,
) -> Viewport {
    match reading {
        Some(reading) => Viewport::resuming(frame, reading.place, pages),
        None => {
            let fit = match zoom {
                OpeningZoom::ActualSize => Fit::Automatic,
                OpeningZoom::Width => Fit::Width,
                OpeningZoom::Page => Fit::Page,
            };
            Viewport::fitting(frame, fit, pages)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewport::ReadingPlace;

    fn frame() -> Frame {
        Frame {
            width: 1280.0,
            height: 860.0,
            top: 76.0,
            bottom: 76.0,
            sides: 56.0,
        }
    }

    fn document(pages: usize) -> Document {
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            format!(
                "<< /Type /Pages /Kids [{}] /Count {pages} /MediaBox [0 0 600 840] >>",
                (0..pages)
                    .map(|page| format!("{} 0 R ", page + 3))
                    .collect::<String>()
            ),
        ];
        objects.resize(pages + 2, "<< /Type /Page /Parent 2 0 R >>".to_owned());
        let mut file = "%PDF-1.7\n".to_owned();
        for (index, object) in objects.iter().enumerate() {
            file.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
        }
        file.push_str("trailer << /Root 1 0 R >>\n");
        Document::from_bytes(file.into_bytes(), None).expect("the sample opens")
    }

    fn expected(document: &Document, reading: Option<Reading>) -> Vec<PageArea> {
        let foresight = Foresight {
            frame: frame(),
            sight: Sight {
                scale: 1.25,
                has_dark_pages: true,
            },
            reading,
            zoom: OpeningZoom::ActualSize,
            layout: PageLayout::Continuous,
        };
        foresight.first_view(document, &foresight.arrangement(document))
    }

    #[test]
    fn a_new_document_is_expected_at_its_beginning() {
        let areas = expected(&document(4), None);
        let [first] = areas.as_slice() else {
            panic!("one page is in view: {areas:?}");
        };
        assert_eq!((first.page, first.area.top), (0, 0.0));
        assert!((first.area.bottom - 588.0).abs() < 1.0, "{first:?}");
        assert!((first.scale - 1.25 * 4.0 / 3.0).abs() < 0.001);
    }

    #[test]
    fn a_known_document_is_expected_where_it_was_left() {
        let reading = Reading {
            place: ReadingPlace {
                fitted: 2,
                page: 2,
                down: 0.5,
                across: 0.5,
                fit: Fit::Free,
                zoom: 1.5,
            },
            layout: PageLayout::Continuous,
            turns: Turns::None,
        };
        let areas = expected(&document(6), Some(reading));
        assert_eq!(areas[0].page, 2);
        assert!((areas[0].scale - 1.25 * 1.5 * 4.0 / 3.0).abs() < 0.001);
        assert!(
            areas[0].area.top > 300.0 && areas[0].area.top < 420.0,
            "{areas:?}"
        );
    }
}
