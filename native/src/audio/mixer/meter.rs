use std::f64::consts::PI;

pub const NONE: f32 = -200.0;
const LOW: f32 = -70.0;
const STEP: f32 = 0.1;
const BINS: usize = 800;
const SHORT: usize = 30;
const TAPS: usize = 12;

pub struct LoudnessMeter {
    part: usize,
    shelf: [f64; 5],
    high: [f64; 2],
    z: [[f64; 4]; 2],
    parts: [f64; SHORT],
    head: usize,
    filled: usize,
    sum: f64,
    frames: usize,
    gates: Vec<(u32, f64)>,
    ranges: Vec<u32>,
    sinc: [[f32; TAPS]; 4],
    past: [[f32; TAPS]; 2],
    at: usize,
    peak: f32,
    pub reading: [f32; 5],
}

fn lufs(square: f64) -> f32 {
    if square > 1e-20 { (-0.691 + 10.0 * square.log10()) as f32 } else { NONE }
}

fn bin(lufs: f32) -> Option<usize> {
    let at = (lufs - LOW) / STEP;
    (at >= 0.0).then(|| (at as usize).min(BINS - 1))
}

impl LoudnessMeter {
    pub fn new(rate: f32) -> Self {
        let fs = f64::from(rate);
        let k = (PI * 1681.974450955533 / fs).tan();
        let (q, vh) = (0.7071752369554196, 10.0f64.powf(3.999843853973347 / 20.0));
        let vb = vh.powf(0.4996667741545416);
        let a0 = 1.0 + k / q + k * k;
        let shelf = [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0];
        let (k, q) = ((PI * 38.13547087602444 / fs).tan(), 0.5003270373238773);
        let a0 = 1.0 + k / q + k * k;
        let mut sinc = [[0.0f32; TAPS]; 4];
        for i in 0..TAPS * 4 {
            let x = (i as f64 - (TAPS * 4 - 1) as f64 / 2.0) / 4.0;
            let window = 0.5 - 0.5 * (2.0 * PI * (i as f64 + 0.5) / (TAPS * 4) as f64).cos();
            sinc[i % 4][i / 4] = ((PI * x).sin() / (PI * x) * window) as f32;
        }
        Self {
            part: (rate / 10.0) as usize,
            shelf,
            high: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            z: [[0.0; 4]; 2],
            parts: [0.0; SHORT],
            head: 0,
            filled: 0,
            sum: 0.0,
            frames: 0,
            gates: vec![(0, 0.0); BINS],
            ranges: vec![0; BINS],
            sinc,
            past: [[0.0; TAPS]; 2],
            at: 0,
            peak: 0.0,
            reading: [NONE; 5],
        }
    }

    pub fn clear(&mut self) {
        self.z = [[0.0; 4]; 2];
        self.past = [[0.0; TAPS]; 2];
        (self.head, self.filled, self.sum, self.frames, self.peak) = (0, 0, 0.0, 0, 0.0);
        self.gates.fill((0, 0.0));
        self.ranges.fill(0);
        self.reading = [NONE; 5];
    }

    pub fn hear(&mut self, l: &[f32], r: &[f32]) {
        for (l, r) in l.iter().zip(r) {
            for (side, x) in [*l, *r].into_iter().enumerate() {
                self.past[side][self.at] = x;
                for phase in &self.sinc {
                    let between: f32 = phase.iter().enumerate().map(|(t, c)| c * self.past[side][(self.at + TAPS - t) % TAPS]).sum();
                    self.peak = self.peak.max(between.abs());
                }
                let (z, s, x) = (&mut self.z[side], &self.shelf, f64::from(x));
                let y = s[0] * x + z[0];
                z[0] = s[1] * x - s[3] * y + z[1];
                z[1] = s[2] * x - s[4] * y;
                let w = y + z[2];
                z[2] = -2.0 * y - self.high[0] * w + z[3];
                z[3] = y - self.high[1] * w;
                self.sum += w * w;
            }
            self.at = (self.at + 1) % TAPS;
            self.frames += 1;
            if self.frames >= self.part {
                self.close();
            }
        }
        self.reading[4] = if self.peak > 1e-9 { 20.0 * self.peak.log10() } else { NONE };
    }

    fn recent(&self, count: usize) -> f64 {
        (1..=count).map(|i| self.parts[(self.head + SHORT - i) % SHORT]).sum::<f64>() / count as f64
    }

    fn close(&mut self) {
        if !self.sum.is_finite() {
            self.sum = 0.0;
        }
        self.z.iter_mut().flatten().filter(|v| !v.is_finite() || v.abs() < 1e-30).for_each(|v| *v = 0.0);
        self.parts[self.head] = self.sum / self.frames as f64;
        self.head = (self.head + 1) % SHORT;
        self.filled = (self.filled + 1).min(SHORT);
        (self.sum, self.frames) = (0.0, 0);
        if self.filled >= 4 {
            let square = self.recent(4);
            self.reading[0] = lufs(square);
            if let Some(b) = bin(self.reading[0]) {
                self.gates[b].0 += 1;
                self.gates[b].1 += square;
            }
            self.reading[2] = self.whole();
        }
        if self.filled >= SHORT {
            self.reading[1] = lufs(self.recent(SHORT));
            if let Some(b) = bin(self.reading[1]) {
                self.ranges[b] += 1;
            }
            self.reading[3] = self.range();
        }
    }

    fn whole(&self) -> f32 {
        let mean = |from: usize| {
            let (count, energy) = self.gates[from..].iter().fold((0u32, 0.0), |a, g| (a.0 + g.0, a.1 + g.1));
            if count == 0 { NONE } else { lufs(energy / f64::from(count)) }
        };
        let first = mean(0);
        if first == NONE { NONE } else { mean(bin(first - 10.0).unwrap_or(0)) }
    }

    fn range(&self) -> f32 {
        let at = |b: usize| LOW + b as f32 * STEP;
        let (count, energy) = self.ranges.iter().enumerate().fold((0u32, 0.0f64), |a, (b, n)| {
            (a.0 + n, a.1 + f64::from(*n) * 10.0f64.powf((f64::from(at(b)) + 0.05 + 0.691) / 10.0))
        });
        if count == 0 {
            return NONE;
        }
        let from = bin(lufs(energy / f64::from(count)) - 20.0).unwrap_or(0);
        let total: u32 = self.ranges[from..].iter().sum();
        let rank = |share: f64| {
            let wanted = (f64::from(total) * share) as u32;
            let mut seen = 0;
            (from..BINS).find(|b| {
                seen += self.ranges[*b];
                seen > wanted
            })
        };
        match (rank(0.1), rank(0.95)) {
            (Some(low), Some(high)) => at(high) - at(low),
            _ => NONE,
        }
    }
}
