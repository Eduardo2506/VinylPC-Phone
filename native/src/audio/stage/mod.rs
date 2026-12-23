pub(crate) mod dsp;
mod hearing;
mod splitter;
mod tail;

use dsp::{one_pole, Ring, SOUND};
use hearing::Hearing;
use splitter::{Splitter, BANDS};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use tail::Tail;

pub const KINDS: usize = 6;
pub const COPIES: usize = 4;
const AMBIENCE: usize = 4;
const SUB: usize = 5;
const WALLS: usize = 6;
const BLOCK: usize = 128;
const FAR: f32 = 2.0;
const SUB_FAR: f32 = 3.0;
const HEAD_SECONDS: f32 = 0.00066;
const ECHO: f32 = 0.7;
const SEND: f32 = 0.35;
const TAIL: f32 = 0.55;
const ONE_SIDE: f32 = std::f32::consts::FRAC_1_SQRT_2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thing {
    pub at: [f32; 3],
    pub gain: f32,
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageSound {
    pub on: bool,
    pub speakers: bool,
    pub room: [f32; 3],
    pub absorb: f32,
    pub damp: f32,
    pub amount: f32,
    pub listener: [f32; 3],
    pub yaw: f32,
    pub master: f32,
    pub things: [[Thing; COPIES]; KINDS],
}

impl Default for StageSound {
    fn default() -> Self {
        Self {
            on: false,
            speakers: false,
            room: [4.0, 5.0, 2.7],
            absorb: 0.22,
            damp: 0.45,
            amount: 0.35,
            listener: [0.0; 3],
            yaw: 0.0,
            master: 1.0,
            things: [[Thing::default(); COPIES]; KINDS],
        }
    }
}

#[derive(Default)]
pub struct StageControl {
    version: AtomicU32,
    set: Mutex<StageSound>,
    ready: Mutex<Option<Box<Engine>>>,
    rate: AtomicU32,
    asked: AtomicU32,
    levels: [AtomicU32; KINDS],
}

impl StageControl {
    pub fn set(&self, sound: StageSound) {
        if let Ok(mut now) = self.set.lock() {
            if *now != sound {
                *now = sound;
                self.version.fetch_add(1, Ordering::Release);
            }
        }
    }

    pub fn opened(&self, rate: u32) {
        self.rate.store(rate, Ordering::Release);
    }

    pub fn wants_engine(&self) -> Option<u32> {
        let rate = self.rate.load(Ordering::Acquire);
        let on = self.set.lock().is_ok_and(|s| s.on);
        (on && rate != 0 && self.asked.swap(rate, Ordering::AcqRel) != rate).then_some(rate)
    }

    pub fn deliver(&self, engine: Box<Engine>) {
        if let Ok(mut ready) = self.ready.lock() {
            *ready = Some(engine);
        }
    }

    pub fn levels(&self) -> [f32; KINDS] {
        std::array::from_fn(|i| f32::from_bits(self.levels[i].load(Ordering::Relaxed)))
    }
}

#[derive(Default)]
pub struct Stage {
    seen: u32,
    set: StageSound,
    engine: Option<Box<Engine>>,
    playing: bool,
}

impl Stage {
    pub fn on(&self) -> bool {
        self.set.on
    }

    pub fn active(&self) -> bool {
        self.playing
    }

    pub fn clear(&mut self) {
        if let Some(engine) = &mut self.engine {
            engine.clear();
        }
    }

    pub fn run(&mut self, control: &StageControl, rate: u32, sound: &mut [f32], channels: usize) {
        let version = control.version.load(Ordering::Acquire);
        if version != self.seen {
            if let Ok(set) = control.set.try_lock() {
                (self.set, self.seen) = (*set, version);
            }
        }
        if channels < 2 {
            return;
        }
        if self.engine.is_none() && self.set.on {
            if let Ok(mut ready) = control.ready.try_lock() {
                self.engine = ready.take_if(|e| e.rate == rate);
            }
        }
        let Some(engine) = &mut self.engine else { return };
        self.playing = engine.process(&self.set, sound, channels);
        if self.playing {
            for (shared, level) in control.levels.iter().zip(engine.levels()) {
                shared.store(level.to_bits(), Ordering::Relaxed);
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Slide {
    now: f32,
    step: f32,
}

impl Slide {
    fn toward(&mut self, to: f32, frames: usize) {
        self.step = (to - self.now) / frames as f32;
    }

    fn next(&mut self) -> f32 {
        self.now += self.step;
        self.now
    }
}

#[derive(Clone, Copy, Default)]
struct Echo {
    delay: [Slide; 2],
    gain: [Slide; 2],
    soft: [f32; 2],
    held: [f32; 2],
}

#[derive(Clone, Copy, Default)]
struct Voice {
    dir: Option<usize>,
    old: usize,
    turned: f32,
    gain: [Slide; 2],
    air: f32,
    held: [f32; 2],
    send: Slide,
    at: [f32; 3],
    placed: bool,
    heard: bool,
    echoes: [Echo; WALLS],
}

struct Band {
    line: Ring,
    past: Vec<f32>,
    past_at: usize,
    level: f32,
    peak: f32,
    copies: [Voice; COPIES],
}

#[derive(Clone, Copy, Default)]
struct Deep {
    at: [f32; 3],
    placed: bool,
    gain: [Slide; 2],
    delay: [f32; 2],
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Steady,
    Leaving,
    Coming,
}

struct Place<'a> {
    rate: f32,
    frames: usize,
    glide: f32,
    room: [f32; 3],
    listener: [f32; 4],
    set: &'a StageSound,
    hearing: Option<&'a Hearing>,
}

pub struct Engine {
    rate: u32,
    splitter: Splitter,
    hearing: Hearing,
    tail: Tail,
    bands: [Band; BANDS],
    deeps: [Deep; COPIES],
    deep_line: Ring,
    deep_level: f32,
    deep_peak: f32,
    room: [f32; 3],
    listener: [f32; 4],
    master: f32,
    tail_gain: f32,
    last_room: [f32; 5],
    placed: bool,
    fresh: bool,
    wet: bool,
    speakers: bool,
    phase: Phase,
    fade: f32,
}

fn pans(side: f32) -> [f32; 2] {
    let pan = (2.0 * side).clamp(-1.0, 1.0);
    [(1.0 - pan).min(1.0), (1.0 + pan).min(1.0)]
}

impl Place<'_> {
    fn from_head(&self, at: [f32; 3]) -> ([f32; 3], f32) {
        let [x, y, z] = std::array::from_fn(|i| at[i] - self.listener[i]);
        let (sin, cos) = self.listener[3].to_radians().sin_cos();
        let (hx, hz) = (x * cos - z * sin, x * sin + z * cos);
        let far = (hx * hx + y * y + hz * hz).sqrt().max(0.2);
        ([hx / far, y / far, hz / far], far)
    }

    fn voice(&self, v: &mut Voice, longest: f32, one_side: bool, to: [f32; 3], gain: f32) {
        if gain <= 0.0 && !v.placed {
            v.heard = false;
            return;
        }
        let fresh = !v.placed;
        if fresh {
            *v = Voice { at: to, turned: 1.0, ..Voice::default() };
        }
        for i in 0..3 {
            v.at[i] += (to[i] - v.at[i]) * self.glide;
        }
        let (toward, distance) = self.from_head(v.at);
        let near = (FAR / distance).clamp(0.06, 2.5);
        let direct = if let Some(hearing) = self.hearing {
            let dir = hearing.nearest(toward);
            match v.dir {
                None => v.dir = Some(dir),
                Some(old) if old != dir && v.turned >= 1.0 => (v.old, v.dir, v.turned) = (old, Some(dir), 0.0),
                _ => {}
            }
            [gain * near * if one_side { ONE_SIDE } else { 1.0 }; 2]
        } else {
            let behind = if toward[2] < 0.0 { 1.0 + 0.3 * toward[2] } else { 1.0 };
            pans(toward[0]).map(|p| p * gain * near * behind)
        };
        v.air = one_pole(self.rate, 22_000.0 / (1.0 + (distance - FAR).max(0.0) / 10.0));

        let reflect = (1.0 - self.set.absorb).max(0.0).sqrt();
        let cut = 16_000.0 - 12_500.0 * self.set.damp;
        let [w, h, d] = [self.room[0], self.room[2], self.room[1]];
        let [x, y, z] = v.at;
        let mirrors = [[w - x, y, z], [-w - x, y, z], [x, -y, z], [x, 2.0 * h - y, z], [x, y, d - z], [x, y, -d - z]];
        for (echo, mirror) in v.echoes.iter_mut().zip(mirrors) {
            let (from, far) = self.from_head(mirror);
            let late = ((far - distance) / SOUND * self.rate).clamp(0.0, longest);
            let loud = reflect * (FAR / far).min(1.5) * gain * self.set.amount * ECHO;
            let (mut delays, mut gains, mut cuts) = ([late; 2], [loud; 2], [cut; 2]);
            if self.hearing.is_some() {
                let side = from[0].abs();
                let shaded = if from[0] >= 0.0 { 0 } else { 1 };
                delays[shaded] = (late + HEAD_SECONDS * self.rate * side).min(longest);
                gains[shaded] *= 1.0 - 0.45 * side;
                cuts[shaded] *= 1.0 - 0.6 * side;
            } else {
                gains = pans(from[0]).map(|p| p * loud);
            }
            for ear in 0..2 {
                echo.soft[ear] = one_pole(self.rate, cuts[ear]);
                if fresh {
                    echo.delay[ear].now = delays[ear];
                }
                echo.delay[ear].toward(delays[ear], self.frames);
                echo.gain[ear].toward(gains[ear], self.frames);
            }
        }
        for ear in 0..2 {
            v.gain[ear].toward(direct[ear], self.frames);
        }
        v.send.toward(gain * near * self.set.amount * SEND, self.frames);
        v.heard = gain > 0.0 || v.gain.iter().any(|g| g.now > 1e-5);
        v.placed = v.heard;
    }

    fn deep(&self, s: &mut Deep, to: [f32; 3], gain: f32) {
        if gain <= 0.0 && !s.placed {
            return;
        }
        if !s.placed {
            *s = Deep { at: to, ..Deep::default() };
        }
        for i in 0..3 {
            s.at[i] += (to[i] - s.at[i]) * self.glide;
        }
        let (toward, distance) = self.from_head(s.at);
        let near = (SUB_FAR / distance).clamp(0.1, 2.0);
        let mut gains = [gain * near; 2];
        s.delay = [0.0; 2];
        if self.hearing.is_some() {
            let side = toward[0].abs();
            let shaded = if toward[0] >= 0.0 { 0 } else { 1 };
            gains[shaded] *= 1.0 - 0.25 * side;
            s.delay[shaded] = HEAD_SECONDS * self.rate * side;
        } else {
            gains = pans(toward[0] * 0.6).map(|p| p * gain * near);
        }
        for ear in 0..2 {
            s.gain[ear].toward(gains[ear], self.frames);
        }
        s.placed = gain > 0.0 || s.gain.iter().any(|g| g.now > 1e-5);
    }
}

impl Engine {
    pub fn new(rate: u32) -> Self {
        let hearing = Hearing::new(rate);
        let taps = hearing.taps;
        let hz = rate as f32;
        let band = |_| Band {
            line: Ring::new((0.35 * hz) as usize),
            past: vec![0.0; taps * 2 + 1],
            past_at: 0,
            level: 0.0,
            peak: 0.0,
            copies: [Voice::default(); COPIES],
        };
        Self {
            rate,
            splitter: Splitter::new(rate),
            hearing,
            tail: Tail::new(hz),
            bands: std::array::from_fn(band),
            deeps: [Deep::default(); COPIES],
            deep_line: Ring::new((0.01 * hz) as usize + 64),
            deep_level: 0.0,
            deep_peak: 0.0,
            room: [4.0, 5.0, 2.7],
            listener: [0.0; 4],
            master: 1.0,
            tail_gain: 0.0,
            last_room: [0.0; 5],
            placed: false,
            fresh: false,
            wet: false,
            speakers: false,
            phase: Phase::Steady,
            fade: 1.0,
        }
    }

    pub fn process(&mut self, set: &StageSound, sound: &mut [f32], channels: usize) -> bool {
        if !set.on && !self.wet && self.phase == Phase::Steady {
            self.fresh = false;
            return false;
        }
        for block in sound.chunks_mut(BLOCK * channels) {
            self.block(set, block, channels);
        }
        true
    }

    fn block(&mut self, set: &StageSound, sound: &mut [f32], channels: usize) {
        if self.fresh {
            self.fresh = false;
            (self.wet, self.speakers) = (set.on, set.speakers);
        } else if self.phase == Phase::Steady && (set.on != self.wet || set.speakers != self.speakers) {
            self.phase = Phase::Leaving;
        }
        if self.wet {
            self.render(set, sound, channels);
        }
        if self.phase == Phase::Steady {
            return;
        }
        let step = 1.0 / (0.012 * self.rate as f32);
        for frame in sound.chunks_exact_mut(channels) {
            self.fade = if self.phase == Phase::Leaving { (self.fade - step).max(0.0) } else { (self.fade + step).min(1.0) };
            frame[0] *= self.fade;
            frame[1] *= self.fade;
        }
        if self.phase == Phase::Leaving && self.fade <= 0.0 {
            if set.on && !self.wet {
                self.reset();
            }
            (self.wet, self.speakers, self.phase) = (set.on, set.speakers, Phase::Coming);
        } else if self.phase == Phase::Coming && self.fade >= 1.0 {
            self.phase = Phase::Steady;
        }
    }

    fn render(&mut self, set: &StageSound, sound: &mut [f32], channels: usize) {
        self.place(set, sound.len() / channels);
        let both = !self.speakers;
        let taps = self.hearing.taps;
        for frame in sound.chunks_exact_mut(channels) {
            let (bands, deep) = self.splitter.push([frame[0], frame[1]]);
            let mut out = [0.0f32; 2];
            let mut send = 0.0;
            for (band, x) in self.bands.iter_mut().zip(bands) {
                band.line.push(x);
                band.past[band.past_at] = x;
                band.past[band.past_at + taps] = x;
                let past = &band.past[band.past_at + 1..band.past_at + 1 + taps];
                band.past_at = (band.past_at + 1) % taps;
                band.peak = band.peak.max(x.abs());
                for v in band.copies.iter_mut().filter(|v| v.heard) {
                    let mut ears = [x; 2];
                    if let Some(dir) = v.dir.filter(|_| both) {
                        ears = self.hearing.hear(dir, past);
                        if v.turned < 1.0 {
                            let old = self.hearing.hear(v.old, past);
                            ears = [0, 1].map(|i| old[i] + (ears[i] - old[i]) * v.turned);
                            v.turned = (v.turned + 1.0 / BLOCK as f32).min(1.0);
                        }
                    }
                    for ear in 0..2 {
                        v.held[ear] += (ears[ear] * v.gain[ear].next() - v.held[ear]) * v.air;
                        out[ear] += v.held[ear];
                    }
                    for echo in v.echoes.iter_mut() {
                        for ear in 0..2 {
                            let heard = band.line.read(echo.delay[ear].next()) * echo.gain[ear].next();
                            echo.held[ear] += (heard - echo.held[ear]) * echo.soft[ear];
                            out[ear] += echo.held[ear];
                        }
                    }
                    send += x * v.send.next();
                }
            }
            self.deep_line.push(deep);
            self.deep_peak = self.deep_peak.max(deep.abs());
            for s in self.deeps.iter_mut().filter(|s| s.placed) {
                for ear in 0..2 {
                    out[ear] += self.deep_line.read(s.delay[ear]) * s.gain[ear].next();
                }
            }
            let tail = self.tail.run(send);
            for ear in 0..2 {
                frame[ear] = (out[ear] + tail[ear] * self.tail_gain) * self.master;
            }
        }
    }

    fn place(&mut self, set: &StageSound, frames: usize) {
        let rate = self.rate as f32;
        let glide = 1.0 - (-(frames as f32) / (0.06 * rate)).exp();
        let room = set.room.map(|x| x.max(1.0));
        if !self.placed {
            self.room = room;
            self.listener = [set.listener[0], set.listener[1], set.listener[2], set.yaw];
            self.master = set.master;
            self.placed = true;
        }
        for i in 0..3 {
            self.room[i] += (room[i] - self.room[i]) * glide;
            self.listener[i] += (set.listener[i] - self.listener[i]) * glide;
        }
        self.listener[3] += ((set.yaw - self.listener[3] + 180.0).rem_euclid(360.0) - 180.0) * glide;
        self.master += (set.master - self.master) * glide;
        self.tail_gain += (set.amount * TAIL - self.tail_gain) * glide;
        let shape = [self.room[0], self.room[1], self.room[2], set.absorb, set.damp];
        if shape.iter().zip(self.last_room).any(|(a, b)| (a - b).abs() > 0.01) {
            self.tail.set_room(self.room, set.absorb, set.damp);
            self.last_room = shape;
        }
        self.tail.step(frames);

        let hearing = (!self.speakers).then_some(&self.hearing);
        let place = Place { rate, frames, glide, room: self.room, listener: self.listener, set, hearing };
        let half = self.room[0] / 2.0;
        for (b, band) in self.bands.iter_mut().enumerate() {
            let longest = (band.line.len() - 8) as f32;
            for (voice, thing) in band.copies.iter_mut().zip(&set.things[b.min(AMBIENCE)]) {
                let mut to = thing.at;
                if b >= AMBIENCE {
                    let spread = thing.width * (self.room[0] * 0.35).min(3.0);
                    to[0] = (to[0] + if b == AMBIENCE { -spread } else { spread }).clamp(-half, half);
                }
                place.voice(voice, longest, b > 1, to, thing.gain);
            }
            band.level = band.peak.max(band.level * 0.93);
            band.peak = 0.0;
        }
        for (deep, thing) in self.deeps.iter_mut().zip(&set.things[SUB]) {
            place.deep(deep, thing.at, thing.gain);
        }
        self.deep_level = self.deep_peak.max(self.deep_level * 0.93);
        self.deep_peak = 0.0;
    }

    fn levels(&self) -> [f32; KINDS] {
        let band = |i: usize| self.bands[i].level.min(1.0);
        [band(0), band(1), band(2), band(3), band(4).max(band(5)), self.deep_level.min(1.0)]
    }

    fn reset(&mut self) {
        self.splitter.clear();
        for band in &mut self.bands {
            band.line.clear();
            band.past.fill(0.0);
            band.past_at = 0;
            band.copies = [Voice::default(); COPIES];
        }
        self.deeps = [Deep::default(); COPIES];
        self.deep_line.clear();
        self.tail.clear();
        self.placed = false;
    }

    pub fn clear(&mut self) {
        self.fresh = true;
        (self.wet, self.phase, self.fade) = (false, Phase::Steady, 1.0);
        self.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn only(kind: usize, at: [f32; 3]) -> StageSound {
        let mut set = StageSound { on: true, amount: 0.0, ..StageSound::default() };
        set.things[kind][0] = Thing { at, gain: 1.0, width: 0.0 };
        set
    }

    fn play(set: &StageSound, seconds: f32, song: impl Fn(f32) -> [f32; 2]) -> Vec<[f32; 2]> {
        let mut engine = Engine::new(RATE);
        engine.clear();
        let mut sound: Vec<f32> = (0..(RATE as f32 * seconds) as usize).flat_map(|i| song(i as f32 / RATE as f32)).collect();
        for block in sound.chunks_mut(960) {
            engine.process(set, block, 2);
        }
        sound.chunks_exact(2).map(|f| [f[0], f[1]]).collect()
    }

    fn loud(sound: &[[f32; 2]]) -> [f32; 2] {
        let late = &sound[sound.len() / 2..];
        [0, 1].map(|ear| (late.iter().map(|f| f[ear] * f[ear]).sum::<f32>() / late.len() as f32).sqrt())
    }

    fn tone(hz: f32) -> f32 {
        (std::f32::consts::TAU * hz).sin() * 0.3
    }

    #[test]
    fn the_parts_add_up_to_the_song() {
        let mut splitter = Splitter::new(RATE);
        let song = |i: usize| {
            let t = i as f32 / RATE as f32;
            [tone(440.0 * t) + tone(900.0 * t) * 0.5, tone(440.0 * t) + tone(1300.0 * t) * 0.4]
        };
        let mut high = [[dsp::Biquad::new(RATE as f32, 90.0, false); 2]; 2];
        let mut clean = Vec::new();
        let mut wrong = 0.0f32;
        for i in 0..24_000 {
            let now = song(i);
            clean.push([0, 1].map(|s| high[s].iter_mut().fold(now[s], |x, f| f.run(x))));
            let (b, _) = splitter.push(now);
            if i > 12_000 {
                let back = [b[0] + b[1] + b[2] + b[4], b[0] + b[1] + b[3] + b[5]];
                let was = clean[i - 1024];
                wrong = wrong.max((back[0] - was[0]).abs()).max((back[1] - was[1]).abs());
            }
        }
        assert!(wrong < 0.002, "{wrong}");
    }

    #[test]
    fn a_voice_is_heard_from_where_it_stands() {
        let song = |t: f32| [tone(1500.0 * t); 2];
        let left = loud(&play(&only(0, [-2.0, 0.0, 0.0]), 0.6, song));
        let right = loud(&play(&only(0, [2.0, 0.0, 0.0]), 0.6, song));
        let ahead = loud(&play(&only(0, [0.0, 0.0, 2.0]), 0.6, song));
        assert!(left[0] > left[1] * 1.6 && right[1] > right[0] * 1.6, "{left:?} {right:?}");
        assert!((ahead[0] / ahead[1] - 1.0).abs() < 0.15 && ahead[0] > 0.05, "{ahead:?}");
    }

    #[test]
    fn farther_is_quieter_and_turning_swaps_the_ears() {
        let song = |t: f32| [tone(1500.0 * t); 2];
        let near = loud(&play(&only(0, [0.0, 0.0, 2.0]), 0.6, song));
        let far = loud(&play(&only(0, [0.0, 0.0, 8.0]), 0.6, song));
        assert!(far[0] < near[0] * 0.4, "{near:?} {far:?}");
        let turned = loud(&play(&StageSound { yaw: 90.0, ..only(0, [0.0, 0.0, 2.0]) }, 0.6, song));
        assert!(turned[0] > turned[1] * 1.6, "{turned:?}");
    }

    #[test]
    fn the_whole_room_is_fast_and_stays_in_bounds() {
        let mut set = StageSound { on: true, amount: 0.7, ..StageSound::default() };
        let spots = [[0.0, 1.0, 1.0], [0.0, 1.0, 1.4], [-1.2, 1.0, 1.0], [1.2, 1.0, 1.0], [0.0, 2.0, -1.7], [0.0, 0.1, 1.3]];
        for (thing, at) in set.things.iter_mut().zip(spots) {
            thing[0] = Thing { at, gain: 1.0, width: 0.6 };
        }
        let start = std::time::Instant::now();
        let mut engine = Engine::new(RATE);
        println!("engine ready in {:?}", start.elapsed());
        let start = std::time::Instant::now();
        let mut sound: Vec<f32> = (0..RATE * 5).flat_map(|i| [tone(110.0 * i as f32 / 48e3), tone(700.0 * i as f32 / 48e3)]).collect();
        sound.chunks_mut(960).for_each(|b| {
            engine.process(&set, b, 2);
        });
        println!("5 s of sound in {:?}", start.elapsed());
        assert!(start.elapsed().as_secs_f32() < 2.5);
        assert!(sound.iter().all(|x| x.is_finite() && x.abs() < 4.0) && engine.levels()[0].is_finite());
    }

    #[test]
    fn leaving_the_room_gives_the_song_back() {
        let mut engine = Engine::new(RATE);
        let set = only(0, [0.0, 0.0, 2.0]);
        let mut last = Vec::new();
        for round in 0..120 {
            last = (0..960).map(|i| (i as f32 * 0.03).sin() * 0.3).collect();
            engine.process(&StageSound { on: round < 60, ..set }, &mut last, 2);
        }
        assert!(last.iter().enumerate().all(|(i, x)| *x == (i as f32 * 0.03).sin() * 0.3));
    }
}
