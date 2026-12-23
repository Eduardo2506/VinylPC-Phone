use super::dsp::{follow, quiet, Biquad, Line, Pole, Shape, Wave};
use super::kinds::{Plugin, Preset};
use std::array::from_fn;

const LINES: usize = 16;
const TAPS: usize = 12;
const SHORTEST: f32 = 9.0;
const LONGEST: f32 = 63.0;
const SMALL: f32 = 0.35;
const BIG: f32 = 1.6;
const FROZEN: f32 = 0.99995;
const MID_FIX: f32 = 1.05;
const TREBLE_FIX: f32 = 1.25;
const LATE: f32 = 0.35;
const EARLY_MS: [[f32; TAPS]; 2] = [
    [3.1, 7.9, 11.3, 15.7, 19.1, 23.9, 29.3, 33.1, 41.3, 47.9, 55.3, 63.7],
    [4.3, 6.7, 12.9, 14.1, 21.7, 25.3, 27.1, 36.7, 39.9, 51.1, 53.9, 67.3],
];
const EARLY_GAIN: [f32; TAPS] = [0.84, -0.63, 0.55, -0.47, 0.41, -0.36, 0.31, -0.27, 0.23, -0.2, 0.17, -0.14];
const INTO: [f32; LINES] = [1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0, 1.0, 1.0];
const OUT: [f32; LINES] = [1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0];

pub const PRESETS: &[Preset] = &[
    ("Room", &[8.0, 0.7, 1.1, 0.6, 250.0, 5000.0, 30.0, 70.0, 45.0, 0.5, 20.0, 100.0, 12000.0, 100.0, 0.0, 0.0, 25.0]),
    ("Studio booth", &[2.0, 0.35, 1.0, 0.5, 300.0, 6000.0, 15.0, 60.0, 60.0, 0.4, 10.0, 150.0, 14000.0, 80.0, 0.0, 0.0, 20.0]),
    ("Chamber", &[12.0, 1.4, 1.2, 0.55, 300.0, 4500.0, 45.0, 80.0, 40.0, 0.6, 25.0, 120.0, 11000.0, 100.0, 0.0, 0.0, 28.0]),
    ("Concert hall", &[25.0, 2.4, 1.3, 0.5, 300.0, 4000.0, 70.0, 80.0, 30.0, 0.5, 30.0, 100.0, 10000.0, 110.0, 0.0, 0.0, 30.0]),
    ("Cathedral", &[40.0, 6.0, 1.4, 0.45, 250.0, 3500.0, 100.0, 90.0, 20.0, 0.3, 35.0, 80.0, 9000.0, 120.0, 0.0, 0.0, 32.0]),
    ("Plate", &[0.0, 1.8, 0.8, 0.9, 400.0, 7000.0, 40.0, 95.0, 0.0, 0.9, 25.0, 200.0, 16000.0, 120.0, 0.0, 0.0, 25.0]),
    ("Vocal plate", &[15.0, 1.6, 0.7, 0.8, 500.0, 6500.0, 35.0, 90.0, 5.0, 0.8, 30.0, 250.0, 14000.0, 110.0, 40.0, 0.0, 22.0]),
    ("Ambience", &[5.0, 0.9, 1.0, 0.7, 300.0, 6000.0, 50.0, 60.0, 70.0, 0.4, 15.0, 120.0, 12000.0, 140.0, 0.0, 0.0, 18.0]),
    ("Dreamy", &[35.0, 8.0, 1.2, 0.6, 250.0, 4000.0, 90.0, 95.0, 10.0, 0.25, 70.0, 150.0, 8000.0, 150.0, 50.0, 0.0, 40.0]),
    ("Infinite", &[0.0, 20.0, 1.0, 1.0, 300.0, 5000.0, 80.0, 90.0, 0.0, 0.3, 40.0, 100.0, 10000.0, 130.0, 0.0, 1.0, 35.0]),
];

fn prime(mut v: usize) -> usize {
    v = v.max(3);
    while (2..).take_while(|d| d * d <= v).any(|d| v.is_multiple_of(d)) {
        v += 1;
    }
    v
}

fn smear(line: &mut Line, x: f32, behind: usize, g: f32) -> f32 {
    let late = line.read(behind);
    let v = x + g * late;
    line.write(quiet(v));
    late - g * v
}

