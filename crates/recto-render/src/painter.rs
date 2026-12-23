use crate::colors::{ReadingColors, Recoloring};
use crate::glass::FrostLayout;
use crate::insight::{Insight, Insights};
use crate::job::{Job, Look};
use crate::pixels::BYTES_PER_PIXEL;
use crate::raster::{PixelRect, Raster};
use hayro::hayro_interpret::{InterpreterSettings, RenderContent, TransformExt};
use hayro::vello_cpu::color::palette::css::{TRANSPARENT, WHITE};
use hayro::vello_cpu::color::{AlphaColor, Srgb};
use hayro::vello_cpu::{PixmapMut, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings};
use kurbo::Affine;
use recto_document::hayro_syntax::page::Page;
use recto_document::{Document, PageSize};
use std::sync::Arc;
use std::time::{Duration, Instant};

const AWAY_FROM_HALF_PIXELS: f64 = 0.001_871_284_739_1;

#[derive(Debug)]
pub(crate) struct Unpaintable;

pub(crate) struct Painter<'a> {
    document: &'a Document,
    insights: &'a Insights,
    cache: RenderCache<'a>,
    scene: Scene,
    canvas: Vec<u8>,
    kept: Vec<u8>,
    recoloring: Option<Recoloring>,
}

pub(crate) struct Scene {
    context: RenderContext,
    resources: Resources,
}

impl Scene {
    pub fn new() -> Self {
        Self {
            context: RenderContext::new(1, 1),
            resources: Resources::default(),
        }
    }

    pub fn begin(&mut self, extent: PixelRect) -> Result<&mut RenderContext, Unpaintable> {
        let width = u16::try_from(extent.width).map_err(|_| Unpaintable)?;
        let height = u16::try_from(extent.height).map_err(|_| Unpaintable)?;
        self.context.reset_and_resize(width, height);
        Ok(&mut self.context)
    }

    pub fn rasterize(
        &mut self,
        extent: PixelRect,
        region: PixelRect,
        background: AlphaColor<Srgb>,
        canvas: &mut Vec<u8>,
    ) -> Result<(), Unpaintable> {
        canvas.resize(region.byte_count(), 0);
        let target = u16::try_from(region.width)
            .ok()
            .zip(u16::try_from(region.height).ok())
            .and_then(|(width, height)| PixmapMut::new(width, height, canvas))
            .ok_or(Unpaintable)?;
        self.context.render_with(
            target,
            &mut self.resources,
            RasterizerSettings {
                target_init: TargetInit::Clear(background),
                offset: (
                    extent.left as i32 - region.left as i32,
                    extent.top as i32 - region.top as i32,
                ),
                ..RasterizerSettings::default()
            },
        );
        Ok(())
    }
}

impl<'a> Painter<'a> {
    pub fn new(document: &'a Document, insights: &'a Insights) -> Self {
        Self {
            document,
            insights,
            cache: RenderCache::new(),
            scene: Scene::new(),
            canvas: Vec::new(),
            kept: Vec::new(),
            recoloring: None,
        }
    }

    pub fn paint(
        &mut self,
        job: &Job,
        still_wanted: impl Fn() -> bool,
        mut deliver: impl FnMut(usize, PixelRect, &mut Vec<u8>),
    ) -> Result<Duration, Unpaintable> {
        let extent = job.extent().ok_or(Unpaintable)?;
        let size = self.document.page_size(job.page).ok_or(Unpaintable)?;
        let look = job.sheet.look;
        let Some(frost) = look.frost else {
            let from_page = page_to_extent(size, job.sheet.raster, extent);
            return self.paint_regions(
                job.page,
                look,
                from_page,
                extent,
                &job.regions,
                still_wanted,
                |index, region, canvas| {
                    swap_red_and_blue(canvas);
                    deliver(index, region, canvas);
                },
            );
        };
        let sketch = FrostLayout::of(job.sheet.raster, frost).sketch(extent);
        let drawn = sketch.drawn_extent();
        let mut source = Vec::new();
        let effort = self.paint_regions(
            job.page,
            look,
            sketch.page_placement(size),
            drawn,
            &[drawn],
            &still_wanted,
            |_, _, canvas| source = std::mem::take(canvas),
        )?;
        if source.is_empty() {
            return Ok(effort);
        }
        let source = sketch.averaged(&source);
        let blurred = sketch.blur(&source, frost);
        for (index, region) in job.regions.iter().enumerate() {
            if !still_wanted() {
                break;
            }
            blurred.enlarge(*region, &mut self.canvas);
            deliver(index, *region, &mut self.canvas);
        }
        Ok(effort)
    }

