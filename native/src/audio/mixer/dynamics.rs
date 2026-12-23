use super::dsp::{follow, gain, level_db, Glide, Line, Pole};
use super::kinds::Plugin;

pub struct Compressor {
    rate: f32,
    threshold: f32,
    slope: f32,
    knee: f32,
    speeds: [f32; 2],
    rms: f32,
    link: f32,
    by_rms: bool,
    sidechain: bool,
    cuts: [Pole; 2],
    squares: [f32; 2],
    down: [f32; 2],
    makeup: Glide,
    mix: Glide,
    reading: f32,
}

impl Compressor {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            threshold: -18.0,
            slope: 0.66,
            knee: 6.0,
            speeds: [0.0; 2],
            rms: follow(rate, 10.0),
            link: 1.0,
            by_rms: true,
            sidechain: false,
            cuts: Default::default(),
            squares: [0.0; 2],
            down: [0.0; 2],
            makeup: Glide::new(rate, 20.0),
            mix: Glide::new(rate, 20.0),
            reading: 0.0,
        }
    }

    fn reduction(&self, db: f32) -> f32 {
        let over = db - self.threshold;
        if self.knee > 0.0 && 2.0 * over.abs() <= self.knee {
            let k = over + self.knee * 0.5;
            return self.slope * k * k / (2.0 * self.knee);
        }
        over.max(0.0) * self.slope
    }
}

impl Plugin for Compressor {
    fn update(&mut self, v: &[f32]) {
        self.threshold = v[0];
        self.slope = 1.0 - 1.0 / v[1].max(1.0);
        self.knee = v[2];
        self.speeds = [follow(self.rate, v[3]), follow(self.rate, v[4])];
        let own = if v[6] > 0.5 { -self.threshold * self.slope * 0.5 } else { 0.0 };
        self.makeup.set(gain(v[5] + own));
        self.by_rms = v[7] > 0.5;
        self.link = v[8] / 100.0;
        self.sidechain = v[9] > 21.0;
        self.cuts.iter_mut().for_each(|p| p.tune(self.rate, v[9]));
        self.mix.set(v[10] / 100.0);
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        let mut deepest = 0.0f32;
        for (l, r) in l.iter_mut().zip(r) {
            let mut level = [*l, *r];
            for (side, x) in level.iter_mut().enumerate() {
                if self.sidechain {
                    *x = self.cuts[side].high(*x);
                }
                if self.by_rms {
                    self.squares[side] += (*x * *x - self.squares[side]) * self.rms;
                    *x = self.squares[side].sqrt();
                } else {
                    *x = x.abs();
                }
            }
            let both = level[0].max(level[1]);
            let (makeup, mix) = (self.makeup.next(), self.mix.next());
            for (side, x) in [l, r].into_iter().enumerate() {
                let target = self.reduction(level_db(both * self.link + level[side] * (1.0 - self.link)));
                let now = self.down[side];
                self.down[side] = now + (target - now) * self.speeds[usize::from(target <= now)];
                *x *= 1.0 - mix + gain(-self.down[side]) * makeup * mix;
                deepest = deepest.max(self.down[side]);
            }
        }
        self.reading = -deepest;
    }

    fn clear(&mut self) {
        (self.squares, self.down) = ([0.0; 2], [0.0; 2]);
        self.cuts.iter_mut().for_each(Pole::clear);
    }

    fn reading(&self) -> f32 {
        self.reading
    }
}

pub struct Limiter {
    rate: f32,
    ahead: usize,
    gains: Vec<f32>,
    lowest: Vec<f32>,
    at: [usize; 2],
    sum: f64,
    out: f32,
    ceiling: f32,
    release: f32,
    held: [Line; 2],
    input: Glide,
    reading: f32,
}

impl Limiter {
    pub fn new(rate: f32) -> Self {
        let ahead = ((0.0015 * rate) as usize).max(1);
        Self {
            rate,
            ahead,
            gains: vec![1.0; ahead + 1],
            lowest: vec![1.0; ahead],
            at: [0; 2],
            sum: ahead as f64,
            out: 1.0,
            ceiling: 0.89,
            release: 0.0,
            held: [Line::new(ahead + 2), Line::new(ahead + 2)],
            input: Glide::new(rate, 20.0),
            reading: 0.0,
        }
    }
}

