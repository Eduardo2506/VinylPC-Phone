use super::fx::toward;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loudness {
    pub on: bool,
    pub boost: f32,
    pub press: f32,
}

impl Default for Loudness {
    fn default() -> Self {
        Self { on: false, boost: 4.0, press: 0.3 }
    }
}

impl Loudness {
    pub fn curve(&self) -> (f32, f32, f32) {
        let press = self.press.clamp(0.0, 1.0);
        let from = -10.0 - 24.0 * press;
        let slope = 1.0 - 1.0 / (1.0 + 3.0 * press);
        (from, slope, -from * slope * 0.5)
    }
}

const CEILING: f32 = 0.944;
const BLOCK: usize = 32;

pub fn decibels(level: f32) -> f32 {
    20.0 * level.max(1e-6).log10()
}

pub fn times(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

pub struct Press {
    rate: f32,
    follow: f32,
    gain: f32,
    hold: f32,
    pub amount: f32,
}

impl Press {
    pub fn new(rate: f32) -> Self {
        Self { rate, follow: 0.0, gain: 1.0, hold: 1.0, amount: 0.0 }
    }

    pub fn clear(&mut self) {
        (self.follow, self.gain, self.hold) = (0.0, 1.0, 1.0);
    }

    pub fn run(&mut self, set: &Loudness, sound: &mut [f32], channels: usize) -> f32 {
        if !set.on && self.amount == 0.0 {
            self.clear();
            return 0.0;
        }
        let target = if set.on { 1.0 } else { 0.0 };
        let ease = |seconds: f32| 1.0 - (-1.0 / (seconds * self.rate)).exp();
        let (attack, release, recover) = (ease(0.008), ease(0.18), ease(0.08));
        let (from, slope, makeup) = set.curve();
        let boost = set.boost.clamp(0.0, 12.0);
        let step = 1.0 / (self.rate * 0.15);
        let (mut deepest, mut most) = (1.0f32, 0.0f32);
        for block in sound.chunks_mut(BLOCK * channels) {
            let level = decibels(self.follow);
            let cut = if level > from { (from - level) * slope } else { 0.0 };
            most = most.min(cut);
            let glide = (times(boost + makeup + cut) - self.gain) / (block.len() / channels).max(1) as f32;
            for frame in block.chunks_exact_mut(channels) {
                let peak = frame.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                self.follow += (peak - self.follow) * if peak > self.follow { attack } else { release };
                self.gain += glide;
                self.amount = toward(self.amount, target, step);
                let loud = peak * self.gain;
                self.hold += (1.0 - self.hold) * recover;
                if loud * self.hold > CEILING {
                    self.hold = CEILING / loud;
                }
                deepest = deepest.min(self.hold);
                let change = 1.0 + (self.gain * self.hold - 1.0) * self.amount;
                frame.iter_mut().for_each(|x| *x *= change);
            }
        }
        (most + decibels(deepest)) * self.amount
    }
}
