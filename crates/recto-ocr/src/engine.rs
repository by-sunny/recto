use crate::alphabet::Alphabet;
use crate::detection::{Spot, find_text};
use crate::lines::{Piece, assemble};
use crate::models::Models;
use crate::picture::Picture;
use crate::recognition::{read, width_of};
use crate::shape::Slab;
use rayon::prelude::*;
use recto_document::{PagePoint, PageRect};
use recto_text::RecognizedLine;
use rten::{Model, ModelOptions, OpRegistry, RunError, RunOptions, ThreadPool, op_registry};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;
use thread_priority::{ThreadPriority, set_current_thread_priority};

const FINDING_DOTS_PER_INCH: f32 = 137.0;
const POINTS_PER_INCH: f32 = 72.0;
const MOST_FINDING_PIXELS: f32 = 7.0e6;
const MOST_STRIP_COLUMNS: usize = 400_000;
const LARGEST_SPOTS_FIRST: usize = 1_500;
const UPRIGHT_ENOUGH: f32 = std::f32::consts::FRAC_PI_4;
const CLEARLY_TALL: f32 = 1.6;
const TELLS_DIRECTION: f32 = 3.0;
const SAMPLES: usize = 5;
const DOUBTFUL_PAGE: f32 = 0.8;
const CLEARLY_BETTER: f32 = 0.1;
const SHARE_IN_UNREAD_AREA: f32 = 0.3;

#[derive(Debug, thiserror::Error)]
pub enum Failure {
    #[error("the work was cancelled")]
    Cancelled,
    #[error("the page could not be drawn")]
    Undrawable,
    #[error("the reading process ended unexpectedly")]
    Lost,
    #[error("a model could not be loaded")]
    Unloadable(#[from] rten::LoadError),
    #[error("a model could not be run")]
    Model(#[from] RunError),
    #[error("a model does not have the expected form")]
    UnexpectedModel,
}

pub struct Recognizer {
    finder: Model,
    reader: Model,
    alphabet: Alphabet,
    options: RunOptions,
    pool: Arc<ThreadPool>,
    speed: Mutex<Speed>,
}

#[derive(Default)]
struct Speed {
    best: Option<f32>,
    last: f32,
}

pub struct Request<'r> {
    pub pixels_per_point: f32,
    pub unread: &'r [PageRect],
    pub keep_going: &'r (dyn Fn() -> bool + Sync),
}

impl Request<'_> {
    pub fn whole_page(pixels_per_point: f32) -> Self {
        Self {
            pixels_per_point,
            unread: &[],
            keep_going: &|| true,
        }
    }

    fn check(&self) -> Result<(), Failure> {
        if (self.keep_going)() {
            Ok(())
        } else {
            Err(Failure::Cancelled)
        }
    }

    fn wants(&self, slab: &Slab) -> bool {
        if self.unread.is_empty() {
            return true;
        }
        let samples = (0..3).flat_map(|row| (0..9).map(move |column| (column, row)));
        let hits = samples
            .filter(|&(column, row)| {
                let along = (column as f32 - 4.0) / 9.0 * slab.length;
                let down = (row as f32 - 1.0) / 4.0 * slab.height;
                let (x, y) = slab.point(along, down);
                let point = PagePoint {
                    x: x / self.pixels_per_point,
                    y: y / self.pixels_per_point,
                };
                self.unread.iter().any(|area| area.contains(point))
            })
            .count();
        hits as f32 >= 27.0 * SHARE_IN_UNREAD_AREA
    }
}

impl Recognizer {
    pub fn new(models: Models, threads: usize) -> Result<Self, Failure> {
        let options = ModelOptions::with_ops(needed_operations());
        let pool = Arc::new(ThreadPool::with_num_threads(threads.max(1)));
        Ok(Self {
            finder: models.finder.load(&options)?,
            reader: models.reader.load(&options)?,
            alphabet: Alphabet::from_lines(&models.alphabet),
            options: RunOptions::default().with_thread_pool(Some(Arc::clone(&pool))),
            pool,
            speed: Mutex::default(),
        })
    }