impl Plugin for Limiter {
    fn update(&mut self, v: &[f32]) {
        self.input.set(gain(v[0]));
        self.ceiling = gain(v[1]);
        self.release = follow(self.rate, v[2]);
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        let mut deepest = 1.0f32;
        for (l, r) in l.iter_mut().zip(r) {
            let input = self.input.next();
            let (a, b) = (*l * input, *r * input);
            let peak = a.abs().max(b.abs());
            self.gains[self.at[0]] = if peak > self.ceiling { self.ceiling / peak } else { 1.0 };
            self.at[0] = (self.at[0] + 1) % self.gains.len();
            let least = self.gains.iter().copied().fold(1.0, f32::min);
            self.sum += f64::from(least) - f64::from(std::mem::replace(&mut self.lowest[self.at[1]], least));
            self.at[1] = (self.at[1] + 1) % self.ahead;
            let ramp = (self.sum / self.ahead as f64) as f32;
            self.out = if ramp < self.out { ramp } else { self.out + (ramp - self.out) * self.release };
            let level = self.out.min(ramp);
            let late = [self.held[0].read(self.ahead), self.held[1].read(self.ahead)];
            self.held[0].write(a);
            self.held[1].write(b);
            (*l, *r) = (late[0] * level, late[1] * level);
            deepest = deepest.min(level);
        }
        self.reading = level_db(deepest);
    }

    fn clear(&mut self) {
        self.gains.fill(1.0);
        self.lowest.fill(1.0);
        (self.sum, self.out, self.at) = (self.ahead as f64, 1.0, [0; 2]);
        self.held.iter_mut().for_each(Line::clear);
    }

    fn latency(&self) -> usize {
        self.ahead
    }

    fn reading(&self) -> f32 {
        self.reading
    }
}

pub struct Gate {
    rate: f32,
    heard: f32,
    level: f32,
    opens: f32,
    closes: f32,
    floor: f32,
    speeds: [f32; 2],
    hears: [f32; 2],
    hold: usize,
    left: usize,
    open: bool,
    reading: f32,
}

impl Gate {
    pub fn new(rate: f32) -> Self {
        let hears = [follow(rate, 0.5), follow(rate, 30.0)];
        Self { rate, heard: 0.0, level: 1.0, opens: 0.003, closes: 0.002, floor: 0.01, speeds: [0.0; 2], hears, hold: 0, left: 0, open: false, reading: 0.0 }
    }
}

impl Plugin for Gate {
    fn update(&mut self, v: &[f32]) {
        (self.opens, self.closes, self.floor) = (gain(v[0]), gain(v[0] - 3.0), gain(v[1]));
        self.speeds = [follow(self.rate, v[2]), follow(self.rate, v[4])];
        self.hold = (v[3] * 0.001 * self.rate) as usize;
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        let mut lowest = 1.0f32;
        for (l, r) in l.iter_mut().zip(r) {
            let now = l.abs().max(r.abs());
            self.heard += (now - self.heard) * self.hears[usize::from(now <= self.heard)];
            if self.heard >= self.opens {
                (self.open, self.left) = (true, self.hold);
            } else if self.heard < self.closes {
                if self.left > 0 {
                    self.left -= 1;
                } else {
                    self.open = false;
                }
            }
            let target = if self.open { 1.0 } else { self.floor };
            self.level += (target - self.level) * self.speeds[usize::from(target <= self.level)];
            *l *= self.level;
            *r *= self.level;
            lowest = lowest.min(self.level);
        }
        self.reading = level_db(lowest);
    }

    fn clear(&mut self) {
        (self.heard, self.level, self.left, self.open) = (0.0, 1.0, 0, false);
    }

    fn reading(&self) -> f32 {
        self.reading
    }
}

pub struct Transient {
    fast: f32,
    slow: f32,
    db: f32,
    attack: f32,
    sustain: f32,
    speeds: [[f32; 2]; 2],
    smooth: f32,
    out: Glide,
}

impl Transient {
    pub fn new(rate: f32) -> Self {
        let speeds = [[follow(rate, 0.5), follow(rate, 30.0)], [follow(rate, 25.0), follow(rate, 250.0)]];
        Self { fast: 0.0, slow: 0.0, db: 0.0, attack: 0.0, sustain: 0.0, speeds, smooth: follow(rate, 2.0), out: Glide::new(rate, 20.0) }
    }
}

impl Plugin for Transient {
    fn update(&mut self, v: &[f32]) {
        (self.attack, self.sustain) = (v[0] / 100.0, v[1] / 100.0);
        self.out.set(gain(v[2]));
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (l, r) in l.iter_mut().zip(r) {
            let now = l.abs().max(r.abs());
            self.fast += (now - self.fast) * self.speeds[0][usize::from(now <= self.fast)];
            self.slow += (now - self.slow) * self.speeds[1][usize::from(now <= self.slow)];
            let lead = level_db(self.fast + 1e-9) - level_db(self.slow + 1e-9);
            let target = if lead > 0.0 { self.attack * lead.min(12.0) } else { self.sustain * (-lead).min(12.0) } * 1.5;
            self.db += (target - self.db) * self.smooth;
            let level = gain(self.db) * self.out.next();
            *l *= level;
            *r *= level;
        }
    }

    fn clear(&mut self) {
        (self.fast, self.slow, self.db) = (0.0, 0.0, 0.0);
    }
}
