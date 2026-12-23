use std::f32::consts::PI;

static MEASURED: &[u8] = include_bytes!("../../../assets/stage_hrtf.bin");
const REACH: i32 = 16;
const LONGEST: usize = 1024;

pub struct Hearing {
    pub taps: usize,
    dirs: Vec<[f32; 3]>,
    left: Vec<f32>,
    right: Vec<f32>,
}

fn word(at: usize) -> i32 {
    i32::from_le_bytes([MEASURED[at], MEASURED[at + 1], MEASURED[at + 2], MEASURED[at + 3]])
}

fn short(at: usize) -> f32 {
    i16::from_le_bytes([MEASURED[at], MEASURED[at + 1]]) as f32
}

fn sinc(x: f32) -> f32 {
    if x.abs() < 1e-6 { 1.0 } else { (PI * x).sin() / (PI * x) }
}

impl Hearing {
    pub fn new(rate: u32) -> Self {
        let (from, many, count) = (word(8) as f32, word(12) as usize, word(16) as usize);
        let scale = f32::from_bits(word(20) as u32);
        let ratio = rate as f32 / from;
        let taps = ((many as f32 * ratio).ceil() as usize).min(LONGEST);
        let cut = (1.0 / ratio).min(1.0);
        let weights: Vec<(usize, Vec<f32>)> = (0..taps)
            .map(|t| {
                let at = t as f32 / ratio;
                let first = (at as i32 - REACH).max(0);
                let last = (at as i32 + REACH).min(many as i32 - 1);
                let weigh = |k: i32| {
                    let d = at - k as f32;
                    cut * sinc(cut * d) * (0.5 + 0.5 * (PI * d / (REACH + 1) as f32).cos()) / ratio
                };
                (first as usize, (first..=last).map(weigh).collect())
            })
            .collect();
        let mut all = Self { taps, dirs: Vec::new(), left: Vec::new(), right: Vec::new() };
        let entry = 4 + many * 4;
        for i in 0..count {
            let at = 24 + i * entry;
            let (up, around) = (short(at).to_radians(), short(at + 2));
            let ear = |from: usize| -> Vec<f32> {
                let raw: Vec<f32> = (0..many).map(|t| short(from + t * 2) * scale).collect();
                let one = |(first, weights): &(usize, Vec<f32>)| weights.iter().zip(&raw[*first..]).map(|(w, x)| w * x).sum();
                if rate as f32 == from_rate() { raw.iter().rev().copied().collect() } else { weights.iter().rev().map(one).collect() }
            };
            let (l, r) = (ear(at + 4), ear(at + 4 + many * 2));
            all.add(up, around.to_radians(), &l, &r);
            if around > 0.0 && around < 180.0 {
                all.add(up, -around.to_radians(), &r, &l);
            }
        }
        all
    }

    fn add(&mut self, up: f32, around: f32, left: &[f32], right: &[f32]) {
        self.dirs.push([up.cos() * around.sin(), up.sin(), up.cos() * around.cos()]);
        self.left.extend_from_slice(left);
        self.right.extend_from_slice(right);
    }

    pub fn nearest(&self, to: [f32; 3]) -> usize {
        let (mut best, mut chosen) = (-2.0f32, 0);
        for (i, d) in self.dirs.iter().enumerate() {
            let near = d[0] * to[0] + d[1] * to[1] + d[2] * to[2];
            if near > best {
                (best, chosen) = (near, i);
            }
        }
        chosen
    }

    pub fn hear(&self, dir: usize, past: &[f32]) -> [f32; 2] {
        let range = dir * self.taps..(dir + 1) * self.taps;
        let (a, b) = (&self.left[range.clone()], &self.right[range]);
        let (mut left, mut right) = ([0.0f32; 8], [0.0f32; 8]);
        let (a8, b8, x8) = (a.chunks_exact(8), b.chunks_exact(8), past.chunks_exact(8));
        let rest = a8.remainder().iter().zip(b8.remainder()).zip(x8.remainder()).fold([0.0f32; 2], |s, ((a, b), x)| [s[0] + a * x, s[1] + b * x]);
        for ((a, b), x) in a8.zip(b8).zip(x8) {
            for k in 0..8 {
                left[k] += a[k] * x[k];
                right[k] += b[k] * x[k];
            }
        }
        [left.iter().sum::<f32>() + rest[0], right.iter().sum::<f32>() + rest[1]]
    }
}

fn from_rate() -> f32 {
    word(8) as f32
}