    pub(crate) fn work_quietly(&self) {
        self.pool.run(|| {
            rayon::broadcast(|_| {
                let _ = set_current_thread_priority(ThreadPriority::Min);
            });
        });
    }

    pub(crate) fn slowness(&self) -> f32 {
        let speed = self.speed.lock().unwrap_or_else(PoisonError::into_inner);
        speed.best.map_or(1.0, |best| speed.last / best)
    }

    fn note_speed(&self, started: Instant, pixels: f32) {
        let time = started.elapsed().as_secs_f32() / pixels.max(1.0);
        let mut speed = self.speed.lock().unwrap_or_else(PoisonError::into_inner);
        speed.last = time;
        speed.best = Some(speed.best.map_or(time, |best| best.min(time)));
    }

    pub fn read(
        &self,
        picture: &Picture,
        request: &Request<'_>,
    ) -> Result<Vec<RecognizedLine>, Failure> {
        request.check()?;
        let wanted = FINDING_DOTS_PER_INCH / (POINTS_PER_INCH * request.pixels_per_point);
        let area = picture.width() as f32 * picture.height() as f32;
        let scale = wanted.min((MOST_FINDING_PIXELS / area).sqrt());
        let started = Instant::now();
        let mut spots = find_text(
            &self.finder,
            &self.options,
            picture,
            scale,
            request.keep_going,
        )?;
        self.note_speed(started, area * scale * scale);
        spots.retain(|spot| request.wants(&spot.slab));
        limit_effort(&mut spots);
        let pieces = self
            .pool
            .run(|| self.read_spots(picture, &spots, request))?;
        Ok(assemble(pieces, request.pixels_per_point))
    }

    fn read_slab(
        &self,
        picture: &Picture,
        slab: &Slab,
        request: &Request<'_>,
    ) -> Result<Option<Piece>, Failure> {
        request.check()?;
        let (reading, ink) = read(&self.reader, &self.options, &self.alphabet, picture, slab)?;
        Ok(Piece::new(slab, &reading, &ink))
    }

    fn read_all(
        &self,
        picture: &Picture,
        slabs: &[Slab],
        request: &Request<'_>,
    ) -> Result<Vec<Option<Piece>>, Failure> {
        slabs
            .par_iter()
            .map(|slab| self.read_slab(picture, slab, request))
            .collect()
    }

    fn read_spots(
        &self,
        picture: &Picture,
        spots: &[Spot],
        request: &Request<'_>,
    ) -> Result<Vec<Piece>, Failure> {
        let slabs: Vec<Slab> = spots.iter().map(|spot| spot.slab).collect();
        let is_on_its_side = tells_a_side_view(&slabs);
        let (main, others): (Vec<Slab>, Vec<Slab>) = slabs
            .iter()
            .partition(|slab| is_level(slab) != is_on_its_side);
        let mut pieces = self.read_main(picture, main, is_on_its_side, request)?;
        pieces.extend(self.read_others(picture, &others, is_on_its_side, request)?);
        Ok(pieces)
    }

    fn read_main(
        &self,
        picture: &Picture,
        slabs: Vec<Slab>,
        is_on_its_side: bool,
        request: &Request<'_>,
    ) -> Result<Vec<Piece>, Failure> {
        let samples = longest(&slabs);
        let turned = |slabs: &[Slab]| slabs.iter().map(|slab| slab.turned(2)).collect::<Vec<_>>();
        if is_on_its_side {
            let first = self.read_all(picture, &samples, request)?;
            let second = self.read_all(picture, &turned(&samples), request)?;
            let slabs = if certainty_of(&second) > certainty_of(&first) {
                turned(&slabs)
            } else {
                slabs
            };
            let pieces = self.read_all(picture, &slabs, request)?;
            return Ok(pieces.into_iter().flatten().collect());
        }
        let pieces = self.read_all(picture, &slabs, request)?;
        let certainty = certainty_of(&pieces);
        if certainty < DOUBTFUL_PAGE && !samples.is_empty() {
            let upright = certainty_of(&self.read_all(picture, &samples, request)?);
            let overhead = certainty_of(&self.read_all(picture, &turned(&samples), request)?);
            if overhead > upright + CLEARLY_BETTER {
                let pieces = self.read_all(picture, &turned(&slabs), request)?;
                return Ok(pieces.into_iter().flatten().collect());
            }
        }
        Ok(pieces.into_iter().flatten().collect())
    }

