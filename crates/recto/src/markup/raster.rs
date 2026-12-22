use kurbo::{Affine, BezPath, PathEl, Point};

const FLATNESS: f64 = 0.02;

pub struct Coverage {
    pub width: usize,
    pub height: usize,
    pub levels: Vec<u8>,
}

pub fn covered(path: &BezPath, transform: Affine, width: usize, height: usize) -> Coverage {
    let mut sums = vec![0.0_f32; (width + 2) * height];
    let mut start = Point::ZERO;
    let mut current = Point::ZERO;
    let mut line = |from: Point, to: Point| add_line(&mut sums, width, height, from, to);
    kurbo::flatten(transform * path, FLATNESS, |element| match element {
        PathEl::MoveTo(to) => {
            line(current, start);
            start = to;
            current = to;
        }
        PathEl::LineTo(to) => {
            line(current, to);
            current = to;
        }
        PathEl::ClosePath => {
            line(current, start);
            current = start;
        }
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => {}
    });
    line(current, start);
    let mut levels = Vec::with_capacity(width * height);
    for row in sums.chunks_exact(width + 2) {
        let mut sum = 0.0;
        for value in &row[..width] {
            sum += value;
            levels.push((sum.abs().min(1.0) * 255.0).round() as u8);
        }
    }
    Coverage {
        width,
        height,
        levels,
    }
}

fn add_line(sums: &mut [f32], width: usize, height: usize, from: Point, to: Point) {
    if from.y == to.y
        || ![from.x, from.y, to.x, to.y]
            .iter()
            .all(|value| value.is_finite())
    {
        return;
    }
    let (direction, upper, lower) = if from.y < to.y {
        (1.0, from, to)
    } else {
        (-1.0, to, from)
    };
    let slope = (lower.x - upper.x) / (lower.y - upper.y);
    let first = upper.y.max(0.0).floor() as usize;
    let last = (lower.y.min(height as f64).ceil().max(0.0)) as usize;
    for row in first..last.min(height) {
        let top = upper.y.max(row as f64);
        let bottom = lower.y.min(row as f64 + 1.0);
        if bottom <= top {
            continue;
        }
        let depth = (bottom - top) as f32 * direction;
        let limit = width as f64;
        let x0 = (upper.x + (top - upper.y) * slope).clamp(0.0, limit);
        let x1 = (upper.x + (bottom - upper.y) * slope).clamp(0.0, limit);
        spread(
            &mut sums[row * (width + 2)..(row + 1) * (width + 2)],
            x0,
            x1,
            depth,
        );
    }
}

fn spread(row: &mut [f32], x0: f64, x1: f64, depth: f32) {
    let (left, right) = if x0 < x1 { (x0, x1) } else { (x1, x0) };
    let first = left.floor() as usize;
    let end = right.ceil() as usize;
    if end <= first + 1 {
        let middle = ((left + right) / 2.0 - first as f64) as f32;
        row[first] += depth * (1.0 - middle);
        row[first + 1] += depth * middle;
        return;
    }
    let per_column = depth / (right - left) as f32;
    let mut before = 0.0;
    for (column, sum) in row.iter_mut().enumerate().take(end).skip(first) {
        let from = left.max(column as f64);
        let to = right.min(column as f64 + 1.0);
        let share = (to - from) as f32 * per_column;
        let middle = ((from + to) / 2.0 - column as f64) as f32;
        let own = share * (1.0 - middle);
        *sum += before + own;
        before = share * middle;
    }
    row[end] += before;
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{Circle, Rect, Shape};

    #[test]
    fn a_rectangle_covers_exactly_its_area() {
        let path = Rect::new(1.5, 1.0, 4.0, 3.5).to_path(0.1);
        let coverage = covered(&path, Affine::IDENTITY, 6, 5);
        let row = |index: usize| &coverage.levels[index * 6..(index + 1) * 6];
        assert_eq!(row(0), [0; 6]);
        assert_eq!(row(1), [0, 128, 255, 255, 0, 0]);
        assert_eq!(row(3), [0, 64, 128, 128, 0, 0]);
    }

    #[test]
    fn a_circle_has_its_area_in_any_direction() {
        let path = Circle::new((20.0, 20.0), 15.0).to_path(0.01);
        for path in [path.clone(), path.reverse_subpaths()] {
            let coverage = covered(&path, Affine::IDENTITY, 40, 40);
            let sum: f64 = coverage.levels.iter().map(|level| f64::from(*level)).sum();
            let area = sum / 255.0;
            assert!((area - 706.86).abs() < 1.5, "{area}");
        }
    }

    #[test]
    fn a_shape_outside_the_picture_does_no_harm() {
        let path = Circle::new((-20.0, 500.0), 900.0).to_path(0.1);
        let coverage = covered(&path, Affine::IDENTITY, 10, 10);
        assert!(coverage.levels.iter().all(|level| *level == 255));
        let away = Circle::new((-50.0, -50.0), 10.0).to_path(0.1);
        let coverage = covered(&away, Affine::IDENTITY, 10, 10);
        assert!(coverage.levels.iter().all(|level| *level == 0));
    }
}
