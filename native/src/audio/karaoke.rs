use super::stage::dsp::{half_cosine, Fft};
use std::f32::consts::{FRAC_PI_4, TAU};

const HELD: usize = 7;
const BESIDE: usize = 7;
const FADE: f32 = 0.06;
const TINY: f32 = 1e-12;

#[derive(Clone, Copy, Default)]
struct Bin {
    left: f32,
    right: f32,
    cross: (f32, f32),
    mask: f32,
    past: [f32; HELD],
}

struct Splitter {
    size: usize,
    hop: usize,
    at: usize,
    frame: usize,
    fft: Fft,
    window: Vec<f32>,
    band: Vec<f32>,
    input: [Vec<f32>; 2],
    piled: [Vec<f32>; 2],
    ready: [Vec<f32>; 2],
    bins: Vec<Bin>,
    loud: Vec<f32>,
    masks: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    slow: f32,
    quick: f32,
}

fn middle_of<const N: usize>(mut values: [f32; N]) -> f32 {
    values.sort_unstable_by(f32::total_cmp);
    values[N / 2]
}

impl Splitter {
    fn new(rate: u32) -> Self {
        let size = if rate <= 50_000 { 4096 } else if rate <= 100_000 { 8192 } else { 16_384 };
        let hop = size / 4;
        let rate = rate as f32;
        let band = |k: usize| {
            let hz = k as f32 * rate / size as f32;
            half_cosine((hz - 130.0) / 110.0) * (1.0 - half_cosine((hz - 12_000.0) / 4000.0))
        };
        let ease = |seconds: f32| (-(hop as f32) / rate / seconds).exp();
        Self {
            size,
            hop,
            at: 0,
            frame: 0,
            fft: Fft::new(size),
            window: (0..size).map(|i| (0.5 - 0.5 * (TAU * i as f32 / size as f32).cos()).max(0.0).sqrt()).collect(),
            band: (0..=size / 2).map(band).collect(),
            input: std::array::from_fn(|_| vec![0.0; size]),
            piled: std::array::from_fn(|_| vec![0.0; size]),
            ready: std::array::from_fn(|_| vec![0.0; hop]),
            bins: vec![Bin::default(); size / 2 + 1],
            loud: vec![0.0; size / 2 + 1],
            masks: vec![0.0; size / 2 + 1],
            re: vec![0.0; size],
            im: vec![0.0; size],
            slow: ease(0.07),
            quick: ease(0.018),
        }
    }

    fn push(&mut self, sound: [f32; 2], cut: f32) -> [f32; 2] {
        let place = self.size - self.hop + self.at;
        self.input[0][place] = sound[0];
        self.input[1][place] = sound[1];
        let out = [self.ready[0][self.at], self.ready[1][self.at]];
        self.at += 1;
        if self.at == self.hop {
            self.at = 0;
            self.split(cut);
        }
        out
    }