    fn read_others(
        &self,
        picture: &Picture,
        slabs: &[Slab],
        is_on_its_side: bool,
        request: &Request<'_>,
    ) -> Result<Vec<Piece>, Failure> {
        let best: Vec<Option<Piece>> = slabs
            .par_iter()
            .map(|slab| {
                let is_clear = slab.elongation() >= CLEARLY_TALL;
                let across: &[u8] = if is_on_its_side { &[0, 2] } else { &[3, 1] };
                let quarters: &[u8] = if is_clear { &[0, 2] } else { across };
                let mut best: Option<Piece> = None;
                for &turn in quarters {
                    let piece = self.read_slab(picture, &slab.turned(turn), request)?;
                    let certainty =
                        |piece: &Option<Piece>| piece.as_ref().map_or(0.0, |piece| piece.certainty);
                    if certainty(&piece) > certainty(&best) {
                        best = piece;
                    }
                }
                Ok(best)
            })
            .collect::<Result<_, Failure>>()?;
        Ok(best.into_iter().flatten().collect())
    }
}

fn needed_operations() -> OpRegistry {
    op_registry!(
        Add,
        AveragePool,
        BatchNormalization,
        Cast,
        Concat,
        Conv,
        ConvTranspose,
        Div,
        Erf,
        GlobalAveragePool,
        HardSigmoid,
        Identity,
        MatMul,
        MaxPool,
        Mul,
        Pow,
        ReduceMean,
        Relu,
        Reshape,
        Resize,
        Shape,
        Sigmoid,
        Slice,
        Softmax,
        Sqrt,
        Squeeze,
        Sub,
        Transpose,
        Unsqueeze
    )
}

fn is_level(slab: &Slab) -> bool {
    slab.angle().abs() <= UPRIGHT_ENOUGH
}

fn tells_a_side_view(slabs: &[Slab]) -> bool {
    let (mut level, mut steep) = (0.0, 0.0);
    for slab in slabs
        .iter()
        .filter(|slab| slab.elongation() >= TELLS_DIRECTION)
    {
        if is_level(slab) {
            level += slab.length;
        } else {
            steep += slab.length;
        }
    }
    steep > level
}

fn longest(slabs: &[Slab]) -> Vec<Slab> {
    let mut slabs: Vec<Slab> = slabs
        .iter()
        .filter(|slab| slab.elongation() >= TELLS_DIRECTION)
        .copied()
        .collect();
    slabs.sort_by(|a, b| b.length.total_cmp(&a.length));
    slabs.truncate(SAMPLES);
    slabs
}

fn certainty_of(pieces: &[Option<Piece>]) -> f32 {
    let (mut sum, mut weight) = (0.0, 0.0);
    for piece in pieces {
        let length = piece.as_ref().map_or(1.0, Piece::weight);
        sum += piece.as_ref().map_or(0.0, |piece| piece.certainty) * length;
        weight += length;
    }
    if weight > 0.0 { sum / weight } else { 1.0 }
}

fn limit_effort(spots: &mut Vec<Spot>) {
    let total: usize = spots.iter().map(|spot| width_of(&spot.slab)).sum();
    if total <= MOST_STRIP_COLUMNS && spots.len() <= LARGEST_SPOTS_FIRST {
        return;
    }
    spots.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut columns = 0;
    let affordable = spots
        .iter()
        .take(LARGEST_SPOTS_FIRST)
        .take_while(|spot| {
            columns += width_of(&spot.slab);
            columns <= MOST_STRIP_COLUMNS
        })
        .count();
    spots.truncate(affordable);
}
