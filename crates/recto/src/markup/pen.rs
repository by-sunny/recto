use kurbo::{BezPath, Point, Vec2};
use recto_document::PagePoint;

const CLOSEST_POINTS: f32 = 0.35;
const SMOOTHING_ROUNDS: usize = 3;
const TOLERANCE: f32 = 0.06;
const SIMPLIFIED_AT_ONCE: usize = 160;
const MOST_POINTS: usize = 20_000;
const DOT_LENGTH: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Thickness {
    Thin,
    #[default]
    Medium,
    Thick,
}

impl Thickness {
    pub const ALL: [Self; 3] = [Self::Thin, Self::Medium, Self::Thick];

    pub fn points(self) -> f32 {
        match self {
            Self::Thin => 1.0,
            Self::Medium => 2.0,
            Self::Thick => 5.0,
        }
    }

    pub fn of_width(width: f32) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|thickness| (thickness.points() - width).abs() < 0.05)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Stroke {
    points: Vec<PagePoint>,
    scale: f32,
}

impl Stroke {
    pub fn begin(at: PagePoint, scale: f32) -> Self {
        Self {
            points: vec![at],
            scale: scale.max(0.01),
        }
    }

    pub fn extend(&mut self, to: PagePoint) -> bool {
        let Some(last) = self.points.last() else {
            self.points.push(to);
            return true;
        };
        let is_new = distance(*last, to) * self.scale >= CLOSEST_POINTS;
        if is_new && self.points.len() < MOST_POINTS {
            self.points.push(to);
        }
        is_new
    }

    pub fn curve(&self) -> Vec<PagePoint> {
        smoothed(&self.points)
    }

    pub fn finish(&self) -> Vec<PagePoint> {
        let points = smoothed(&self.points);
        let mut finished = Vec::with_capacity(points.len() / 2);
        let mut start = 0;
        while start + 1 < points.len() {
            let end = (start + SIMPLIFIED_AT_ONCE).min(points.len() - 1);
            finished.pop();
            finished.extend(simplified(&points[start..=end], TOLERANCE));
            start = end;
        }
        if finished.is_empty() {
            return points;
        }
        finished
    }
}

pub fn smooth_path(points: &[PagePoint]) -> BezPath {
    let mut points: Vec<Point> = points
        .iter()
        .map(|point| Point::new(point.x.into(), point.y.into()))
        .collect();
    points.dedup_by(|next, previous| next.distance_squared(*previous) < 1e-6);
    let mut path = BezPath::new();
    let Some(first) = points.first().copied() else {
        return path;
    };
    path.move_to(first);
    if points.len() == 1 {
        path.line_to(first + Vec2::new(DOT_LENGTH, 0.0));
    }
    for index in 1..points.len() {
        let (start, end) = (points[index - 1], points[index]);
        let before = points[index.saturating_sub(2)];
        let after = points[(index + 1).min(points.len() - 1)];
        let longest = start.distance(end) / 3.0;
        path.curve_to(
            start + at_most((end - before) / 6.0, longest),
            end - at_most((after - start) / 6.0, longest),
            end,
        );
    }
    path
}

fn at_most(tangent: Vec2, longest: f64) -> Vec2 {
    let length = tangent.hypot();
    if length > longest && length > 0.0 {
        tangent * (longest / length)
    } else {
        tangent
    }
}

pub fn distance(from: PagePoint, to: PagePoint) -> f32 {
    (from.x - to.x).hypot(from.y - to.y)
}

fn smoothed(points: &[PagePoint]) -> Vec<PagePoint> {
    let mut smooth = points.to_vec();
    if points.len() < 3 {
        return smooth;
    }
    for _ in 0..SMOOTHING_ROUNDS {
        let mut before = smooth[0];
        for index in 1..smooth.len() - 1 {
            let (own, after) = (smooth[index], smooth[index + 1]);
            smooth[index] = PagePoint {
                x: (before.x + own.x * 2.0 + after.x) / 4.0,
                y: (before.y + own.y * 2.0 + after.y) / 4.0,
            };
            before = own;
        }
    }
    smooth
}

fn simplified(points: &[PagePoint], tolerance: f32) -> Vec<PagePoint> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut kept = vec![false; points.len()];
    kept[0] = true;
    kept[points.len() - 1] = true;
    let mut open = vec![(0, points.len() - 1)];
    while let Some((from, to)) = open.pop() {
        let farthest = (from + 1..to)
            .map(|index| {
                (
                    index,
                    distance_to_line(points[index], points[from], points[to]),
                )
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((index, away)) = farthest
            && away > tolerance
        {
            kept[index] = true;
            open.push((from, index));
            open.push((index, to));
        }
    }
    points
        .iter()
        .zip(kept)
        .filter_map(|(point, keep)| keep.then_some(*point))
        .collect()
}

fn distance_to_line(point: PagePoint, from: PagePoint, to: PagePoint) -> f32 {
    let (across, down) = (to.x - from.x, to.y - from.y);
    let length = across.hypot(down);
    if length < 1e-4 {
        return distance(point, from);
    }
    let along = ((point.x - from.x) * across + (point.y - from.y) * down) / (length * length);
    let along = along.clamp(0.0, 1.0);
    distance(
        point,
        PagePoint {
            x: from.x + across * along,
            y: from.y + down * along,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> PagePoint {
        PagePoint { x, y }
    }

    #[test]
    fn points_that_do_not_move_are_left_out() {
        let mut stroke = Stroke::begin(at(10.0, 10.0), 1.0);
        assert!(!stroke.extend(at(10.1, 10.0)));
        assert!(stroke.extend(at(11.0, 10.0)));
        assert_eq!(stroke.curve().len(), 2);
    }

    #[test]
    fn a_trembling_line_becomes_calm_and_keeps_its_ends() {
        let mut stroke = Stroke::begin(at(0.0, 0.0), 1.0);
        for step in 1..200 {
            let trembling = if step % 2 == 0 { 0.5 } else { -0.5 };
            stroke.extend(at(step as f32, trembling));
        }
        let finished = stroke.finish();
        let middle = &finished[2..finished.len() - 2];
        assert!(middle.iter().all(|point| point.y.abs() < 0.2));
        assert_eq!(finished.first(), Some(&at(0.0, 0.0)));
        assert_eq!(finished.last(), Some(&at(199.0, -0.5)));
    }

    #[test]
    fn a_circle_keeps_its_shape_with_few_points() {
        let mut stroke = Stroke::begin(at(100.0, 0.0), 1.0);
        for step in 1..=720 {
            let angle = (step as f32 / 2.0).to_radians();
            stroke.extend(at(100.0 * angle.cos(), 100.0 * angle.sin()));
        }
        let finished = stroke.finish();
        assert!(finished.len() < stroke.points.len() / 4);
        let radius = |point: &PagePoint| point.x.hypot(point.y);
        assert!(
            finished
                .iter()
                .all(|point| (radius(point) - 100.0).abs() < 0.3)
        );
    }

    #[test]
    fn a_single_point_survives() {
        assert_eq!(Stroke::begin(at(3.0, 4.0), 1.0).finish(), [at(3.0, 4.0)]);
    }
}
