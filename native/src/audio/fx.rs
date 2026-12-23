use super::karaoke::Karaoke;
use super::loudness::{Loudness, Press};
use super::mixer::{Mixer, MixerControl};
use super::spatial::{Ears, Spatial};
use super::stage::{Stage, StageControl};
use std::f32::consts::{PI, SQRT_2, TAU};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reverb {
    pub on: bool,
    pub mix: f32,
    pub room: f32,
    pub damping: f32,
    pub wet: f32,
    pub dry: f32,
    pub width: f32,
    pub delay_ms: f32,
    pub low_cut: f32,
}

impl Default for Reverb {
    fn default() -> Self {
        Self { on: false, mix: 0.5, room: 0.55, damping: 0.45, wet: 0.6, dry: 1.0, width: 1.0, delay_ms: 12.0, low_cut: 180.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    pub on: bool,
    pub speed: f32,
    pub depth: f32,
    pub echo: f32,
}

impl Orbit {
    fn room(&self) -> Reverb {
        let echo = self.echo.clamp(0.0, 1.0);
        Reverb {
            on: self.on && echo > 0.0,
            mix: 0.15 + 0.45 * echo,
            room: 0.25 + 0.6 * echo,
            damping: 0.45,
            wet: 0.35 + 0.25 * echo,
            dry: 1.0,
            width: 1.0,
            delay_ms: 6.0 + 26.0 * echo,
            low_cut: 180.0,
        }
    }
}

impl Default for Orbit {
    fn default() -> Self {
        Self { on: false, speed: 0.15, depth: 0.85, echo: 0.4 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxSettings {
    pub reverb: Reverb,
    pub orbit: Orbit,
    pub loudness: Loudness,
    pub spatial: Spatial,
    pub semitones: f32,
    pub keep_pitch: bool,
}

impl Default for FxSettings {
    fn default() -> Self {
        Self {
            reverb: Reverb::default(),
            orbit: Orbit::default(),
            loudness: Loudness::default(),
            spatial: Spatial::default(),
            semitones: 0.0,
            keep_pitch: true,
        }
    }
}

impl FxSettings {
    fn shift(&self, speed: f32) -> f32 {
        if self.keep_pitch {
            self.semitones.clamp(-12.0, 12.0) - 12.0 * speed.clamp(0.25, 4.0).log2()
        } else {
            0.0
        }
    }
}

#[derive(Default)]
pub struct FxControl {
    version: AtomicU32,
    settings: Mutex<FxSettings>,
    pressed: AtomicU32,
    voice: AtomicU32,
    pub stage: StageControl,
    pub mixer: MixerControl,
}

impl FxControl {
    pub fn cut_voice(&self, cut: f32) {
        self.voice.store(cut.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn pressed_db(&self) -> f32 {
        f32::from_bits(self.pressed.load(Ordering::Relaxed))
    }

    pub fn set(&self, settings: FxSettings) {
        if let Ok(mut now) = self.settings.lock() {
            if *now != settings {
                *now = settings;
                self.version.fetch_add(1, Ordering::Release);
            }
        }
    }
}

pub fn toward(now: f32, target: f32, step: f32) -> f32 {
    if now < target {
        (now + step).min(target)
    } else {
        (now - step).max(target)
    }
}

struct Comb {
    line: Vec<f32>,
    at: usize,
    store: f32,
}

impl Comb {
    fn new(size: usize) -> Self {
        Self { line: vec![0.0; size.max(1)], at: 0, store: 0.0 }
    }

    fn step(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.line[self.at];
        self.store = out * (1.0 - damp) + self.store * damp;
        self.line[self.at] = input + self.store * feedback;
        self.at = if self.at + 1 == self.line.len() { 0 } else { self.at + 1 };
        out
    }

    fn clear(&mut self) {
        self.line.fill(0.0);
        self.store = 0.0;
    }
}

struct Allpass {
    line: Vec<f32>,
    at: usize,
}

impl Allpass {
    fn new(size: usize) -> Self {
        Self { line: vec![0.0; size.max(1)], at: 0 }
    }

    fn step(&mut self, input: f32) -> f32 {
        let held = self.line[self.at];
        self.line[self.at] = input + held * 0.5;
        self.at = if self.at + 1 == self.line.len() { 0 } else { self.at + 1 };
        held - input
    }
}

const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASSES: [usize; 4] = [556, 441, 341, 225];
const SPREAD: usize = 23;
const LONGEST_DELAY_MS: f32 = 150.0;
const SEND: f32 = 0.015;
const QUIET: f32 = 1e-18;

struct Side {
    combs: Vec<Comb>,
    allpasses: Vec<Allpass>,
}

impl Side {
    fn new(scale: f32, spread: usize) -> Self {
        let sized = |size: usize| ((size + spread) as f32 * scale).round() as usize;
        Self { combs: COMBS.iter().map(|s| Comb::new(sized(*s))).collect(), allpasses: ALLPASSES.iter().map(|s| Allpass::new(sized(*s))).collect() }
    }

    fn step(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let sum = self.combs.iter_mut().map(|c| c.step(input, feedback, damp)).sum();
        self.allpasses.iter_mut().fold(sum, |x, a| a.step(x))
    }

    fn clear(&mut self) {
        self.combs.iter_mut().for_each(Comb::clear);
        self.allpasses.iter_mut().for_each(|a| a.line.fill(0.0));
    }
}

struct Room {
    rate: f32,
    left: Side,
    right: Side,
    delay: Vec<f32>,
    at: usize,
    cut: (f32, f32),
    amount: f32,
    levels: [f32; 4],
    empty: bool,
}

impl Room {
    fn new(rate: f32) -> Self {
        let scale = rate / 44_100.0;
        Self {
            rate,
            left: Side::new(scale, 0),
            right: Side::new(scale, SPREAD),
            delay: vec![0.0; (rate * LONGEST_DELAY_MS / 1000.0) as usize + 2],
            at: 0,
            cut: (0.0, 0.0),
            amount: 0.0,
            levels: [0.0, 0.0, 0.0, 1.0],
            empty: true,
        }
    }

    fn clear(&mut self) {
        if !self.empty {
            self.left.clear();
            self.right.clear();
            self.delay.fill(0.0);
            self.cut = (0.0, 0.0);
            self.empty = true;
        }
    }

    fn run(&mut self, set: &Reverb, sound: &mut [f32], channels: usize) {
        let target = if set.on { 1.0 } else { 0.0 };
        if !set.on && self.amount == 0.0 {
            self.clear();
            return;
        }
        self.empty = false;
        let feedback = set.room.clamp(0.0, 1.0) * 0.28 + 0.7;
        let damp = set.damping.clamp(0.0, 1.0) * 0.4;
        let behind = ((set.delay_ms.clamp(0.0, LONGEST_DELAY_MS) / 1000.0 * self.rate) as usize).min(self.delay.len() - 1);
        let keep = (-TAU * set.low_cut.clamp(10.0, 2000.0) / self.rate).exp();
        let wet = set.wet.clamp(0.0, 1.0) * 3.0;
        let width = set.width.clamp(0.0, 1.0);
        let wanted = [wet * (width / 2.0 + 0.5), wet * (1.0 - width) / 2.0, set.mix.clamp(0.0, 1.0), set.dry.clamp(0.0, 1.0)];
        let frames = (sound.len() / channels).max(1) as f32;
        let glide = [0, 1, 2, 3].map(|i| (wanted[i] - self.levels[i]) / frames);
        let fade = 1.0 / (self.rate * 0.15);
        for frame in sound.chunks_exact_mut(channels) {
            let (l, r) = (frame[0], if channels > 1 { frame[1] } else { frame[0] });
            self.amount = toward(self.amount, target, fade);
            for (level, step) in self.levels.iter_mut().zip(glide) {
                *level += step;
            }
            self.delay[self.at] = (l + r) * SEND;
            let read = if self.at >= behind { self.at - behind } else { self.at + self.delay.len() - behind };
            self.at = if self.at + 1 == self.delay.len() { 0 } else { self.at + 1 };
            let heard = self.delay[read];
            self.cut = (keep * (self.cut.0 + heard - self.cut.1), heard);
            let input = self.cut.0 + QUIET;
            let (a, b) = (self.left.step(input, feedback, damp), self.right.step(input, feedback, damp));
            let gain = self.amount * self.levels[2];
            let less = self.levels[3] - 1.0;
            if channels > 1 {
                frame[0] = l + (a * self.levels[0] + b * self.levels[1] + l * less) * gain;
                frame[1] = r + (b * self.levels[0] + a * self.levels[1] + r * less) * gain;
            } else {
                frame[0] = l + (a * (self.levels[0] + self.levels[1]) + l * less) * gain;
            }
        }
        self.levels = wanted;
    }
}

struct Circle {
    rate: f32,
    phase: f32,
    amount: f32,
    depth: f32,
}

impl Circle {
    fn run(&mut self, set: &Orbit, sound: &mut [f32], channels: usize) {
        let target = if set.on { 1.0 } else { 0.0 };
        if channels < 2 || (!set.on && self.amount == 0.0) {
            self.phase = 0.0;
            return;
        }
        let depth = set.depth.clamp(0.0, 1.0);
        let turn = TAU * set.speed.clamp(0.03, 0.5) / self.rate;
        let step = 1.0 / (self.rate * 0.08);
        for frame in sound.chunks_exact_mut(channels) {
            self.amount = toward(self.amount, target, step);
            self.depth = toward(self.depth, depth, step);
            self.phase = (self.phase + turn) % TAU;
            let angle = (self.phase.sin() * self.depth + 1.0) * PI / 4.0;
            let (l, r) = (frame[0], frame[1]);
            let (middle, together) = ((l + r) * 0.5, self.depth * 0.6);
            let (from_l, from_r) = (l + (middle - l) * together, r + (middle - r) * together);
            frame[0] = l + (from_l * angle.cos() * SQRT_2 - l) * self.amount;
            frame[1] = r + (from_r * angle.sin() * SQRT_2 - r) * self.amount;
        }
    }
}

const HISTORY: usize = 1 << 14;
const STRIDE: usize = 4;

struct Shifter {
    rate: f32,
    history: Vec<[f32; 2]>,
    written: u64,
    head: f64,
    old_head: f64,
    fading: usize,
    amount: f32,
    ratio: f64,
}

impl Shifter {
    fn new(rate: f32) -> Self {
        Self { rate, history: vec![[0.0; 2]; HISTORY], written: 0, head: 0.0, old_head: 0.0, fading: 0, amount: 0.0, ratio: 1.0 }
    }

    fn ms(&self, ms: f32) -> f64 {
        (self.rate * ms / 1000.0) as f64
    }

    fn clear(&mut self) {
        self.history.fill([0.0; 2]);
        self.written = 0;
        self.head = 0.0;
        self.fading = 0;
    }

    fn mono(&self, at: i64) -> f32 {
        if at < 0 {
            return 0.0;
        }
        let [l, r] = self.history[at as usize % HISTORY];
        l + r
    }

    fn read(&self, at: f64) -> [f32; 2] {
        if at < 1.0 {
            return [0.0; 2];
        }
        let base = at.floor();
        let t = (at - base) as f32;
        let i = base as usize;
        let p = |k: usize| self.history[(i + k - 1) % HISTORY];
        let (a, b, c, d) = (p(0), p(1), p(2), p(3));
        [0, 1].map(|ch| {
            let (y0, y1, y2, y3) = (a[ch], b[ch], c[ch], d[ch]);
            let c1 = 0.5 * (y2 - y0);
            let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
            let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
            ((c3 * t + c2) * t + c1) * t + y1
        })
    }

    fn best_jump(&self, back: bool) -> f64 {
        let (near, far) = (self.ms(6.0) as i64, self.ms(24.0) as i64);
        let length = self.ms(12.0) as usize / STRIDE;
        let from = self.head as i64;
        let (mut best, mut chosen) = (f32::MIN, near);
        let mut jump = near;
        while jump <= far {
            let to = if back { from - jump } else { from + jump };
            let (mut product, mut power) = (0.0f32, 1e-9f32);
            for k in 0..length {
                let step = (k * STRIDE) as i64;
                let (x, y) = (self.mono(from + step), self.mono(to + step));
                product += x * y;
                power += y * y;
            }
            let score = product / power.sqrt();
            if score > best {
                (best, chosen) = (score, jump);
            }
            jump += STRIDE as i64 / 2;
        }
        chosen as f64
    }

    fn run(&mut self, semitones: f32, sound: &mut [f32], channels: usize) {
        let on = semitones.abs() > 0.01;
        if !on && self.amount == 0.0 {
            self.written = 0;
            self.fading = 0;
            return;
        }
        if on {
            self.ratio = 2f64.powf(semitones.clamp(-24.0, 24.0) as f64 / 12.0);
        }
        if self.written == 0 {
            self.clear();
        }
        let blend = self.ms(8.0) as usize;
        let room = self.ms(12.0) + 8.0;
        let nearest = room * self.ratio.max(1.0) + 4.0;
        let farthest = nearest + self.ms(26.0);
        let step = 1.0 / (self.rate * 0.04);
        for frame in sound.chunks_exact_mut(channels) {
            let (l, r) = (frame[0], if channels > 1 { frame[1] } else { frame[0] });
            self.history[self.written as usize % HISTORY] = [l, r];
            self.written += 1;
            self.amount = toward(self.amount, if on { 1.0 } else { 0.0 }, step);
            let behind = self.written as f64 - self.head;
            if self.fading == 0 {
                let jump = if behind < nearest {
                    -self.best_jump(true)
                } else if behind > farthest {
                    self.best_jump(false)
                } else {
                    0.0
                };
                if jump != 0.0 {
                    self.old_head = self.head;
                    self.head += jump;
                    self.fading = blend;
                }
            }
            let mut out = self.read(self.head);
            if self.fading > 0 {
                let old = self.read(self.old_head);
                let t = self.fading as f32 / blend as f32;
                let keep = 0.5 - 0.5 * (PI * t).cos();
                out = [0, 1].map(|ch| out[ch] + (old[ch] - out[ch]) * keep);
                self.old_head += self.ratio;
                self.fading -= 1;
            }
            self.head += self.ratio;
            frame[0] = l + (out[0] - l) * self.amount;
            if channels > 1 {
                frame[1] = r + (out[1] - r) * self.amount;
            }
        }
    }
}

const KNEE: f32 = 0.89;

fn soft(sample: f32) -> f32 {
    let size = sample.abs();
    if size <= KNEE {
        return sample;
    }
    (KNEE + (1.0 - KNEE) * ((size - KNEE) / (1.0 - KNEE)).tanh()).copysign(sample)
}

pub struct Effects {
    rate: u32,
    channels: usize,
    seen: u32,
    now: FxSettings,
    karaoke: Karaoke,
    room: Room,
    circle: Circle,
    echo: Room,
    shifter: Shifter,
    ears: Ears,
    press: Press,
    stage: Stage,
    mixer: Mixer,
}

impl Effects {
    pub fn new(hz: u32, channels: usize) -> Self {
        let rate = hz as f32;
        Self {
            rate: hz,
            channels: channels.max(1),
            seen: 0,
            now: FxSettings::default(),
            karaoke: Karaoke::new(hz),
            room: Room::new(rate),
            circle: Circle { rate, phase: 0.0, amount: 0.0, depth: 0.0 },
            echo: Room::new(rate),
            shifter: Shifter::new(rate),
            ears: Ears::new(rate),
            press: Press::new(rate),
            stage: Stage::default(),
            mixer: Mixer::new(hz),
        }
    }

    pub fn clear(&mut self) {
        self.karaoke.clear();
        self.room.clear();
        self.echo.clear();
        self.shifter.clear();
        self.ears.clear();
        self.press.clear();
        self.stage.clear();
        self.mixer.clear();
    }

    fn refresh(&mut self, control: &FxControl) {
        let version = control.version.load(Ordering::Acquire);
        if version != self.seen {
            if let Ok(settings) = control.settings.try_lock() {
                self.now = *settings;
                self.seen = version;
            }
        }
    }

    pub fn process(&mut self, control: &FxControl, sound: &mut [f32], speed: f32) {
        self.refresh(control);
        self.karaoke.run(f32::from_bits(control.voice.load(Ordering::Relaxed)), sound, self.channels);
        self.shifter.run(self.now.shift(speed), sound, self.channels);
        self.mixer.run(&control.mixer, sound, self.channels);
        self.stage.run(&control.stage, self.rate, sound, self.channels);
        let spatial = Spatial { on: self.now.spatial.on && !self.stage.on(), ..self.now.spatial };
        self.ears.run(&spatial, sound, self.channels);
        self.room.run(&self.now.reverb, sound, self.channels);
        let pressed = self.press.run(&self.now.loudness, sound, self.channels);
        control.pressed.store(pressed.to_bits(), Ordering::Relaxed);
        self.circle.run(&self.now.orbit, sound, self.channels);
        self.echo.run(&self.now.orbit.room(), sound, self.channels);
        let amounts = [self.shifter.amount, self.room.amount, self.press.amount, self.circle.amount, self.echo.amount];
        if self.mixer.amount > 0.0 || self.stage.active() || self.ears.active() || amounts.iter().any(|a| *a > 0.0) {
            sound.iter_mut().for_each(|x| *x = soft(*x));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn play(settings: FxSettings, seconds: f32, tone: impl Fn(f32) -> [f32; 2]) -> Vec<[f32; 2]> {
        let control = FxControl::default();
        control.set(settings);
        let mut effects = Effects::new(RATE, 2);
        let total = (RATE as f32 * seconds) as usize;
        let mut out = Vec::with_capacity(total);
        for start in (0..total).step_by(480) {
            let mut block: Vec<f32> = (start..start + 480).flat_map(|i| tone(i as f32 / RATE as f32)).collect();
            effects.process(&control, &mut block, 1.0);
            out.extend(block.chunks_exact(2).map(|f| [f[0], f[1]]));
        }
        out
    }

    fn sine(hz: f32) -> impl Fn(f32) -> [f32; 2] {
        move |t| [0.4 * (TAU * hz * t).sin(); 2]
    }

    fn strength(sound: &[[f32; 2]], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, f) in sound.iter().enumerate() {
            let w = 2.0 * std::f64::consts::PI * hz as f64 * i as f64 / RATE as f64;
            let window = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / sound.len() as f64).cos();
            re += f[0] as f64 * w.cos() * window;
            im += f[0] as f64 * w.sin() * window;
        }
        ((re * re + im * im).sqrt() * 4.0 / sound.len() as f64) as f32
    }

    fn loudness(sound: &[[f32; 2]], side: usize) -> f32 {
        (sound.iter().map(|f| f[side] * f[side]).sum::<f32>() / sound.len().max(1) as f32).sqrt()
    }

    #[test]
    fn nothing_on_leaves_the_song_alone() {
        let out = play(FxSettings::default(), 0.2, sine(440.0));
        assert!(out.iter().enumerate().all(|(i, f)| f[0] == sine(440.0)(i as f32 / RATE as f32)[0]));
    }

    #[test]
    fn pitch_moves_without_changing_the_length() {
        for semitones in [-12.0f32, -5.0, -1.0, 1.0, 3.0, 7.0, 12.0] {
            for hz in [220.0f32, 440.0, 1000.0] {
                let out = play(FxSettings { semitones, ..FxSettings::default() }, 2.0, sine(hz));
                assert_eq!(out.len(), 2 * RATE as usize);
                let steady = &out[RATE as usize / 2..];
                let wanted = hz * 2f32.powf(semitones / 12.0);
                let (hit, left) = (strength(steady, wanted), strength(steady, hz));
                assert!(hit > 0.32, "{semitones} {hz}: {hit}");
                assert!(left < 0.04, "{semitones} {hz}: {left}");
                let jump = steady.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
                assert!(jump < 0.4 * TAU * wanted / RATE as f32 * 1.6 + 0.01, "{semitones} {hz}: {jump}");
            }
        }
    }

    #[test]
    fn the_room_rings_and_then_goes_quiet() {
        let set = FxSettings { reverb: Reverb { on: true, ..Reverb::default() }, ..FxSettings::default() };
        let out = play(set, 6.0, |t| if t < 0.5 { sine(600.0)(t) } else { [0.0; 2] });
        let at = |from: f32, to: f32| loudness(&out[(from * RATE as f32) as usize..(to * RATE as f32) as usize], 0);
        assert!(at(0.55, 0.75) > 0.002, "{}", at(0.55, 0.75));
        assert!(at(5.5, 6.0) < at(0.55, 0.75) * 0.05);
        assert!(out.iter().all(|f| f[0].is_finite() && f[0].abs() <= 1.0));
    }

    #[test]
    fn the_song_goes_from_one_ear_to_the_other() {
        let set = FxSettings { orbit: Orbit { on: true, speed: 0.25, depth: 1.0, echo: 0.0 }, ..FxSettings::default() };
        let out = play(set, 4.0, sine(500.0));
        let near = |second: f32| {
            let start = ((second - 0.05) * RATE as f32) as usize;
            let part = &out[start..start + RATE as usize / 10];
            (loudness(part, 0), loudness(part, 1))
        };
        let (l1, r1) = near(1.0);
        let (l3, r3) = near(3.0);
        assert!(r1 > l1 * 5.0 && l3 > r3 * 5.0, "{l1} {r1} {l3} {r3}");
        let (l2, r2) = near(2.0);
        assert!((l2 - r2).abs() < 0.05 && (l2 - 0.283).abs() < 0.05, "{l2} {r2}");
    }

    #[test]
    fn everything_together_is_fast_and_never_too_loud() {
        let set = FxSettings { reverb: Reverb { on: true, room: 0.95, wet: 1.0, mix: 1.0, ..Reverb::default() }, orbit: Orbit { on: true, echo: 1.0, ..Orbit::default() }, semitones: 4.0, loudness: Loudness { on: true, boost: 12.0, press: 0.5 }, spatial: Spatial { on: true, speakers: true, ..Spatial::default() }, keep_pitch: true };
        let start = std::time::Instant::now();
        let out = play(set, 10.0, |t| [0.95 * (TAU * 90.0 * t).sin().signum(), 0.95 * (TAU * 130.0 * t).sin()]);
        assert!(out.iter().flatten().all(|x| x.is_finite() && x.abs() <= 1.0));
        println!("10 s of sound in {:?}", start.elapsed());
    }

    #[test]
    fn turning_effects_off_gives_the_song_back() {
        let control = FxControl::default();
        control.set(FxSettings { reverb: Reverb { on: true, ..Reverb::default() }, orbit: Orbit { on: true, ..Orbit::default() }, semitones: 2.0, loudness: Loudness { on: true, ..Loudness::default() }, spatial: Spatial { on: true, mono: true, ..Spatial::default() }, keep_pitch: true });
        let mut effects = Effects::new(RATE, 2);
        let mut last = Vec::new();
        for round in 0..200 {
            if round == 100 {
                control.set(FxSettings::default());
            }
            last = (0..960).map(|i| ((i / 2) as f32 * 0.05).sin() * 0.3).collect();
            effects.process(&control, &mut last, 1.0);
        }
        assert!(last.iter().enumerate().all(|(i, x)| *x == ((i / 2) as f32 * 0.05).sin() * 0.3));
    }
    #[test]
    fn a_faster_song_keeps_its_pitch() {
        let control = FxControl::default();
        for (keep, wanted) in [(true, 440.0f32), (false, 660.0)] {
            control.set(FxSettings { keep_pitch: keep, ..FxSettings::default() });
            let mut effects = Effects::new(RATE, 2);
            let mut out = Vec::new();
            for start in (0..2 * RATE as usize).step_by(480) {
                let mut block: Vec<f32> = (start..start + 480).flat_map(|i| sine(660.0)(i as f32 / RATE as f32)).collect();
                effects.process(&control, &mut block, 1.5);
                out.extend(block.chunks_exact(2).map(|f| [f[0], f[1]]));
            }
            let hit = strength(&out[RATE as usize / 2..], wanted);
            assert!(hit > 0.32, "{keep}: {hit}");
        }
    }

    #[test]
    fn loudness_lifts_quiet_parts_and_holds_the_loud_ones() {
        let set = FxSettings { loudness: Loudness { on: true, boost: 9.0, press: 0.5 }, ..FxSettings::default() };
        let quiet = play(set, 2.0, |t| [0.02 * (TAU * 300.0 * t).sin(); 2]);
        let lifted = loudness(&quiet[RATE as usize..], 0) / (0.02 / SQRT_2);
        assert!(lifted > 2.8, "{lifted}");
        let loud = play(set, 2.0, |t| [0.95 * (TAU * 300.0 * t).sin(); 2]);
        assert!(loud.iter().all(|f| f[0].abs() <= 0.951));
    }

    #[test]
    fn spatial_sends_each_side_to_the_other_ear_later_or_softer() {
        for speakers in [false, true] {
            let set = FxSettings { spatial: Spatial { on: true, speakers, ..Spatial::default() }, ..FxSettings::default() };
            let out = play(set, 1.0, |t| [0.4 * (TAU * 300.0 * t).sin(), 0.0]);
            let (l, r) = (loudness(&out[RATE as usize / 2..], 0), loudness(&out[RATE as usize / 2..], 1));
            assert!(l > r && r > l * 0.2, "{speakers}: {l} {r}");
        }
    }

    #[test]
    fn mono_gives_both_ears_the_same() {
        let set = FxSettings { spatial: Spatial { mono: true, ..Spatial::default() }, ..FxSettings::default() };
        let out = play(set, 1.0, |t| [0.4 * (TAU * 300.0 * t).sin(), 0.2 * (TAU * 500.0 * t).sin()]);
        assert!(out[RATE as usize / 2..].iter().all(|f| (f[0] - f[1]).abs() < 1e-6));
    }

    #[test]
    fn without_the_dry_signal_only_the_room_is_left() {
        let reverb = Reverb { on: true, mix: 1.0, dry: 0.0, wet: 0.0, ..Reverb::default() };
        let out = play(FxSettings { reverb, ..FxSettings::default() }, 1.0, sine(440.0));
        assert!(loudness(&out[RATE as usize / 2..], 0) < 1e-4);
    }
}
