use std::f32::consts::{FRAC_PI_2, PI};

pub const OPEN: f32 = 20_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deck {
    Live,
    Loop { beats: f32, from: f32 },
    Spin { share: f32, beats: f32 },
    Stop { share: f32, beats: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub gain: f32,
    pub low_cut: f32,
    pub high_cut: f32,
    pub q: f32,
    pub low: f32,
    pub mid: f32,
    pub bass_cut: f32,
    pub echo: f32,
    pub echo_beats: f32,
    pub echo_back: f32,
    pub echo_tone: f32,
    pub room: f32,
    pub pan: f32,
    pub width: f32,
    pub noise: f32,
    pub noise_hz: f32,
    pub deck: Deck,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            gain: 1.0,
            low_cut: 0.0,
            high_cut: OPEN,
            q: 0.707,
            low: 1.0,
            mid: 1.0,
            bass_cut: 0.0,
            echo: 0.0,
            echo_beats: 0.75,
            echo_back: 0.45,
            echo_tone: 0.6,
            room: 0.0,
            pan: 0.0,
            width: 1.0,
            noise: 0.0,
            noise_hz: 1000.0,
            deck: Deck::Live,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Everyday,
    Lift,
    Fall,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Style {
    Silk,
    BassSwap,
    Filter,
    HighPass,
    Echo,
    Backspin,
    TapeStop,
    PowerDown,
    LoopRoll,
    Riser,
    Downlifter,
    Handoff,
    DropCut,
    Harmonic,
    Thunder,
    FarAway,
    Dampen,
}

pub const STYLES: [(Style, &str, &str); 17] = [
    (Style::Silk, "silk", "Silk blend"),
    (Style::BassSwap, "bass", "Bass swap"),
    (Style::Filter, "filter", "Filter sweep"),
    (Style::Harmonic, "harmonic", "Harmonic glide"),
    (Style::Echo, "echo", "Echo out"),
    (Style::FarAway, "far", "Far away"),
    (Style::Dampen, "dampen", "Behind the wall"),
    (Style::Handoff, "handoff", "Vocal handoff"),
    (Style::DropCut, "drop", "Drop cut"),
    (Style::HighPass, "lift", "High-pass lift"),
    (Style::LoopRoll, "loop", "Loop roll"),
    (Style::Riser, "riser", "Riser"),
    (Style::Thunder, "thunder", "Thunder drop"),
    (Style::Backspin, "backspin", "Backspin"),
    (Style::TapeStop, "tape", "Tape stop"),
    (Style::PowerDown, "power", "Power down"),
    (Style::Downlifter, "down", "Downlifter"),
];

impl Style {
    pub fn parse(name: &str) -> Option<Self> {
        STYLES.iter().find(|s| s.1 == name).map(|s| s.0)
    }

    pub fn needs_match(self) -> bool {
        matches!(self, Self::BassSwap | Self::DropCut | Self::Harmonic)
    }

    pub fn at_end(self) -> bool {
        use Style::*;
        matches!(self, HighPass | Echo | Backspin | TapeStop | PowerDown | LoopRoll | Riser | Handoff | DropCut | Thunder)
    }

    pub fn lengths(self) -> &'static [u32] {
        use Style::*;
        match self {
            BassSwap => &[8, 16, 32],
            Harmonic | Riser => &[16, 32],
            Echo | Backspin | TapeStop | Handoff => &[4, 8],
            PowerDown => &[8],
            _ => &[8, 16],
        }
    }

    pub fn tail(self) -> f32 {
        use Style::*;
        match self {
            Echo | Thunder => 12.0,
            PowerDown | Downlifter | Handoff | FarAway => 8.0,
            Dampen => 6.0,
            Riser => 4.0,
            _ => 0.0,
        }
    }

    pub fn used(self) -> Use {
        use Style::*;
        match self {
            HighPass | Backspin | LoopRoll | Riser | Thunder => Use::Lift,
            TapeStop | PowerDown | Downlifter => Use::Fall,
            _ => Use::Everyday,
        }
    }

    pub fn swap_at(self, length: u32) -> u32 {
        if self.at_end() { length } else { length - (length / 2).min(8) }
    }

    pub fn blends(self) -> bool {
        !self.at_end() && self != Self::FarAway && self != Self::Dampen
    }

    pub fn leaving(self, beat: f32, length: f32, swap: f32, quick: bool) -> Shape {
        use Style::*;
        let p = (beat / length).clamp(0.0, 1.0);
        let mut s = Shape::default();
        let last = |beats: f32| ramp(beat, length - beats, length);
        let feed = cut_at(beat, length + 0.01);
        match self {
            Silk => {
                s.gain = if beat <= swap { 1.0 } else { fade_out(ramp(beat, swap, length)) };
                s.high_cut = sweep(ramp(beat, swap, length).powf(0.8), OPEN, 1600.0);
            }
            BassSwap => {
                s.gain = if beat <= swap { 1.0 } else { fade_out(ramp(beat, swap, length)) };
                s.high_cut = sweep(ramp(p, 0.3, 1.0), OPEN, 2200.0);
            }
            Filter => {
                s.high_cut = sweep(p.powf(0.6), OPEN, 300.0);
                s.q = 0.707 + 0.15 * (PI * p).sin();
                s.gain = fade_out(ramp(p, 0.6, 1.0));
            }
            HighPass => {
                s.low_cut = sweep(p.powf(1.4), 20.0, 1900.0);
                s.q = 0.9;
                s.room = 0.25 * p;
                s.gain = cut_at(beat, length);
            }
            Echo => {
                s.echo_beats = 1.0;
                s.echo = ramp(beat, length - 1.0, length - 0.05) * feed;
                s.echo_tone = 0.55;
                s.high_cut = sweep(last(1.0), OPEN, 9000.0);
                s.gain = cut_at(beat, length);
            }
            Backspin => {
                let beats = if quick { 1.5 } else { 2.0 };
                if last(beats) > 0.0 {
                    s.deck = Deck::Spin { share: last(beats), beats };
                }
                s.high_cut = sweep(last(beats), OPEN, 2400.0);
                s.gain = cut_at(beat, length);
            }
            TapeStop => {
                let beats = if quick { 3.0 } else { 2.0 };
                if last(beats) > 0.0 {
                    s.deck = Deck::Stop { share: last(beats), beats };
                }
                s.high_cut = sweep(last(beats), OPEN, 1600.0);
                s.gain = cut_at(beat, length);
            }
            PowerDown => {
                let t = last(4.0);
                if t > 0.0 {
                    s.deck = Deck::Stop { share: t, beats: 4.0 };
                }
                s.high_cut = sweep(t, OPEN, 900.0);
                s.room = 0.5 * t * feed;
                s.gain = cut_at(beat, length);
            }
            LoopRoll => {
                let start = length - 4.0;
                if beat >= start {
                    let step = (beat - start).floor().min(3.0);
                    s.deck = Deck::Loop { beats: 0.5f32.powf(step), from: start + step };
                }
                s.low_cut = sweep(ramp(beat, start - 4.0, length), 20.0, 1300.0);
                s.gain = cut_at(beat, length);
            }
            Riser => {
                s.noise = 0.3 * ramp(p, 0.2, 1.0).powf(1.6) * cut_at(beat, length);
                s.noise_hz = sweep(ramp(p, 0.2, 1.0), 350.0, 9000.0);
                s.low_cut = sweep(ramp(p, 0.3, 1.0), 20.0, 850.0);
                s.room = 0.35 * ramp(p, 0.4, 1.0) * feed;
                s.gain = cut_at(beat, length);
            }
            Downlifter => {
                s.noise = 0.22 * (1.0 - ramp(p, 0.05, 0.6)) * ramp(p, 0.0, 0.05);
                s.noise_hz = sweep(ramp(p, 0.0, 0.6), 7000.0, 280.0);
                s.high_cut = sweep(ramp(p, 0.0, 0.8), OPEN, 600.0);
                s.room = 0.45 * ramp(p, 0.1, 0.7);
                s.gain = fade_out(ramp(p, 0.2, 1.0));
            }
            Handoff => {
                s.room = 0.7 * last(1.0) * cut_at(beat, length + 1.0);
                s.gain = cut_at(beat, length + 0.5);
                s.high_cut = sweep(ramp(beat, length - 1.0, length + 0.5), OPEN, 3000.0);
            }
            DropCut => {
                s.low_cut = sweep(last(2.0), 20.0, 650.0);
                s.gain = cut_at(beat, length);
            }
            Harmonic => {
                s.mid = 1.0 - 0.4 * ramp(p, 0.3, 0.7);
                s.high_cut = sweep(ramp(p, 0.4, 1.0), OPEN, 8000.0);
                s.gain = if beat <= swap { 1.0 } else { fade_out(ramp(beat, swap, length)) };
            }
            Thunder => {
                s.low = 1.0 - ramp(beat, length - 2.0, length - 1.0);
                s.echo = 0.7 * ramp(beat, length - 2.0, length - 0.5) * feed;
                s.echo_back = 0.55;
                s.room = 0.45 * last(2.0) * feed;
                s.gain = cut_at(beat, length);
            }
            FarAway => {
                recede(&mut s, soft(ramp(p, 0.0, 0.8)), if quick { 1.0 } else { -1.0 }, 1.0);
                s.gain *= fade_out(ramp(p, 0.55, 1.0));
            }
            Dampen => {
                recede(&mut s, 0.85 * soft(ramp(p, 0.0, 0.35)), 0.0, 0.6);
                s.gain *= fade_out(ramp(p, 0.4, 1.0));
            }
        }
        if !self.at_end() {
            s.bass_cut = ramp(beat, swap - 0.5, swap);
        }
        let fed = cut_at(beat, length + 1.0);
        s.echo *= fed;
        s.room *= fed;
        s.noise *= fed;
        s
    }

    pub fn coming(self, beat: f32, length: f32, swap: f32) -> Shape {
        use Style::*;
        let p = (beat / length).clamp(0.0, 1.0);
        let share = (swap / length).clamp(0.1, 1.0);
        let mut s = Shape::default();
        if beat < 0.0 {
            s.gain = 0.0;
            return s;
        }
        let open = |beats: f32, from: f32| sweep(ramp(beat, length, length + beats), from, 0.0);
        match self {
            Silk => (s.gain, s.low_cut) = (fade_in(ramp(beat, 0.0, swap)), airy(p, 900.0, 0.8 * share)),
            BassSwap => (s.gain, s.low_cut) = (fade_in(ramp(beat, 0.0, swap)), airy(p, 520.0, 0.9 * share)),
            Filter => (s.gain, s.low_cut) = (fade_in(ramp(p, 0.0, 0.5)), airy(p, 1200.0, 0.6)),
            HighPass => s.gain = entry(beat, length, 0.25),
            Echo => (s.gain, s.low_cut) = (entry(beat, length, 0.5), open(2.0, 420.0)),
            Backspin | TapeStop => s.gain = entry(beat, length, 0.12),
            PowerDown => (s.gain, s.low_cut) = (entry(beat, length, 2.0), open(4.0, 650.0)),
            LoopRoll => s.gain = entry(beat, length, 0.06),
            Riser => (s.gain, s.low) = (entry(beat, length, 0.03), 1.0 + 0.18 * (1.0 - ramp(beat, length, length + 1.0))),
            Downlifter => (s.gain, s.high_cut) = (fade_in(ramp(p, 0.3, 1.0)), sweep(ramp(p, 0.3, 1.0), 1800.0, OPEN)),
            Handoff => (s.gain, s.low_cut) = (entry(beat, length, 1.0), open(2.0, 300.0)),
            DropCut => s.gain = entry(beat, length, 0.03),
            Harmonic => {
                s.mid = 0.5 + 0.5 * ramp(p, 0.3, 0.7);
                (s.gain, s.low_cut) = (fade_in(ramp(beat, 0.0, swap)), airy(p, 320.0, 0.8 * share));
            }
            Thunder => (s.gain, s.low) = (entry(beat, length, 0.03), 1.0 + 0.25 * (1.0 - ramp(beat, length, length + 1.0))),
            FarAway => (s.gain, s.low_cut) = (fade_in(ramp(p, 0.0, 0.3)), airy(p, 700.0, 0.5)),
            Dampen => (s.gain, s.low_cut) = (fade_in(ramp(p, 0.0, 0.3)), airy(p, 500.0, 0.4)),
        }
        if !self.at_end() {
            s.bass_cut = 1.0 - ramp(beat, swap - 0.5, swap);
        }
        s
    }
}

pub fn yield_voices(s: &mut Shape, leaving: bool, beat: f32, length: f32, swap: f32, amount: f32) {
    let a = amount.clamp(0.0, 1.0);
    let p = (beat / length).clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    if leaving {
        s.high_cut = s.high_cut.min(sweep(a * soft(ramp(p, 0.05, 0.5)), OPEN, 1600.0));
        s.gain *= 1.0 - 0.25 * a * soft(ramp(p, 0.1, 0.6));
        s.gain *= 1.0 - a * soft(ramp(beat, swap, swap + (length - swap) * 0.5));
    } else if beat >= 0.0 {
        let by = (swap / length).clamp(0.1, 1.0);
        s.low_cut = s.low_cut.max(sweep(ramp(p, by * (0.3 + 0.4 * a), by), 700.0 + 1700.0 * a, 0.0));
    }
}

fn recede(s: &mut Shape, distance: f32, side: f32, room: f32) {
    let d = distance.clamp(0.0, 1.0);
    if d <= 0.0 {
        return;
    }
    s.gain *= 10f32.powf(-12.0 * d.powf(1.25) / 20.0);
    s.high_cut = s.high_cut.min(sweep(d.powf(0.85), OPEN, 950.0));
    s.q += (0.62 - s.q) * d;
    s.mid *= 1.0 - 0.4 * d;
    s.width *= 1.0 - 0.8 * d;
    s.pan = (s.pan + side * 0.6 * d).clamp(-1.0, 1.0);
    s.room = s.room.max(0.3 * room * d);
}

pub fn ramp(x: f32, a: f32, b: f32) -> f32 {
    if b <= a { f32::from(u8::from(x >= b)) } else { ((x - a) / (b - a)).clamp(0.0, 1.0) }
}

pub fn soft(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

fn fade_out(x: f32) -> f32 {
    (x.clamp(0.0, 1.0) * FRAC_PI_2).cos()
}

fn fade_in(x: f32) -> f32 {
    (x.clamp(0.0, 1.0) * FRAC_PI_2).sin()
}

fn cut_at(beat: f32, at: f32) -> f32 {
    1.0 - ramp(beat, at - 0.0625, at)
}

fn entry(beat: f32, at: f32, over: f32) -> f32 {
    fade_in(ramp(beat, at, at + over))
}

fn sweep(t: f32, from: f32, to: f32) -> f32 {
    if t <= 0.0 {
        return from;
    }
    if t >= 1.0 || (to <= 0.0 && t >= 0.98) {
        return to;
    }
    let (a, b) = (from.max(20.0), to.max(20.0));
    a * (b / a).powf(t)
}

fn airy(p: f32, top: f32, by: f32) -> f32 {
    let left = 1.0 - ramp(p, 0.0, by);
    if left <= 0.0 { 0.0 } else { 20.0 * (top / 20.0).powf(left.powf(0.35)) }
}

pub fn headroom(own: f32, other: f32) -> f32 {
    let power = own * own + other * other;
    if power > 1.0 { 1.0 / power.sqrt() } else { 1.0 }
}