    fn split(&mut self, cut: f32) {
        let (size, half, hop) = (self.size, self.size / 2, self.hop);
        for i in 0..size {
            self.re[i] = self.input[0][i] * self.window[i];
            self.im[i] = self.input[1][i] * self.window[i];
        }
        self.fft.run(&mut self.re, &mut self.im, false);
        self.frame = (self.frame + 1) % HELD;
        let pair = |re: &[f32], im: &[f32], k: usize| {
            let j = (size - k) & (size - 1);
            (((re[k] + re[j]) * 0.5, (im[k] - im[j]) * 0.5), ((im[k] + im[j]) * 0.5, (re[j] - re[k]) * 0.5))
        };
        for k in 0..=half {
            let (l, r) = pair(&self.re, &self.im, k);
            self.loud[k] = ((l.0 + r.0).powi(2) + (l.1 + r.1).powi(2)).sqrt() * 0.5;
            let bin = &mut self.bins[k];
            let slow = |old: f32, new: f32| self.slow * old + (1.0 - self.slow) * new;
            bin.left = slow(bin.left, l.0 * l.0 + l.1 * l.1);
            bin.right = slow(bin.right, r.0 * r.0 + r.1 * r.1);
            bin.cross = (slow(bin.cross.0, l.0 * r.0 + l.1 * r.1), slow(bin.cross.1, l.1 * r.0 - l.0 * r.1));
            bin.past[self.frame] = self.loud[k];
        }
        for k in 0..=half {
            if self.band[k] <= 0.0 {
                self.masks[k] = 0.0;
                continue;
            }
            let bin = &mut self.bins[k];
            let (sum, apart) = (bin.left + bin.right, bin.left - bin.right);
            let cross = bin.cross.0 * bin.cross.0 + bin.cross.1 * bin.cross.1;
            let around = ((sum - (apart * apart + 4.0 * cross).sqrt()) / (sum + TINY)).clamp(0.0, 1.0);
            let pan = ((0.5 * (2.0 * bin.cross.0).atan2(apart) - FRAC_PI_4) / FRAC_PI_4).abs();
            let centred = 1.0 - half_cosine((pan - 0.1) / 0.3);
            let held = middle_of(bin.past);
            let beside: [f32; BESIDE * 2 + 1] = std::array::from_fn(|i| self.loud[(k + i).saturating_sub(BESIDE).min(half)]);
            let flat = middle_of(beside);
            let hit = flat * flat / (held * held + flat * flat + TINY);
            let wanted = centred * (1.0 - around * around) * (1.0 - 0.75 * half_cosine((hit - 0.45) / 0.5));
            bin.mask = self.quick * bin.mask + (1.0 - self.quick) * wanted;
            self.masks[k] = bin.mask;
        }
        for k in 0..=half {
            let j = (size - k) & (size - 1);
            let near = (self.masks[k.saturating_sub(1)] + 2.0 * self.masks[k] + self.masks[(k + 1).min(half)]) * 0.25;
            let take = near * self.band[k] * cut * 0.5;
            let (l, r) = pair(&self.re, &self.im, k);
            let centre = ((l.0 + r.0) * take, (l.1 + r.1) * take);
            let (l, r) = ((l.0 - centre.0, l.1 - centre.1), (r.0 - centre.0, r.1 - centre.1));
            if k == 0 || k == half {
                (self.re[k], self.im[k]) = (l.0, r.0);
            } else {
                (self.re[k], self.im[k]) = (l.0 - r.1, l.1 + r.0);
                (self.re[j], self.im[j]) = (l.0 + r.1, r.0 - l.1);
            }
        }
        self.fft.run(&mut self.re, &mut self.im, true);
        let gain = 0.5 / size as f32;
        for i in 0..size {
            let w = self.window[i] * gain;
            self.piled[0][i] += self.re[i] * w;
            self.piled[1][i] += self.im[i] * w;
        }
        for side in 0..2 {
            self.ready[side].copy_from_slice(&self.piled[side][..hop]);
            self.piled[side].copy_within(hop.., 0);
            self.piled[side][size - hop..].fill(0.0);
            self.input[side].copy_within(hop.., 0);
        }
    }
}

pub struct Karaoke {
    rate: u32,
    splitter: Option<Box<Splitter>>,
    filled: usize,
    cut: f32,
    pub amount: f32,
}

impl Karaoke {
    pub fn new(rate: u32) -> Self {
        Self { rate, splitter: None, filled: 0, cut: 0.0, amount: 0.0 }
    }

    pub fn clear(&mut self) {
        self.splitter = None;
        self.filled = 0;
        self.amount = 0.0;
    }

    pub fn delay(rate: u32) -> f32 {
        (if rate <= 50_000 { 4096.0 } else if rate <= 100_000 { 8192.0 } else { 16_384.0 }) / rate.max(1) as f32
    }

