use super::dsp::{half_cosine, Biquad, Fft};
use std::f32::consts::{FRAC_PI_4, TAU};

pub const BANDS: usize = 6;
const CROSSOVER: f32 = 90.0;
const MIDDLE: f32 = 0.3;
const TINY: f32 = 1e-12;

#[derive(Clone, Copy, Default)]
struct Bin {
    left: f32,
    right: f32,
    cross: (f32, f32),
    middle: f32,
    around: (f32, f32),
}

pub struct Splitter {
    size: usize,
    hop: usize,
    at: usize,
    fft: Fft,
    window: Vec<f32>,
    voice: Vec<f32>,
    input: [Vec<f32>; 2],
    piled: [Vec<f32>; BANDS],
    ready: [Vec<f32>; BANDS],
    bins: Vec<Bin>,
    re: Vec<f32>,
    im: Vec<f32>,
    out: [(Vec<f32>, Vec<f32>); 3],
    slow: f32,
    quick: f32,
    high: [[Biquad; 2]; 2],
    low: [Biquad; 2],
    subs: Vec<f32>,
    sub_at: usize,
}

impl Splitter {
    pub fn new(rate: u32) -> Self {
        let size = if rate <= 50_000 { 1024 } else if rate <= 100_000 { 2048 } else { 4096 };
        let hop = size / 4;
        let rate = rate as f32;
        let voice = |k: usize| {
            let hz = k as f32 * rate / size as f32;
            half_cosine((hz - 120.0) / 100.0) * (1.0 - half_cosine((hz - 7000.0) / 3000.0))
        };
        let ease = |seconds: f32| (-(hop as f32) / rate / seconds).exp();
        Self {
            size,
            hop,
            at: 0,
            fft: Fft::new(size),
            window: (0..size).map(|i| (0.5 - 0.5 * (TAU * i as f32 / size as f32).cos()).max(0.0).sqrt()).collect(),
            voice: (0..=size / 2).map(voice).collect(),
            input: std::array::from_fn(|_| vec![0.0; size]),
            piled: std::array::from_fn(|_| vec![0.0; size]),
            ready: std::array::from_fn(|_| vec![0.0; hop]),
            bins: vec![Bin::default(); size / 2 + 1],
            re: vec![0.0; size],
            im: vec![0.0; size],
            out: std::array::from_fn(|_| (vec![0.0; size], vec![0.0; size])),
            slow: ease(0.04),
            quick: ease(0.02),
            high: [[Biquad::new(rate, CROSSOVER, false); 2]; 2],
            low: [Biquad::new(rate, CROSSOVER, true); 2],
            subs: vec![0.0; size],
            sub_at: 0,
        }
    }

    pub fn push(&mut self, sound: [f32; 2]) -> ([f32; BANDS], f32) {
        let place = self.size - self.hop + self.at;
        for side in 0..2 {
            self.input[side][place] = self.high[side].iter_mut().fold(sound[side], |x, f| f.run(x));
        }
        let deep = self.low.iter_mut().fold((sound[0] + sound[1]) * 0.5, |x, f| f.run(x));
        let bands = std::array::from_fn(|b| self.ready[b][self.at]);
        let sub = std::mem::replace(&mut self.subs[self.sub_at], deep);
        self.sub_at = (self.sub_at + 1) % self.size;
        self.at += 1;
        if self.at == self.hop {
            self.frame();
            self.at = 0;
        }
        (bands, sub)
    }

    fn frame(&mut self) {
        let (size, half, hop) = (self.size, self.size / 2, self.hop);
        for i in 0..size {
            self.re[i] = self.input[0][i] * self.window[i];
            self.im[i] = self.input[1][i] * self.window[i];
        }
        self.fft.run(&mut self.re, &mut self.im, false);
        for k in 0..=half {
            let j = (size - k) & (size - 1);
            let l = ((self.re[k] + self.re[j]) * 0.5, (self.im[k] - self.im[j]) * 0.5);
            let r = ((self.im[k] + self.im[j]) * 0.5, (self.re[j] - self.re[k]) * 0.5);
            let bin = &mut self.bins[k];
            let slow = |old: f32, new: f32| self.slow * old + (1.0 - self.slow) * new;
            bin.left = slow(bin.left, l.0 * l.0 + l.1 * l.1);
            bin.right = slow(bin.right, r.0 * r.0 + r.1 * r.1);
            bin.cross = (slow(bin.cross.0, l.0 * r.0 + l.1 * r.1), slow(bin.cross.1, l.1 * r.0 - l.0 * r.1));

            let (sum, apart) = (bin.left + bin.right, bin.left - bin.right);
            let cross = bin.cross.0 * bin.cross.0 + bin.cross.1 * bin.cross.1;
            let around = ((sum - (apart * apart + 4.0 * cross).sqrt()) * 0.5).max(0.0);
            let theta = 0.5 * (2.0 * bin.cross.0).atan2(apart);
            let pan = ((theta - FRAC_PI_4) / FRAC_PI_4).abs();
            let middle = if pan < MIDDLE { 1.0 - half_cosine(pan / MIDDLE) } else { 0.0 };
            let quick = |old: f32, new: f32| self.quick * old + (1.0 - self.quick) * new;
            bin.middle = quick(bin.middle, middle);
            bin.around = (quick(bin.around.0, (around / (bin.left + TINY)).min(1.0)), quick(bin.around.1, (around / (bin.right + TINY)).min(1.0)));

            let times = |x: (f32, f32), g: f32| (x.0 * g, x.1 * g);
            let less = |x: (f32, f32), y: (f32, f32)| (x.0 - y.0, x.1 - y.1);
            let (pl, pr) = (times(l, 1.0 - bin.around.0), times(r, 1.0 - bin.around.1));
            let centre = times((pl.0 + pr.0, pl.1 + pr.1), bin.middle * 0.5);
            let voice = self.voice[k];
            let parts = [times(centre, voice), times(centre, 1.0 - voice), less(pl, centre), less(pr, centre), times(l, bin.around.0), times(r, bin.around.1)];
            for (pair, (re, im)) in parts.chunks_exact(2).zip(self.out.iter_mut()) {
                let (a, b) = (pair[0], pair[1]);
                if k == 0 || k == half {
                    (re[k], im[k]) = (a.0, b.0);
                } else {
                    (re[k], im[k]) = (a.0 - b.1, a.1 + b.0);
                    (re[size - k], im[size - k]) = (a.0 + b.1, b.0 - a.1);
                }
            }
        }
        let gain = 0.5 / size as f32;
        for ((re, im), piled) in self.out.iter_mut().zip(self.piled.chunks_exact_mut(2)) {
            self.fft.run(re, im, true);
            for i in 0..size {
                let w = self.window[i] * gain;
                piled[0][i] += re[i] * w;
                piled[1][i] += im[i] * w;
            }
        }
        for (ready, piled) in self.ready.iter_mut().zip(self.piled.iter_mut()) {
            ready.copy_from_slice(&piled[..hop]);
            piled.copy_within(hop.., 0);
            piled[size - hop..].fill(0.0);
        }
        self.input.iter_mut().for_each(|side| side.copy_within(hop.., 0));
    }

    pub fn clear(&mut self) {
        (self.at, self.sub_at) = (0, 0);
        self.input.iter_mut().for_each(|x| x.fill(0.0));
        self.piled.iter_mut().chain(self.ready.iter_mut()).for_each(|x| x.fill(0.0));
        self.bins.fill(Bin::default());
        self.subs.fill(0.0);
        self.high.iter_mut().flatten().chain(self.low.iter_mut()).for_each(Biquad::clear);
    }
}
