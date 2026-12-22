pub struct Raster {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1_u64 << 24) as f32
    }

    fn bell(&mut self) -> f32 {
        (0..6).map(|_| self.roll()).sum::<f32>() / 3.0 - 1.0
    }
}

impl Raster {
    fn at(&self, x: isize, y: isize, channel: usize) -> f32 {
        let x = x.clamp(0, self.width as isize - 1) as usize;
        let y = y.clamp(0, self.height as isize - 1) as usize;
        f32::from(self.rgb[(y * self.width + x) * 3 + channel])
    }

    fn remade(
        &self,
        width: usize,
        height: usize,
        mut value: impl FnMut(usize, usize, usize) -> f32,
    ) -> Self {
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                for channel in 0..3 {
                    rgb.push(value(x, y, channel).round().clamp(0.0, 255.0) as u8);
                }
            }
        }
        Self { width, height, rgb }
    }

    pub fn noisy(&self, strength: f32, seed: u64) -> Self {
        let mut dice = Dice::new(seed);
        self.remade(self.width, self.height, |x, y, channel| {
            self.at(x as isize, y as isize, channel) + dice.bell() * strength
        })
    }

    pub fn blurred(&self) -> Self {
        self.remade(self.width, self.height, |x, y, channel| {
            let (x, y) = (x as isize, y as isize);
            let mut sum = 0.0;
            for down in -1..=1 {
                for across in -1..=1 {
                    sum += self.at(x + across, y + down, channel);
                }
            }
            sum / 9.0
        })
    }

    pub fn shrunk(&self, factor: usize) -> Self {
        let share = 1.0 / (factor * factor) as f32;
        self.remade(
            self.width / factor,
            self.height / factor,
            |x, y, channel| {
                let mut sum = 0.0;
                for part in 0..factor * factor {
                    let (across, down) = (x * factor + part % factor, y * factor + part / factor);
                    sum += self.at(across as isize, down as isize, channel);
                }
                sum * share
            },
        )
    }

    pub fn faded(&self) -> Self {
        let (width, height) = (self.width as f32, self.height as f32);
        self.remade(self.width, self.height, |x, y, channel| {
            let value = self.at(x as isize, y as isize, channel);
            let paper = 235.0 - 60.0 * (x as f32 / width) * (y as f32 / height);
            let paper = paper - [0.0, 6.0, 22.0][channel];
            60.0 + (paper - 60.0) * value / 255.0
        })
    }

    pub fn turned(&self, quarters: usize) -> Self {
        match quarters % 4 {
            1 => self.remade(self.height, self.width, |x, y, channel| {
                self.at(y as isize, (self.height - 1 - x) as isize, channel)
            }),
            2 => self.remade(self.width, self.height, |x, y, channel| {
                let (x, y) = (self.width - 1 - x, self.height - 1 - y);
                self.at(x as isize, y as isize, channel)
            }),
            3 => self.remade(self.height, self.width, |x, y, channel| {
                self.at((self.width - 1 - y) as isize, x as isize, channel)
            }),
            _ => self.remade(self.width, self.height, |x, y, channel| {
                self.at(x as isize, y as isize, channel)
            }),
        }
    }
}