    #[expect(clippy::too_many_arguments)]
    fn paint_regions(
        &mut self,
        index: usize,
        look: Look,
        from_page: Affine,
        extent: PixelRect,
        regions: &[PixelRect],
        still_wanted: impl Fn() -> bool,
        mut deliver: impl FnMut(usize, PixelRect, &mut Vec<u8>),
    ) -> Result<Duration, Unpaintable> {
        let page = self.document.pdf().pages().get(index).ok_or(Unpaintable)?;
        let insight = match look.colors {
            Some(colors) => {
                let insight = self.insight(page, index)?;
                let wanted = insight.wants(colors);
                if wanted {
                    self.prepare_recoloring(colors);
                }
                wanted.then_some(insight)
            }
            None => None,
        };
        let started = Instant::now();
        self.draw(page, extent, from_page, look.annotations)?;
        let effort = started.elapsed();
        let mut canvases = Vec::new();
        for (index, region) in regions.iter().enumerate() {
            if !still_wanted() {
                return Ok(effort);
            }
            self.scene
                .rasterize(extent, *region, WHITE, &mut self.canvas)?;
            if let Some(insight) = &insight {
                if insight.has_photos() {
                    canvases.push(std::mem::take(&mut self.canvas));
                    continue;
                }
                if let Some(recoloring) = &mut self.recoloring {
                    recoloring.apply(&mut self.canvas);
                }
            }
            deliver(index, *region, &mut self.canvas);
        }
        let Some(insight) = insight.filter(|_| !canvases.is_empty()) else {
            return Ok(effort);
        };
        insight.mark_photos(self.scene.begin(extent)?, from_page);
        for ((index, region), mut canvas) in regions.iter().enumerate().zip(canvases) {
            self.scene
                .rasterize(extent, *region, TRANSPARENT, &mut self.kept)?;
            if let Some(recoloring) = &mut self.recoloring {
                recoloring.apply_except(&mut canvas, &self.kept);
            }
            deliver(index, *region, &mut canvas);
        }
        Ok(effort)
    }

    fn prepare_recoloring(&mut self, colors: ReadingColors) {
        let is_known = self
            .recoloring
            .as_ref()
            .is_some_and(|known| known.colors() == colors);
        if !is_known {
            self.recoloring = Some(Recoloring::new(colors));
        }
    }

    fn insight(&mut self, page: &'a Page<'a>, index: usize) -> Result<Arc<Insight>, Unpaintable> {
        if let Some(known) = self.insights.known(index) {
            return Ok(known);
        }
        let size = self.document.page_size(index).ok_or(Unpaintable)?;
        let raster = Raster::fitting(size, Insight::SAMPLE_EDGE);
        let extent = raster.whole();
        self.draw(page, extent, page_to_extent(size, raster, extent), false)?;
        self.scene
            .rasterize(extent, extent, WHITE, &mut self.canvas)?;
        Ok(self
            .insights
            .remember(index, Insight::gather(page, &self.canvas)))
    }

    fn draw(
        &mut self,
        page: &'a Page<'a>,
        extent: PixelRect,
        from_page: Affine,
        annotations: bool,
    ) -> Result<(), Unpaintable> {
        let render_content = if annotations {
            RenderContent::all()
        } else {
            RenderContent::PAGE
        };
        let settings = InterpreterSettings {
            render_content,
            ..InterpreterSettings::default()
        };
        let context = self.scene.begin(extent)?;
        hayro::render_into(
            page,
            &self.cache,
            &settings,
            &RenderSettings::default(),
            context,
            from_page * page.initial_transform(true).to_kurbo(),
        );
        context.flush();
        Ok(())
    }
}

fn page_to_extent(size: PageSize, raster: Raster, extent: PixelRect) -> Affine {
    Affine::translate((
        AWAY_FROM_HALF_PIXELS - f64::from(extent.left),
        AWAY_FROM_HALF_PIXELS - f64::from(extent.top),
    )) * Affine::scale_non_uniform(raster.horizontal_scale(size), raster.vertical_scale(size))
}

