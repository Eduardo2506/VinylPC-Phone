use super::fx::toward;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spatial {
    pub on: bool,
    pub speakers: bool,
    pub cutoff: f32,
    pub feed: f32,
    pub angle: f32,
    pub amount: f32,
    pub mono: bool,
}

impl Default for Spatial {
    fn default() -> Self {
        Self { on: false, speakers: false, cutoff: 700.0, feed: 4.5, angle: 30.0, amount: 1.0, mono: false }
    }
}

#[derive(Default)]
struct Cross {
    made: Option<(f32, f32)>,
    low: (f32, f32),
    high: (f32, f32, f32),
    gain: f32,
    lows: [f32; 2],
    highs: [f32; 2],
    before: [f32; 2],
}

impl Cross {
    fn shape(&mut self, rate: f32, cutoff: f32, feed: f32) {
        if self.made == Some((cutoff, feed)) {
            return;
        }
        self.made = Some((cutoff, feed));
        let low_db = feed * -5.0 / 6.0 - 3.0;
        let high_db = feed / 6.0 - 3.0;
        let low_gain = 10f32.powf(low_db / 20.0);
        let high_gain = 1.0 - 10f32.powf(high_db / 20.0);
        let high_cut = cutoff * 2f32.powf((low_db - 20.0 * high_gain.log10()) / 12.0);
        let x = (-TAU * cutoff / rate).exp();
        self.low = (low_gain * (1.0 - x), x);
        let x = (-TAU * high_cut / rate).exp();
        self.high = (1.0 - high_gain * (1.0 - x), -x, x);
        self.gain = 1.0 / (1.0 - high_gain + low_gain);
    }

    fn step(&mut self, now: [f32; 2]) -> [f32; 2] {
        for i in 0..2 {
            self.lows[i] = self.low.0 * now[i] + self.low.1 * self.lows[i];
            self.highs[i] = self.high.0 * now[i] + self.high.1 * self.before[i] + self.high.2 * self.highs[i];
        }
        self.before = now;
        [(self.highs[0] + self.lows[1]) * self.gain, (self.highs[1] + self.lows[0]) * self.gain]
    }
}

const TAIL: usize = 512;
const HEAD: f32 = 0.0875;
const SOUND: f32 = 343.0;

#[derive(Clone, Copy, Default)]
struct Path {
    late: f32,
    b0: f32,
    b1: f32,
    a1: f32,
    x: f32,
    y: f32,
}

struct Pair {
    made: f32,
    lines: [[f32; TAIL]; 2],
    at: usize,
    paths: [[Path; 2]; 2],
}

impl Pair {
    fn new() -> Self {
        Self { made: f32::NAN, lines: [[0.0; TAIL]; 2], at: 0, paths: [[Path::default(); 2]; 2] }
    }

    fn shape(&mut self, rate: f32, angle: f32) {
        if self.made == angle {
            return;
        }
        self.made = angle;
        let turn = SOUND / HEAD;
        let k = 2.0 * rate;
        let arrival = |theta: f32| if theta < FRAC_PI_2 { -HEAD / SOUND * theta.cos() } else { HEAD / SOUND * (theta - FRAC_PI_2) };
        let apart = |source: usize, ear: usize| {
            let from = if source == 0 { -angle } else { angle };
            let to = if ear == 0 { -90.0 } else { 90.0 };
            (from - to).abs().to_radians()
        };
        let first = arrival(apart(0, 0));
        for source in 0..2 {
            for ear in 0..2 {
                let theta = apart(source, ear);
                let bright = 1.05 + 0.95 * (theta / 150f32.to_radians() * PI).cos();
                let norm = 2.0 * turn + k;
                let path = &mut self.paths[source][ear];
                path.b0 = (2.0 * turn + bright * k) / norm;
                path.b1 = (2.0 * turn - bright * k) / norm;
                path.a1 = (2.0 * turn - k) / norm;
                path.late = ((arrival(theta) - first) * rate).clamp(0.0, (TAIL - 2) as f32);
            }
        }
    }

    fn step(&mut self, now: [f32; 2]) -> [f32; 2] {
        let mut ears = [0.0f32; 2];
        for source in 0..2 {
            self.lines[source][self.at] = now[source];
            for (ear, heard) in ears.iter_mut().enumerate() {
                let path = &mut self.paths[source][ear];
                let whole = path.late as usize;
                let near = (self.at + TAIL - whole) % TAIL;
                let far = (near + TAIL - 1) % TAIL;
                let line = &self.lines[source];
                let x = line[near] + (line[far] - line[near]) * path.late.fract();
                let y = path.b0 * x + path.b1 * path.x - path.a1 * path.y;
                (path.x, path.y) = (x, y);
                *heard += y;
            }
        }
        self.at = (self.at + 1) % TAIL;
        ears.map(|x| x * 0.6)
    }

    fn clear(&mut self) {
        self.lines = [[0.0; TAIL]; 2];
        for path in self.paths.iter_mut().flatten() {
            (path.x, path.y) = (0.0, 0.0);
        }
    }
}

pub struct Ears {
    rate: f32,
    cross: Cross,
    pair: Pair,
    amount: f32,
    mono: f32,
    speakers: f32,
}

impl Ears {
    pub fn new(rate: f32) -> Self {
        Self { rate, cross: Cross::default(), pair: Pair::new(), amount: 0.0, mono: 0.0, speakers: 0.0 }
    }

    pub fn clear(&mut self) {
        self.cross = Cross::default();
        self.pair.clear();
    }

    pub fn active(&self) -> bool {
        self.amount > 0.0 || self.mono > 0.0
    }

    pub fn run(&mut self, set: &Spatial, sound: &mut [f32], channels: usize) {
        let target = if set.on { set.amount.clamp(0.0, 1.0) } else { 0.0 };
        let together = if set.mono { 1.0 } else { 0.0 };
        if channels < 2 || (target == 0.0 && together == 0.0 && !self.active()) {
            return;
        }
        if self.amount == 0.0 {
            self.speakers = if set.speakers { 1.0 } else { 0.0 };
        }
        self.cross.shape(self.rate, set.cutoff.clamp(300.0, 1500.0), set.feed.clamp(1.0, 15.0));
        self.pair.shape(self.rate, set.angle.clamp(10.0, 90.0));
        let step = 1.0 / (self.rate * 0.15);
        for frame in sound.chunks_exact_mut(channels) {
            self.mono = toward(self.mono, together, step);
            self.amount = toward(self.amount, target, step);
            self.speakers = toward(self.speakers, if set.speakers { 1.0 } else { 0.0 }, step);
            let middle = (frame[0] + frame[1]) * 0.5;
            let now = [0, 1].map(|i| frame[i] + (middle - frame[i]) * self.mono);
            if self.amount == 0.0 {
                frame[..2].copy_from_slice(&now);
                continue;
            }
            let (a, b) = (self.cross.step(now), self.pair.step(now));
            for i in 0..2 {
                let there = a[i] + (b[i] - a[i]) * self.speakers;
                frame[i] = now[i] + (there - now[i]) * self.amount;
            }
        }
    }
}
