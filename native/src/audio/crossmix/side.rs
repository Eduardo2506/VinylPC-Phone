use super::style::{Deck, Shape, OPEN};
use crate::audio::stage::dsp::{one_pole, Ring};
use std::f32::consts::PI;

pub const BLOCK: usize = 32;
const HISTORY: f32 = 8.0;
const ECHO: f32 = 2.5;

#[derive(Clone, Copy, Default)]
struct Svf {
    g: f32,
    k: f32,
    z: [[f32; 2]; 2],
}

impl Svf {
    fn set(&mut self, rate: f32, hz: f32, q: f32) {
        self.g = (PI * hz.clamp(8.0, rate * 0.45) / rate).tan();
        self.k = 1.0 / q.max(0.3);
    }

    fn run(&mut self, ch: usize, x: f32) -> [f32; 3] {
        let z = &mut self.z[ch];
        let a = 1.0 / (1.0 + self.g * (self.g + self.k));
        let band = a * (z[0] + self.g * (x - z[1]));
        let low = z[1] + self.g * band;
        *z = [2.0 * band - z[0], 2.0 * low - z[1]];
        [low, band * self.k, x - self.k * band - low]
    }
}

#[derive(Clone, Copy, Default)]
struct Gate {
    mix: f32,
    on: bool,
}

impl Gate {
    fn step(&mut self, rate: f32) -> f32 {
        let by = 1.0 / (0.02 * rate);
        self.mix = if self.on { (self.mix + by).min(1.0) } else { (self.mix - by).max(0.0) };
        self.mix
    }

    fn idle(&self) -> bool {
        !self.on && self.mix <= 0.0
    }
}

struct Room {
    lines: [Ring; 4],
    taps: [f32; 4],
    damp: [f32; 4],
    tone: f32,
}

impl Room {
    fn new(rate: f32) -> Self {
        let taps = [0.0297, 0.0371, 0.0411, 0.0437].map(|s| s * rate);
        Self { lines: taps.map(|t| Ring::new(t as usize + 8)), taps, damp: [0.0; 4], tone: one_pole(rate, 4500.0) }
    }

    fn run(&mut self, l: f32, r: f32) -> [f32; 2] {
        let mut read = [0.0f32; 4];
        for (k, read) in read.iter_mut().enumerate() {
            self.damp[k] += self.tone * (self.lines[k].read(self.taps[k]) - self.damp[k]);
            *read = self.damp[k];
        }
        let shared = read.iter().sum::<f32>() * 0.5;
        for (k, x) in [l, r, l, r].into_iter().enumerate() {
            self.lines[k].push(x * 0.5 + (read[k] - shared) * 0.86);
        }
        [read[0] + read[2], read[1] + read[3]]
    }
}

pub struct Side {
    rate: f32,
    low_cut: (Svf, Gate),
    high_cut: (Svf, Gate),
    bass: ([Svf; 2], Gate),
    low: Svf,
    mid: Svf,
    history: Vec<[f32; 2]>,
    written: u64,
    begun: u64,
    playing: Option<(u8, u32)>,
    last: [f32; 2],
    bump: [f32; 2],
    echo: [Ring; 2],
    echo_tone: [f32; 2],
    room: Room,
    ringing: bool,
    noise: Svf,
    seed: u32,
    before: Shape,
    gain: f32,
}

impl Side {
    pub fn new(rate: u32, stunts: bool, first: Shape, gain: f32) -> Self {
        let rate = rate as f32;
        let (mut low, mut mid) = (Svf::default(), Svf::default());
        low.set(rate, 160.0, 0.707);
        mid.set(rate, 1100.0, 0.6);
        let echo = || Ring::new((rate * ECHO) as usize + 8);
        Self {
            rate,
            low_cut: Default::default(),
            high_cut: Default::default(),
            bass: Default::default(),
            low,
            mid,
            history: if stunts { vec![[0.0; 2]; (rate * HISTORY) as usize] } else { Vec::new() },
            written: 0,
            begun: 0,
            playing: None,
            last: [0.0; 2],
            bump: [0.0; 2],
            echo: [echo(), echo()],
            echo_tone: [0.0; 2],
            room: Room::new(rate),
            ringing: false,
            noise: Svf::default(),
            seed: 0x9E37_79B9,
            before: first,
            gain: gain * first.gain,
        }
    }

    fn past(&self, at: f64) -> [f32; 2] {
        let size = self.history.len() as f64;
        let at = at.clamp((self.written as f64 - size + 2.0).max(0.0), (self.written as f64 - 1.0).max(0.0));
        let i = at as u64;
        let t = (at - i as f64) as f32;
        let of = |i: u64| self.history[(i.min(self.written.saturating_sub(1)) % self.history.len() as u64) as usize];
        let (a, b) = (of(i), of(i + 1));
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }

    fn deck(&mut self, x: [f32; 2], deck: Deck, beat: f64, per_beat: f64) -> [f32; 2] {
        if self.history.is_empty() {
            return x;
        }
        let size = self.history.len() as u64;
        self.history[(self.written % size) as usize] = x;
        self.written += 1;
        let now = (self.written - 1) as f64;
        let (kind, at) = match deck {
            Deck::Live => ((0, 0), now),
            Deck::Loop { beats, from } => {
                let into = (beat - f64::from(from)).max(0.0);
                let turn = (into / f64::from(beats)).floor();
                ((1, (from * 64.0) as u32 * 64 + turn as u32), now - turn * f64::from(beats) * per_beat)
            }
            Deck::Spin { beats, .. } | Deck::Stop { beats, .. } => {
                let back = matches!(deck, Deck::Spin { .. });
                if self.playing.is_none_or(|p| p.0 != 2) {
                    self.begun = self.written - 1;
                }
                let whole = f64::from(beats) * per_beat;
                let s = ((now - self.begun as f64) / whole).clamp(0.0, 1.0);
                let moved = whole * (s - s * s / 2.0);
                ((2, 0), if back { self.begun as f64 - moved * 2.2 } else { self.begun as f64 + moved })
            }
        };
        let y = if kind.0 == 0 { x } else { self.past(at) };
        if self.playing != Some(kind) {
            if self.playing.is_some() {
                self.bump = [self.last[0] - y[0], self.last[1] - y[1]];
            }
            self.playing = Some(kind);
        }
        let fall = (-1.0 / (0.003 * self.rate)).exp();
        self.bump = self.bump.map(|b| b * fall);
        self.last = [y[0] + self.bump[0], y[1] + self.bump[1]];
        self.last
    }

    pub fn run(&mut self, block: &mut [f32], shape: Shape, gain: f32, beat: f64, per_beat: f64) {
        let rate = self.rate;
        let frames = (block.len() / 2) as f32;
        self.low_cut.1.on = shape.low_cut > 21.0;
        self.high_cut.1.on = shape.high_cut < OPEN - 100.0;
        self.bass.1.on = shape.bass_cut > 0.001;
        if self.low_cut.1.on {
            self.low_cut.0.set(rate, shape.low_cut, shape.q);
        }
        if self.high_cut.1.on {
            self.high_cut.0.set(rate, shape.high_cut, shape.q);
        }
        if self.bass.1.on {
            let hz = 20.0 * 10.0f32.powf(shape.bass_cut.clamp(0.0, 1.0));
            self.bass.0[0].set(rate, hz, 0.541);
            self.bass.0[1].set(rate, hz, 1.307);
        }
        self.ringing |= shape.echo > 0.0 || shape.room > 0.0;
        if shape.noise > 0.0 {
            self.noise.set(rate, shape.noise_hz, 1.4);
        }
        let tone = one_pole(rate, 900.0 + 7000.0 * shape.echo_tone);
        let delay = (f64::from(shape.echo_beats) * per_beat).min(f64::from(rate * ECHO)) as f32;
        let from = (self.gain, self.before.low, self.before.mid, self.before.width, self.before.pan, self.before.echo, self.before.room, self.before.noise);
        let to = (gain * shape.gain, shape.low, shape.mid, shape.width, shape.pan, shape.echo, shape.room, shape.noise);
        for (i, frame) in block.chunks_exact_mut(2).enumerate() {
            let t = (i + 1) as f32 / frames;
            let glide = |a: f32, b: f32| a + (b - a) * t;
            let mut x = self.deck([frame[0], frame[1]], shape.deck, beat + i as f64 / per_beat, per_beat);
            let cuts = [self.low_cut.1.step(rate), self.high_cut.1.step(rate), self.bass.1.step(rate)];
            let (low, mid) = (glide(from.1, to.1) - 1.0, glide(from.2, to.2) - 1.0);
            for (ch, x) in x.iter_mut().enumerate() {
                if cuts[0] > 0.0 {
                    *x += (self.low_cut.0.run(ch, *x)[2] - *x) * cuts[0];
                }
                if cuts[1] > 0.0 {
                    *x += (self.high_cut.0.run(ch, *x)[0] - *x) * cuts[1];
                }
                if cuts[2] > 0.0 {
                    let once = self.bass.0[0].run(ch, *x)[2];
                    *x += (self.bass.0[1].run(ch, once)[2] - *x) * cuts[2];
                }
                let (deep, middle) = (self.low.run(ch, *x)[0], self.mid.run(ch, *x)[1]);
                *x += deep * low + middle * mid;
            }
            let (width, pan) = (glide(from.3, to.3), glide(from.4, to.4));
            let (m, s) = ((x[0] + x[1]) * 0.5, (x[0] - x[1]) * 0.5 * width);
            let level = glide(from.0, to.0);
            let sides = [(m + s) * (1.0 - pan.max(0.0) * 0.8), (m - s) * (1.0 + pan.min(0.0) * 0.8)];
            let mut y = sides.map(|v| v * level);
            if self.ringing {
                let (echo, room) = (glide(from.5, to.5), glide(from.6, to.6));
                for ch in 0..2 {
                    let wet = self.echo[ch].read(delay.max(1.0));
                    self.echo_tone[ch] += tone * (wet - self.echo_tone[ch]);
                    self.echo[ch].push(sides[ch] * gain * echo + self.echo_tone[ch] * shape.echo_back);
                    y[ch] += self.echo_tone[ch];
                }
                let wet = self.room.run(sides[0] * gain * room, sides[1] * gain * room);
                y = [y[0] + wet[0] * 0.7, y[1] + wet[1] * 0.7];
            }
            let noise = glide(from.7, to.7);
            if noise > 0.0 {
                for (ch, y) in y.iter_mut().enumerate() {
                    self.seed ^= self.seed << 13;
                    self.seed ^= self.seed >> 17;
                    self.seed ^= self.seed << 5;
                    *y += self.noise.run(ch, self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0)[1] * noise;
                }
            }
            frame.copy_from_slice(&y);
        }
        for (svf, gate) in [&mut self.low_cut, &mut self.high_cut] {
            if gate.idle() {
                svf.z = [[0.0; 2]; 2];
            }
        }
        if self.bass.1.idle() {
            self.bass.0.iter_mut().for_each(|f| f.z = [[0.0; 2]; 2]);
        }
        (self.before, self.gain) = (shape, gain * shape.gain);
    }
}
