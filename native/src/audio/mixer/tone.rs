use super::dsp::{gain, quiet, Biquad, Glide, Line, Pole, Shape};
use super::kinds::Plugin;
use std::f32::consts::{FRAC_PI_4, PI, SQRT_2};

pub struct Utility {
    sides: [Glide; 2],
    width: Glide,
    swap: bool,
}

impl Utility {
    pub fn new(rate: f32) -> Self {
        Self { sides: [Glide::new(rate, 20.0); 2], width: Glide::new(rate, 20.0), swap: false }
    }
}

impl Plugin for Utility {
    fn update(&mut self, v: &[f32]) {
        let (sin, cos) = ((v[1] / 100.0 + 1.0) * FRAC_PI_4).sin_cos();
        let flip = |on: f32| if on > 0.5 { -SQRT_2 } else { SQRT_2 };
        self.sides[0].set(gain(v[0]) * cos * flip(v[3]));
        self.sides[1].set(gain(v[0]) * sin * flip(v[4]));
        self.width.set(v[2] / 100.0);
        self.swap = v[5] > 0.5;
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (l, r) in l.iter_mut().zip(r) {
            let (a, b) = if self.swap { (*r, *l) } else { (*l, *r) };
            let (mid, side) = ((a + b) * 0.5, (a - b) * 0.5 * self.width.next());
            *l = (mid + side) * self.sides[0].next();
            *r = (mid - side) * self.sides[1].next();
        }
    }

    fn clear(&mut self) {
        self.sides.iter_mut().for_each(Glide::land);
        self.width.land();
    }
}

pub struct Stereo {
    rate: f32,
    late: Line,
    bass: [Pole; 2],
    mid: Glide,
    side: Glide,
    mono_bass: bool,
    behind: usize,
    balance: [f32; 2],
}

impl Stereo {
    pub fn new(rate: f32) -> Self {
        let glide = Glide::new(rate, 20.0);
        Self { rate, late: Line::seconds(rate, 0.032), bass: Default::default(), mid: glide, side: glide, mono_bass: false, behind: 0, balance: [1.0; 2] }
    }
}

impl Plugin for Stereo {
    fn update(&mut self, v: &[f32]) {
        self.mid.set(gain(v[1]));
        self.side.set(gain(v[2]) * v[0] / 100.0);
        self.mono_bass = v[3] > 21.0;
        self.bass.iter_mut().for_each(|p| p.tune(self.rate, v[3]));
        self.behind = (v[4] * 0.001 * self.rate) as usize;
        let lean = v[5] / 100.0;
        self.balance = [1.0 - lean.max(0.0), 1.0 + lean.min(0.0)];
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (l, r) in l.iter_mut().zip(r) {
            let (mut a, mut b) = (*l, *r);
            if self.mono_bass {
                let low = [self.bass[0].low(a), self.bass[1].low(b)];
                let middle = (low[0] + low[1]) * 0.5;
                (a, b) = (a - low[0] + middle, b - low[1] + middle);
            }
            let (mid, side) = ((a + b) * 0.5 * self.mid.next(), (a - b) * 0.5 * self.side.next());
            b = mid - side;
            self.late.write(b);
            if self.behind > 0 {
                b = self.late.read(self.behind);
            }
            (*l, *r) = ((mid + side) * self.balance[0], b * self.balance[1]);
        }
    }

    fn clear(&mut self) {
        self.late.clear();
        self.bass.iter_mut().for_each(Pole::clear);
    }
}

pub struct Eq {
    rate: f32,
    bands: [(bool, Biquad); 7],
    out: Glide,
}

impl Eq {
    pub fn new(rate: f32) -> Self {
        Self { rate, bands: Default::default(), out: Glide::new(rate, 20.0) }
    }
}

impl Plugin for Eq {
    fn update(&mut self, v: &[f32]) {
        const FLAT: f32 = std::f32::consts::FRAC_1_SQRT_2;
        let moved = |db: f32| db.abs() > 0.01;
        let wanted = [
            (v[0] > 10.5, Shape::High, v[0], FLAT, 0.0),
            (moved(v[2]), Shape::LowShelf, v[1], FLAT, v[2]),
            (moved(v[4]), Shape::Bell, v[3], v[5], v[4]),
            (moved(v[7]), Shape::Bell, v[6], v[8], v[7]),
            (moved(v[10]), Shape::Bell, v[9], v[11], v[10]),
            (moved(v[13]), Shape::HighShelf, v[12], FLAT, v[13]),
            (v[14] < 21_900.0, Shape::Low, v[14], FLAT, 0.0),
        ];
        for ((on, band), (wants, shape, hz, q, db)) in self.bands.iter_mut().zip(wanted) {
            if wants && !*on {
                band.clear();
            }
            *on = wants;
            band.tune(shape, self.rate, hz, q, db);
        }
        self.out.set(gain(v[15]));
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (_, band) in self.bands.iter_mut().filter(|b| b.0) {
            l.iter_mut().for_each(|x| *x = band.run(0, *x));
            r.iter_mut().for_each(|x| *x = band.run(1, *x));
        }
        for (l, r) in l.iter_mut().zip(r) {
            let level = self.out.next();
            *l *= level;
            *r *= level;
        }
    }

    fn clear(&mut self) {
        self.bands.iter_mut().for_each(|b| b.1.clear());
    }
}

pub struct Filter {
    rate: f32,
    state: [[[f32; 2]; 2]; 2],
    cutoff: Glide,
    mix: Glide,
    k: f32,
    drive: f32,
    shape: u8,
    stages: usize,
}

impl Filter {
    pub fn new(rate: f32) -> Self {
        Self { rate, state: [[[0.0; 2]; 2]; 2], cutoff: Glide::new(rate, 30.0), mix: Glide::new(rate, 20.0), k: 1.4, drive: 1.0, shape: 0, stages: 1 }
    }
}

impl Plugin for Filter {
    fn update(&mut self, v: &[f32]) {
        self.shape = v[0] as u8;
        self.cutoff.set(v[1]);
        self.k = 2.0 - 1.95 * v[2] / 100.0;
        self.stages = if v[3] > 0.5 { 2 } else { 1 };
        self.drive = gain(v[4]);
        self.mix.set(v[5] / 100.0);
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        let top = self.rate * 0.45;
        for (l, r) in l.iter_mut().zip(r) {
            let g = (PI * self.cutoff.next().clamp(20.0, top) / self.rate).tan();
            let a = 1.0 / (1.0 + g * (g + self.k));
            let mix = self.mix.next();
            for (side, x) in [l, r].into_iter().enumerate() {
                let mut y = if self.drive > 1.001 { (*x * self.drive).tanh() / self.drive.tanh() } else { *x };
                for z in &mut self.state[side][..self.stages] {
                    let band = a * (z[0] + g * (y - z[1]));
                    let low = z[1] + g * band;
                    *z = [quiet(2.0 * band - z[0]), quiet(2.0 * low - z[1])];
                    let high = y - self.k * band - low;
                    y = match self.shape {
                        1 => high,
                        2 => band * self.k,
                        3 => low + high,
                        _ => low,
                    };
                }
                *x += (y - *x) * mix;
            }
        }
    }

    fn clear(&mut self) {
        self.state = [[[0.0; 2]; 2]; 2];
    }
}