fn swap_red_and_blue(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<BYTES_PER_PIXEL>().0 {
        pixel.swap(0, 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::{Edition, Sheet};
    use crate::sample::{Sample, mixed_page};
    use recto_document::PageRect;

    struct Difference {
        largest: u8,
        differing_pixels: usize,
    }

    fn paint(
        document: &Document,
        page: usize,
        sheet: Sheet,
        regions: Vec<PixelRect>,
    ) -> Vec<Vec<u8>> {
        let insights = Insights::default();
        let mut painter = Painter::new(document, &insights);
        let mut pictures = Vec::new();
        let job = Job {
            id: 0,
            document: Edition(0),
            page,
            sheet,
            regions,
        };
        painter
            .paint(&job, || true, |_, _, canvas| pictures.push(canvas.clone()))
            .unwrap();
        pictures
    }

    fn difference_between_tiles_and_whole(
        document: &Document,
        page: usize,
        scale: f32,
        colors: Option<ReadingColors>,
    ) -> Difference {
        let size = document.page_size(page).unwrap();
        let raster = Raster::at_scale(size, scale);
        let sheet = Sheet {
            raster,
            look: Look {
                colors,
                annotations: true,
                frost: None,
                edition: Edition(0),
            },
        };
        let whole = paint(document, page, sheet, vec![raster.whole()]).remove(0);
        let everything = PageRect {
            left: 0.0,
            top: 0.0,
            right: size.width,
            bottom: size.height,
        };
        let mut difference = Difference {
            largest: 0,
            differing_pixels: 0,
        };
        for region in sheet.tiles_touching(everything, size) {
            let tile = paint(document, page, sheet, vec![region]).remove(0);
            for (row, line) in tile.chunks_exact(region.width as usize * 4).enumerate() {
                let start = ((region.top as usize + row) * raster.width as usize
                    + region.left as usize)
                    * 4;
                let expected = &whole[start..start + line.len()];
                for (a, b) in line
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(expected.as_chunks::<4>().0)
                {
                    let largest = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max();
                    let largest = largest.unwrap_or_default();
                    difference.largest = difference.largest.max(largest);
                    difference.differing_pixels += usize::from(largest > 2);
                }
            }
        }
        difference
    }

    #[test]
    fn tiles_join_without_a_seam() {
        let document = mixed_page();
        for (scale, colors) in [
            (1.0, None),
            (1.37, Some(ReadingColors::DARK)),
            (2.0, None),
            (2.5, None),
            (3.3, Some(ReadingColors::DARK)),
        ] {
            let found = difference_between_tiles_and_whole(&document, 0, scale, colors);
            assert!(
                found.largest <= 4,
                "scale {scale}: {} pixels differ, by up to {}",
                found.differing_pixels,
                found.largest
            );
        }
    }

    #[test]
    #[ignore = "reads the documents named in RECTO_DOCUMENTS"]
    fn tiles_of_real_documents_join_without_a_seam() {
        let paths = std::env::var("RECTO_DOCUMENTS").unwrap();
        for path in paths.split(':') {
            let document = Document::open(path.as_ref(), None).unwrap();
            let step = document.page_count().div_ceil(25);
            for page in (0..document.page_count()).step_by(step) {
                for scale in [1.0, 2.0, 2.5] {
                    let found = difference_between_tiles_and_whole(&document, page, scale, None);
                    if found.largest > 2 {
                        println!(
                            "{path} page {} scale {scale}: {} pixels differ, by up to {}",
                            page + 1,
                            found.differing_pixels,
                            found.largest
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn glass_is_as_bright_as_the_page_behind_it() {
        let lines: String = (0..40)
            .map(|n| format!("{0} 0 m {0} 400 l S ", n * 10))
            .collect();
        let mut sample = Sample::new();
        sample.add_page(400, 400, "", &format!("0.4 w {lines}"));
        let document = sample.document();
        let size = document.page_size(0).unwrap();
        let area = PageRect {
            left: 150.0,
            top: 150.0,
            right: 250.0,
            bottom: 250.0,
        };
        let insights = Insights::default();
        let mut painter = Painter::new(&document, &insights);
        let glass = crate::glass::Glass {
            blur_pixels: 30.0,
            ..crate::glass::Glass::default()
        };
        for scale in [1.0, 1.25, 2.0, 5.0] {
            let mut brightness = |frost| {
                let sheet = Sheet {
                    raster: Raster::at_scale(size, scale),
                    look: Look {
                        colors: None,
                        annotations: true,
                        frost,
                        edition: Edition(0),
                    },
                };
                let job = Job {
                    id: 0,
                    document: Edition(0),
                    page: 0,
                    sheet,
                    regions: sheet.tiles_touching(area, size),
                };
                let (mut sum, mut count) = (0.0, 0.0);
                painter
                    .paint(
                        &job,
                        || true,
                        |_, region, canvas| {
                            for (index, pixel) in canvas.as_chunks::<4>().0.iter().enumerate() {
                                let place = sheet.page_area(
                                    PixelRect {
                                        left: region.left + index as u32 % region.width,
                                        top: region.top + index as u32 / region.width,
                                        width: 1,
                                        height: 1,
                                    },
                                    size,
                                );
                                if place.left >= area.left
                                    && place.right <= area.right
                                    && place.top >= area.top
                                    && place.bottom <= area.bottom
                                {
                                    sum += f64::from(pixel[1]);
                                    count += 1.0;
                                }
                            }
                        },
                    )
                    .unwrap();
                sum / count
            };
            let (page, behind_glass) = (brightness(None), brightness(Some(glass.frost())));
            assert!(
                (page - behind_glass).abs() < 3.0,
                "scale {scale}: page {page:.0}, glass {behind_glass:.0}"
            );
        }
    }

    #[test]
    #[ignore = "prints timings of the document named in RECTO_DOCUMENTS"]
    fn timings() {
        let path = std::env::var("RECTO_DOCUMENTS").unwrap();
        let document = Document::open(path.as_ref(), None).unwrap();
        let insights = Insights::default();
        let mut painter = Painter::new(&document, &insights);
        let glass = crate::glass::Glass {
            blur_pixels: 25.0,
            ..crate::glass::Glass::default()
        };
        let looks = [
            ("plain", None, None),
            ("dark", Some(ReadingColors::DARK), None),
            ("glass", None, Some(glass.frost())),
        ];
        for (name, colors, frost) in looks {
            for scale in [2.5, 10.0] {
                let mut painted = Vec::new();
                let mut encoded_after = Vec::new();
                let mut sent = Vec::new();
                for index in 0..60 {
                    let page = index * document.page_count() / 60;
                    let size = document.page_size(page).unwrap();
                    let sheet = Sheet {
                        raster: Raster::at_scale(size, scale),
                        look: Look {
                            colors,
                            annotations: true,
                            frost,
                            edition: Edition(0),
                        },
                    };
                    let area = PageRect {
                        left: 150.0,
                        top: 300.0,
                        right: 151.0,
                        bottom: 301.0,
                    };
                    let job = Job {
                        id: 0,
                        document: Edition(0),
                        page,
                        sheet,
                        regions: sheet.tiles_touching(area, size),
                    };
                    for repetition in 0..2 {
                        let mut encoded = Vec::new();
                        let mut encoding = Duration::ZERO;
                        let started = Instant::now();
                        painter
                            .paint(
                                &job,
                                || true,
                                |index, region, canvas| {
                                    let paper = canvas[..4].try_into().unwrap();
                                    let started = Instant::now();
                                    crate::wire::encode_picture(
                                        &mut encoded,
                                        0,
                                        index,
                                        region,
                                        paper,
                                        canvas,
                                    );
                                    encoding += started.elapsed();
                                },
                            )
                            .unwrap();
                        if repetition == 1 {
                            painted.push(started.elapsed() - encoding);
                            encoded_after.push(encoding);
                            sent.push(encoded.len());
                        }
                    }
                }
                painted.sort();
                encoded_after.sort();
                sent.sort_unstable();
                println!(
                    "{name:<6} scale {scale:<4} paint {:.2?} encode {:.2?} bytes {}",
                    painted[30], encoded_after[30], sent[30]
                );
            }
        }
    }

    #[test]
    #[ignore = "prints timings of the document named in RECTO_DOCUMENTS"]
    fn first_page_timings() {
        let path = std::env::var("RECTO_DOCUMENTS").unwrap();
        let document = Document::open(path.as_ref(), None).unwrap();
        let size = document.page_size(0).unwrap();
        let mut medians = Vec::new();
        for (name, colors) in [("plain", None), ("dark", Some(ReadingColors::DARK))] {
            let sheet = Sheet {
                raster: Raster::at_scale(size, 1.667),
                look: Look {
                    colors,
                    annotations: true,
                    frost: None,
                    edition: Edition(0),
                },
            };
            let mut times: Vec<Duration> = (0..30)
                .map(|_| {
                    let started = Instant::now();
                    paint(&document, 0, sheet, vec![sheet.raster.whole()]);
                    started.elapsed()
                })
                .collect();
            times.sort();
            println!("{name:<6} first page of a new painter {:.2?}", times[15]);
            medians.push(times[15]);
        }
        println!(
            "dark costs {:.2?} more",
            medians[1].saturating_sub(medians[0])
        );
    }
}
