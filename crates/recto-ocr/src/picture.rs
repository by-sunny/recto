const CHANNELS: usize = 3;
const MOST_SAMPLES_PER_PIXEL: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Strip {
    pub(crate) origin: (f32, f32),
    pub(crate) along: (f32, f32),
    pub(crate) down: (f32, f32),
}

impl Picture {
    pub fn from_rgb(width: u32, height: u32, rgb: Vec<u8>) -> Option<Self> {
        let (width, height) = (width as usize, height as usize);
        let expected = width.checked_mul(height)?.checked_mul(CHANNELS)?;
        (width > 0 && height > 0 && rgb.len() == expected).then_some(Self { width, height, rgb })
    }

    pub fn from_bgra(width: u32, height: u32, bgra: &[u8]) -> Option<Self> {
        let rgb = bgra
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[2], pixel[1], pixel[0]])
            .collect();
        Self::from_rgb(width, height, rgb)
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub(crate) fn rgb(&self) -> &[u8] {
        &self.rgb
    }

    fn pixel(&self, x: usize, y: usize) -> [f32; CHANNELS] {
        let at = (y * self.width + x) * CHANNELS;
        match self.rgb.get(at..at + CHANNELS) {
            Some(pixel) => [pixel[0].into(), pixel[1].into(), pixel[2].into()],
            None => [255.0; CHANNELS],
        }
    }

    fn between_pixels(&self, x: f32, y: f32) -> [f32; CHANNELS] {
        let x = (x - 0.5).clamp(0.0, (self.width - 1) as f32);
        let y = (y - 0.5).clamp(0.0, (self.height - 1) as f32);
        let (left, top) = (x as usize, y as usize);
        let (right, bottom) = (
            (left + 1).min(self.width - 1),
            (top + 1).min(self.height - 1),
        );
        let (across, down) = (x - left as f32, y - top as f32);
        let corners = [
            (self.pixel(left, top), (1.0 - across) * (1.0 - down)),
            (self.pixel(right, top), across * (1.0 - down)),
            (self.pixel(left, bottom), (1.0 - across) * down),
            (self.pixel(right, bottom), across * down),
        ];
        std::array::from_fn(|channel| {
            corners
                .iter()
                .map(|(pixel, share)| pixel[channel] * share)
                .sum()
        })
    }

    pub(crate) fn sample(&self, strip: &Strip, width: usize, height: usize) -> Vec<[f32; 3]> {
        let step = |vector: (f32, f32)| (vector.0.hypot(vector.1).ceil() as usize).max(1);
        let across = step(strip.along).min(MOST_SAMPLES_PER_PIXEL);
        let down = step(strip.down).min(MOST_SAMPLES_PER_PIXEL);
        let share = 1.0 / (across * down) as f32;
        let mut samples = Vec::with_capacity(width * height);
        for row in 0..height {
            for column in 0..width {
                let mut sum = [0.0; CHANNELS];
                for part in 0..across * down {
                    let u = column as f32 + ((part % across) as f32 + 0.5) / across as f32;
                    let v = row as f32 + ((part / across) as f32 + 0.5) / down as f32;
                    let pixel = self.between_pixels(
                        strip.origin.0 + u * strip.along.0 + v * strip.down.0,
                        strip.origin.1 + u * strip.along.1 + v * strip.down.1,
                    );
                    for (total, value) in sum.iter_mut().zip(pixel) {
                        *total += value;
                    }
                }
                samples.push(sum.map(|value| value * share));
            }
        }
        samples
    }

    pub(crate) fn scaled(&self, area: Window, width: usize, height: usize) -> Vec<[f32; 3]> {
        let columns = weights(area.left, area.width, self.width, width);
        let rows = weights(area.top, area.height, self.height, height);
        let first_row = rows.first().map_or(0, |row| row.first);
        let end_row = rows.iter().map(|row| row.first + row.shares.len()).max();
        let mut narrowed = Vec::new();
        for y in first_row..end_row.unwrap_or(first_row) {
            narrowed.extend(columns.iter().map(|column| {
                let mut sum = [0.0; CHANNELS];
                for (offset, share) in column.shares.iter().enumerate() {
                    let pixel = self.pixel(column.first + offset, y);
                    for (total, value) in sum.iter_mut().zip(pixel) {
                        *total += value * share;
                    }
                }
                sum
            }));
        }
        let mut result = Vec::with_capacity(width * height);
        for row in &rows {
            for x in 0..width {
                let mut sum = [0.0; CHANNELS];
                for (offset, share) in row.shares.iter().enumerate() {
                    let pixel = narrowed[(row.first - first_row + offset) * width + x];
                    for (total, value) in sum.iter_mut().zip(pixel) {
                        *total += value * share;
                    }
                }
                result.push(sum);
            }
        }
        result
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Window {
    pub(crate) left: usize,
    pub(crate) top: usize,
    pub(crate) width: usize,
    pub(crate) height: usize,
}

struct Weights {
    first: usize,
    shares: Vec<f32>,
}

fn weights(start: usize, length: usize, limit: usize, count: usize) -> Vec<Weights> {
    let scale = length as f32 / count as f32;
    let reach = scale.max(1.0);
    (0..count)
        .map(|index| {
            let center = start as f32 + (index as f32 + 0.5) * scale - 0.5;
            let first = (center - reach).ceil().max(0.0) as usize;
            let first = first.min(limit - 1);
            let last = ((center + reach).floor().max(0.0) as usize).clamp(first, limit - 1);
            let mut shares: Vec<f32> = (first..=last)
                .map(|at| (1.0 - (at as f32 - center).abs() / reach).max(0.0))
                .collect();
            let sum: f32 = shares.iter().sum();
            if sum > 0.0 {
                shares.iter_mut().for_each(|share| *share /= sum);
            } else {
                shares = vec![1.0];
            }
            Weights { first, shares }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: u32, height: u32) -> Picture {
        let rgb = (0..height)
            .flat_map(|y| (0..width).flat_map(move |x| [x as u8, y as u8, 7]))
            .collect();
        Picture::from_rgb(width, height, rgb).unwrap()
    }

    #[test]
    fn sizes_that_do_not_fit_are_refused() {
        assert!(Picture::from_rgb(2, 2, vec![0; 11]).is_none());
        assert!(Picture::from_rgb(0, 2, Vec::new()).is_none());
        assert!(Picture::from_rgb(u32::MAX, u32::MAX, Vec::new()).is_none());
        assert!(Picture::from_bgra(1, 1, &[1, 2, 3, 4]).is_some());
    }

    #[test]
    fn scaling_keeps_brightness_and_place() {
        let picture = gradient(200, 100);
        let whole = Window {
            left: 0,
            top: 0,
            width: 200,
            height: 100,
        };
        let half = picture.scaled(whole, 100, 50);
        assert_eq!(half.len(), 5000);
        let middle = half[25 * 100 + 50];
        assert!((middle[0] - 100.5).abs() < 0.6, "{middle:?}");
        assert!((middle[1] - 50.5).abs() < 0.6, "{middle:?}");
        assert!((middle[2] - 7.0).abs() < 0.01);
        let enlarged = picture.scaled(whole, 400, 200);
        assert!((enlarged[100 * 400 + 200][0] - 99.75).abs() < 0.3);
    }

    #[test]
    fn strips_can_run_in_any_direction() {
        let picture = gradient(200, 100);
        let upwards = Strip {
            origin: (20.0, 90.0),
            along: (0.0, -1.0),
            down: (1.0, 0.0),
        };
        let samples = picture.sample(&upwards, 50, 10);
        assert!((samples[0][0] - 20.0).abs() < 0.01 && (samples[0][1] - 89.0).abs() < 0.01);
        let last = samples[9 * 50 + 49];
        assert!((last[0] - 29.0).abs() < 0.01 && (last[1] - 40.0).abs() < 0.01);
    }
}