fn blend(x: &mut [f32; LINES]) {
    let mut span = 1;
    while span < LINES {
        for i in (0..LINES).step_by(span * 2) {
            for j in i..i + span {
                (x[j], x[j + span]) = (x[j] + x[j + span], x[j] - x[j + span]);
            }
        }
        span *= 2;
    }
    x.iter_mut().for_each(|v| *v *= 0.25);
}

pub struct Space {
    rate: f32,
    lines: [Line; LINES],
    waves: [Wave; LINES],
    lows: [Pole; LINES],
    mids: [Pole; LINES],
    now: [f32; LINES],
    goal: [f32; LINES],
    gains: [[f32; 3]; LINES],
    waits: [Line; 2],
    walls: Line,
    clouds: [[Line; 4]; 2],
    edges: [[Line; 2]; 2],
    cloud_at: [usize; 4],
    cloud_gain: [f32; 4],
    edge_at: [usize; 2],
    taps: [[usize; TAPS]; 2],
    cuts: [Biquad; 2],
    glide: f32,
    wait: usize,
    drift: f32,
    early: f32,
    width: f32,
    duck: f32,
    frozen: bool,
    norm: f32,
    levels: [f32; 2],
    heard: f32,
    ducking: [f32; 2],
    begun: bool,
}

impl Space {
    pub fn new(rate: f32) -> Self {
        let line = |seconds: f32| Line::seconds(rate, seconds);
        Self {
            rate,
            lines: from_fn(|_| line((LONGEST * BIG + 4.0) * 0.001)),
            waves: from_fn(|i| Wave { phase: i as f32 / LINES as f32, ..Wave::default() }),
            lows: Default::default(),
            mids: Default::default(),
            now: [0.0; LINES],
            goal: [0.0; LINES],
            gains: [[0.0; 3]; LINES],
            waits: [line(0.26), line(0.26)],
            walls: line(0.12),
            clouds: from_fn(|_| from_fn(|_| line(0.03))),
            edges: from_fn(|_| from_fn(|_| line(0.01))),
            cloud_at: [1; 4],
            cloud_gain: [0.0; 4],
            edge_at: [1; 2],
            taps: [[1; TAPS]; 2],
            cuts: Default::default(),
            glide: follow(rate, 120.0),
            wait: 0,
            drift: 0.0,
            early: 0.0,
            width: 1.0,
            duck: 0.0,
            frozen: false,
            norm: 1.0,
            levels: [1.0, 0.6],
            heard: 0.0,
            ducking: [follow(rate, 5.0), follow(rate, 300.0)],
            begun: false,
        }
    }
}