    pub fn run(&mut self, cut: f32, sound: &mut [f32], channels: usize) {
        if cut <= 0.0 && self.amount <= 0.0 {
            if self.splitter.is_some() {
                self.clear();
            }
            return;
        }
        if channels < 2 {
            return;
        }
        let rate = self.rate;
        let splitter = self.splitter.get_or_insert_with(|| Box::new(Splitter::new(rate)));
        let step = 1.0 / (FADE * rate as f32);
        for frame in sound.chunks_exact_mut(channels) {
            if cut > 0.0 {
                self.cut += (cut - self.cut).clamp(-step, step);
            }
            let out = splitter.push([frame[0], frame[1]], self.cut);
            self.filled = (self.filled + 1).min(splitter.size * 2);
            let wanted = if cut > 0.0 && self.filled >= splitter.size { 1.0 } else { 0.0 };
            self.amount = super::fx::toward(self.amount, wanted, step);
            let wet = half_cosine(self.amount);
            for side in 0..2 {
                frame[side] += (out[side] - frame[side]) * wet;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 48_000;
    const LONG: usize = RATE * 4;

    fn noise(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn voice() -> Vec<f32> {
        let mut phase = 0.0f32;
        (0..LONG)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                phase += TAU * 230.0 * (1.0 + 0.018 * (TAU * 5.2 * t).sin()) / RATE as f32;
                (1..14).map(|n| (phase * n as f32).sin() / n as f32).sum::<f32>() * 0.16 * (0.75 + 0.25 * (TAU * 0.9 * t).sin())
            })
            .collect()
    }

    fn guitar() -> Vec<f32> {
        (0..LONG).map(|i| [330.0f32, 415.3, 494.0].iter().map(|hz| (TAU * hz * i as f32 / RATE as f32).sin()).sum::<f32>() * 0.07).collect()
    }

    fn drums() -> (Vec<f32>, Vec<f32>) {
        let mut seed = 7;
        let beat = |i: usize, every: usize| (i % every) as f32 / RATE as f32;
        let kick = (0..LONG).map(|i| (TAU * 58.0 * beat(i, RATE / 2)).sin() * (-beat(i, RATE / 2) * 14.0).exp() * 0.5).collect();
        let snare = (0..LONG).map(|i| noise(&mut seed) * (-beat(i, RATE / 2) * 26.0).exp() * 0.35).collect();
        (kick, snare)
    }

    fn mixed(parts: &[(&[f32], f32, f32)]) -> Vec<f32> {
        (0..LONG).flat_map(|i| [parts.iter().map(|p| p.0[i] * p.1).sum::<f32>(), parts.iter().map(|p| p.0[i] * p.2).sum::<f32>()]).collect()
    }

    fn kept(out: &[f32], part: &[f32], side: usize) -> f32 {
        let late = 4096;
        let (mut with, mut own) = (0.0f64, 0.0f64);
        for i in RATE..LONG - late {
            with += f64::from(out[(i + late) * 2 + side]) * f64::from(part[i]);
            own += f64::from(part[i]) * f64::from(part[i]);
        }
        (with / own) as f32
    }

    fn run(cut: f32, sound: &mut [f32]) {
        let mut karaoke = Karaoke::new(RATE as u32);
        sound.chunks_mut(960).for_each(|chunk| karaoke.run(cut, chunk, 2));
    }

    #[test]
    fn the_voice_goes_and_the_band_stays() {
        let (voice, guitar, (kick, snare)) = (voice(), guitar(), drums());
        let mut sound = mixed(&[(&voice, 1.0, 1.0), (&guitar, 1.0, 0.15), (&kick, 1.0, 1.0), (&snare, 1.0, 1.0)]);
        run(1.0, &mut sound);
        let left = [kept(&sound, &voice, 0), kept(&sound, &guitar, 0), kept(&sound, &kick, 0), kept(&sound, &snare, 0)];
        println!("voice {:.3} guitar {:.3} kick {:.3} snare {:.3}", left[0], left[1], left[2], left[3]);
        assert!(left[0].abs() < 0.16, "voice {}", left[0]);
        assert!(left[1] > 0.85 && left[2] > 0.85 && left[3] > 0.4, "{left:?}");
    }

    #[test]
    fn half_a_cut_leaves_about_half_the_voice() {
        let voice = voice();
        let mut sound = mixed(&[(&voice, 1.0, 1.0)]);
        run(0.5, &mut sound);
        let left = kept(&sound, &voice, 0);
        assert!((0.4..0.65).contains(&left), "{left}");
    }

    #[test]
    fn nothing_changes_while_it_is_off() {
        let guitar = guitar();
        let before = mixed(&[(&guitar, 1.0, 0.4)]);
        let mut sound = before.clone();
        run(0.0, &mut sound);
        assert_eq!(before, sound);
    }

    #[test]
    fn turning_it_on_and_off_never_clicks() {
        let guitar: Vec<f32> = (0..LONG).map(|i| (TAU * 200.0 * i as f32 / RATE as f32).sin() * 0.4).collect();
        let mut sound = mixed(&[(&guitar, 1.0, 0.2)]);
        let mut karaoke = Karaoke::new(RATE as u32);
        for (k, chunk) in sound.chunks_mut(960).enumerate() {
            karaoke.run(if (40..110).contains(&k) { 1.0 } else { 0.0 }, chunk, 2);
        }
        let steepest = sound.chunks_exact(2).map(|f| f[0]).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(steepest < 0.4 * TAU * 200.0 / RATE as f32 * 1.6, "{steepest}");
        assert!(karaoke.splitter.is_none());
    }
}
