use super::dsp::{follow, gain, quiet, Glide, Line, Pole, Wave};
use super::kinds::Plugin;

pub const LONGEST_MS: f32 = 2000.0;
const TUBE: f32 = 0.3;

pub struct Saturation {
    drive: Glide,
    mix: Glide,
    out: Glide,
    tilt: [Pole; 2],
    before: [f32; 2],
    ends: [f32; 2],
    tilting: bool,
    curve: u8,
}

impl Saturation {
    pub fn new(rate: f32) -> Self {
        let glide = Glide::new(rate, 20.0);
        let mut tilt = [Pole::default(); 2];
        tilt.iter_mut().for_each(|p| p.tune(rate, 800.0));
        Self { drive: glide, mix: glide, out: glide, tilt, before: [0.0; 2], ends: [1.0; 2], tilting: false, curve: 0 }
    }

    fn bend(&self, x: f32) -> f32 {
        match self.curve {
            1 => (x + TUBE).tanh() - TUBE.tanh(),
            2 => x.clamp(-1.0, 1.0),
            _ => x.tanh(),
        }
    }

    fn area(&self, x: f32) -> f32 {
        let log_cosh = |x: f32| x.abs() + (-2.0 * x.abs()).exp().ln_1p() - std::f32::consts::LN_2;
        match self.curve {
            1 => log_cosh(x + TUBE) - x * TUBE.tanh(),
            2 if x.abs() <= 1.0 => x * x * 0.5,
            2 => x.abs() - 0.5,
            _ => log_cosh(x),
        }
    }
}

impl Plugin for Saturation {
    fn update(&mut self, v: &[f32]) {
        self.drive.set(gain(v[0]));
        self.curve = v[1] as u8;
        let tilt = v[2] / 100.0;
        self.ends = [gain(-6.0 * tilt), gain(6.0 * tilt)];
        self.tilting = tilt.abs() > 0.001;
        self.mix.set(v[3] / 100.0);
        self.out.set(gain(v[4]));
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (l, r) in l.iter_mut().zip(r) {
            let drive = self.drive.next();
            let (level, mix, out) = (drive.powf(-0.6), self.mix.next(), self.out.next());
            for (side, x) in [l, r].into_iter().enumerate() {
                let (now, was) = (*x * drive, self.before[side]);
                self.before[side] = now;
                let step = now - was;
                let mut y = if step.abs() > 1e-3 { (self.area(now) - self.area(was)) / step } else { self.bend((now + was) * 0.5) } * level;
                if self.tilting {
                    let low = self.tilt[side].low(y);
                    y = low * self.ends[0] + (y - low) * self.ends[1];
                }
                *x = (*x + (y - *x) * mix) * out;
            }
        }
    }

    fn clear(&mut self) {
        self.before = [0.0; 2];
        self.tilt.iter_mut().for_each(Pole::clear);
    }
}

pub struct Delay {
    rate: f32,
    lines: [Line; 2],
    lows: [Pole; 2],
    highs: [Pole; 2],
    time: Glide,
    mix: Glide,
    wow: Wave,
    feedback: f32,
    wobble: f32,
    duck: f32,
    heard: f32,
    ducking: [f32; 2],
    crossing: bool,
}

impl Delay {
    pub fn new(rate: f32) -> Self {
        let line = || Line::seconds(rate, (LONGEST_MS + 20.0) * 0.001);
        let mut wow = Wave::default();
        wow.tune(rate, 0.4);
        Self {
            rate,
            lines: [line(), line()],
            lows: Default::default(),
            highs: Default::default(),
            time: Glide::new(rate, 150.0),
            mix: Glide::new(rate, 20.0),
            wow,
            feedback: 0.35,
            wobble: 0.0,
            duck: 0.0,
            heard: 0.0,
            ducking: [follow(rate, 5.0), follow(rate, 250.0)],
            crossing: false,
        }
    }
}

impl Plugin for Delay {
    fn update(&mut self, v: &[f32]) {
        self.time.set(v[0] * 0.001 * self.rate);
        self.feedback = v[1] / 100.0;
        self.crossing = v[2] > 0.5;
        self.lows.iter_mut().for_each(|p| p.tune(self.rate, v[3]));
        self.highs.iter_mut().for_each(|p| p.tune(self.rate, v[4]));
        self.wobble = v[5] / 100.0 * 0.002 * self.rate;
        self.duck = v[6] / 100.0;
        self.mix.set(v[7] / 100.0);
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        let longest = self.lines[0].room();
        for (l, r) in l.iter_mut().zip(r) {
            let behind = (self.time.next() + self.wow.next() * self.wobble).clamp(1.0, longest);
            let echo = [self.lines[0].between(behind), self.lines[1].between(behind)];
            let back = [0, 1].map(|s| self.highs[s].low(self.lows[s].high(echo[s])) * self.feedback);
            if self.crossing {
                self.lines[0].write(quiet((*l + *r) * 0.5 + back[1]));
                self.lines[1].write(quiet(back[0]));
            } else {
                self.lines[0].write(quiet(*l + back[0]));
                self.lines[1].write(quiet(*r + back[1]));
            }
            let mut under = 1.0;
            if self.duck > 0.0 {
                let level = l.abs().max(r.abs());
                self.heard += (level - self.heard) * self.ducking[usize::from(level <= self.heard)];
                under = 1.0 / (1.0 + self.duck * 8.0 * self.heard);
            }
            let mix = self.mix.next();
            let (dry, wet) = ((2.0 * (1.0 - mix)).min(1.0), (2.0 * mix).min(1.0) * under);
            *l = *l * dry + echo[0] * wet;
            *r = *r * dry + echo[1] * wet;
        }
    }

    fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.lows.iter_mut().chain(&mut self.highs).for_each(Pole::clear);
        self.heard = 0.0;
        self.time.land();
    }
}

pub struct Chorus {
    rate: f32,
    lines: [Line; 2],
    waves: [Wave; 2],
    mix: Glide,
    base: Glide,
    depth: f32,
    feedback: f32,
    apart: f32,
}

impl Chorus {
    pub fn new(rate: f32) -> Self {
        let line = || Line::seconds(rate, 0.06);
        Self { rate, lines: [line(), line()], waves: Default::default(), mix: Glide::new(rate, 20.0), base: Glide::new(rate, 80.0), depth: 0.4, feedback: 0.0, apart: -1.0 }
    }
}

impl Plugin for Chorus {
    fn update(&mut self, v: &[f32]) {
        let mode = v[0] as u8;
        self.waves.iter_mut().for_each(|w| w.tune(self.rate, v[1]));
        self.depth = v[2] / 100.0;
        self.base.set(if mode == 1 { v[3].min(5.0) } else { v[3] } * 0.001 * self.rate);
        self.feedback = v[4] / if mode == 1 { 100.0 } else { 200.0 };
        let apart = v[5] / 360.0;
        if apart != self.apart {
            self.waves[1].phase = (self.waves[0].phase + apart).fract();
            self.apart = apart;
        }
        self.mix.set(if mode == 2 { 1.0 } else { v[6] / 100.0 });
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (l, r) in l.iter_mut().zip(r) {
            let (base, mix) = (self.base.next(), self.mix.next());
            for (side, x) in [l, r].into_iter().enumerate() {
                let behind = (base + self.waves[side].next() * base * 0.9 * self.depth).max(1.0);
                let wet = self.lines[side].between(behind);
                self.lines[side].write(quiet(*x + wet * self.feedback));
                *x += (wet - *x) * mix;
            }
        }
    }

    fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
    }
}