impl Plugin for Space {
    fn update(&mut self, v: &[f32]) {
        let rate = self.rate;
        let samples = |ms: f32| ((ms * 0.001 * rate) as usize).max(1);
        let size = v[6] / 100.0;
        let scale = SMALL + (BIG - SMALL) * size;
        let (decay, moving) = (v[1].max(0.05), v[10] > 0.0);
        self.frozen = v[15] > 0.5;
        let fix = |by: f32| if moving { by } else { 1.0 };
        let fades = [decay * v[2], decay * fix(MID_FIX), decay * v[3] * fix(TREBLE_FIX)];
        for i in 0..LINES {
            let share = i as f32 / (LINES - 1) as f32;
            self.goal[i] = prime(samples(SHORTEST * (LONGEST / SHORTEST).powf(share) * scale)) as f32;
            if !self.begun {
                self.now[i] = self.goal[i];
            }
            self.waves[i].tune(rate, v[9] * (0.75 + 0.5 * share));
            self.lows[i].tune(rate, v[4]);
            self.mids[i].tune(rate, v[5]);
            let seconds = self.goal[i] / rate;
            self.gains[i] = fades.map(|fade| if self.frozen { FROZEN } else { 10.0f32.powf(-3.0 * seconds / fade) });
        }
        self.begun = true;
        self.cloud_at = [4.7, 3.6, 12.7, 9.3].map(|ms: f32| samples(ms * (0.5 + 0.5 * size)));
        self.cloud_gain = [0.75, 0.75, 0.625, 0.625].map(|g| g * v[7] / 100.0);
        self.edge_at = [1.3, 2.9].map(samples);
        self.taps = EARLY_MS.map(|side| side.map(|ms| samples(ms * (0.35 + 0.9 * size))));
        self.wait = (v[0] * 0.001 * rate) as usize;
        self.drift = v[10] / 100.0 * 0.0015 * rate;
        self.early = v[8] / 100.0;
        const FLAT: f32 = std::f32::consts::FRAC_1_SQRT_2;
        self.cuts[0].tune(Shape::High, rate, v[11], FLAT, 0.0);
        self.cuts[1].tune(Shape::Low, rate, v[12], FLAT, 0.0);
        self.width = v[13] / 100.0;
        self.duck = v[14] / 100.0;
        self.norm = (1.5 / decay).sqrt().clamp(0.3, 1.4);
        let mix = v[16] / 100.0;
        self.levels = [(2.0 * (1.0 - mix)).min(1.0), (2.0 * mix).min(1.0)];
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        let feed = if self.frozen { 0.0 } else { 0.5 };
        for (l, r) in l.iter_mut().zip(r) {
            let dry = [*l, *r];
            let mut into = dry;
            for side in 0..2 {
                self.waits[side].write(dry[side]);
                if self.wait > 0 {
                    into[side] = self.waits[side].read(self.wait + 1);
                }
            }
            self.walls.write(into[0] + into[1]);
            let mut early = [0.0f32; 2];
            let mut cloud = [0.0f32; 2];
            for side in 0..2 {
                let mut x: f32 = self.taps[side].iter().zip(EARLY_GAIN).map(|(at, g)| g * self.walls.read(*at)).sum();
                for (line, at) in self.edges[side].iter_mut().zip(self.edge_at) {
                    x = smear(line, x, at, 0.6);
                }
                early[side] = x * 0.35;
                let mut x = into[side] + early[side] * 0.5;
                for (k, line) in self.clouds[side].iter_mut().enumerate() {
                    x = smear(line, x, self.cloud_at[k] + side * 7, self.cloud_gain[k]);
                }
                cloud[side] = x;
            }
            let mut heard = [0.0f32; LINES];
            let mut late = [0.0f32; 2];
            for i in 0..LINES {
                self.now[i] += (self.goal[i] - self.now[i]) * self.glide;
                let wobble = if self.drift > 0.05 { self.waves[i].next() * self.drift } else { 0.0 };
                let x = self.lines[i].between((self.now[i] + wobble).max(2.0));
                late[i & 1] += OUT[i] * x;
                heard[i] = if self.frozen {
                    x * FROZEN
                } else {
                    let low = self.lows[i].low(x);
                    let mid = self.mids[i].low(x - low);
                    low * self.gains[i][0] + mid * self.gains[i][1] + (x - low - mid) * self.gains[i][2]
                };
            }
            blend(&mut heard);
            for i in 0..LINES {
                self.lines[i].write(quiet(heard[i] + cloud[i & 1] * INTO[i] * feed));
            }
            let mut wet = [0.0f32; 2];
            for side in 0..2 {
                let x = (late[side] * LATE + early[side] * self.early * 2.0) * self.norm;
                let x = self.cuts[0].run(side, x);
                wet[side] = self.cuts[1].run(side, x);
            }
            let (mid, side) = ((wet[0] + wet[1]) * 0.5, (wet[0] - wet[1]) * 0.5 * self.width);
            let mut under = self.levels[1];
            if self.duck > 0.0 {
                let level = dry[0].abs().max(dry[1].abs());
                self.heard += (level - self.heard) * self.ducking[usize::from(level <= self.heard)];
                under /= 1.0 + self.duck * 6.0 * self.heard;
            }
            *l = dry[0] * self.levels[0] + (mid + side) * under;
            *r = dry[1] * self.levels[0] + (mid - side) * under;
        }
    }

    fn clear(&mut self) {
        self.lines.iter_mut().chain(&mut self.waits).for_each(Line::clear);
        self.walls.clear();
        self.clouds.iter_mut().flatten().chain(self.edges.iter_mut().flatten()).for_each(Line::clear);
        self.lows.iter_mut().chain(&mut self.mids).for_each(Pole::clear);
        self.cuts.iter_mut().for_each(Biquad::clear);
        self.now = self.goal;
        self.heard = 0.0;
    }
}
