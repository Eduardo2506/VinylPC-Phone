use std::f32::consts::{FRAC_1_SQRT_2, PI, TAU};

pub const SOUND: f32 = 343.0;

pub struct Fft {
    order: Vec<usize>,
    turns: Vec<(f32, f32)>,
}

impl Fft {
    pub fn new(size: usize) -> Self {
        let bits = size.trailing_zeros();
        let order = (0..size).map(|i| (i as u32).reverse_bits() as usize >> (32 - bits)).collect();
        let turns = (0..size / 2).map(|k| (TAU * k as f32 / size as f32).sin_cos()).map(|(sin, cos)| (cos, sin)).collect();
        Self { order, turns }
    }

    pub fn run(&self, re: &mut [f32], im: &mut [f32], back: bool) {
        let size = self.order.len();
        for (i, &j) in self.order.iter().enumerate() {
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let sign = if back { 1.0 } else { -1.0 };
        let mut half = 1;
        while half < size {
            let step = size / (half * 2);
            for (re, im) in re.chunks_exact_mut(half * 2).zip(im.chunks_exact_mut(half * 2)) {
                let ((ra, rb), (ia, ib)) = (re.split_at_mut(half), im.split_at_mut(half));
                for k in 0..half {
                    let (wr, wi) = (self.turns[k * step].0, self.turns[k * step].1 * sign);
                    let (tr, ti) = (rb[k] * wr - ib[k] * wi, rb[k] * wi + ib[k] * wr);
                    (rb[k], ib[k]) = (ra[k] - tr, ia[k] - ti);
                    ra[k] += tr;
                    ia[k] += ti;
                }
            }
            half *= 2;
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    pub fn new(rate: f32, cut: f32, low: bool) -> Self {
        let (sin, cos) = (TAU * cut / rate).sin_cos();
        let alpha = sin / (2.0 * FRAC_1_SQRT_2);
        let whole = 1.0 + alpha;
        let edge = if low { (1.0 - cos) / 2.0 } else { (1.0 + cos) / 2.0 };
        let middle = if low { 1.0 - cos } else { -(1.0 + cos) };
        Self { b: [edge / whole, middle / whole, edge / whole], a: [-2.0 * cos / whole, (1.0 - alpha) / whole], z: [0.0; 2] }
    }

    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z = [self.b[1] * x - self.a[0] * y + self.z[1], self.b[2] * x - self.a[1] * y];
        y
    }

    pub fn clear(&mut self) {
        self.z = [0.0; 2];
    }
}

pub fn one_pole(rate: f32, cut: f32) -> f32 {
    1.0 - (-TAU * cut.min(rate * 0.45) / rate).exp()
}

pub fn half_cosine(x: f32) -> f32 {
    0.5 - 0.5 * (PI * x.clamp(0.0, 1.0)).cos()
}

pub struct Ring {
    data: Vec<f32>,
    write: usize,
}

impl Ring {
    pub fn new(least: usize) -> Self {
        Self { data: vec![0.0; least.next_power_of_two()], write: 0 }
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn push(&mut self, x: f32) {
        self.data[self.write] = x;
        self.write = (self.write + 1) & (self.data.len() - 1);
    }

    pub fn read(&self, behind: f32) -> f32 {
        let mask = self.data.len() - 1;
        let at = (self.write + mask) as f32 - behind;
        let i = at as usize;
        let (a, b) = (self.data[i & mask], self.data[(i + 1) & mask]);
        a + (b - a) * (at - i as f32)
    }

    pub fn clear(&mut self) {
        self.data.fill(0.0);
    }
}
