use super::{colour, dynamics, progenitor, space, tone};

pub trait Plugin: Send {
    fn update(&mut self, values: &[f32]);
    fn run(&mut self, l: &mut [f32], r: &mut [f32]);
    fn clear(&mut self);

    fn latency(&self) -> usize {
        0
    }

    fn reading(&self) -> f32 {
        0.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scale {
    Line,
    Log,
    Pick(&'static [&'static str]),
    Switch,
}

#[derive(Clone, Copy, Debug)]
pub struct Knob {
    pub name: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub usual: f32,
    pub scale: Scale,
}

impl Knob {
    pub fn fit(&self, value: f32) -> f32 {
        let v = if value.is_finite() { value.clamp(self.min, self.max) } else { self.usual };
        if matches!(self.scale, Scale::Pick(_) | Scale::Switch) { v.round() } else { v }
    }

    pub fn share(&self, value: f32) -> f32 {
        let t = if self.scale == Scale::Log { (value / self.min).ln() / (self.max / self.min).ln() } else { (value - self.min) / (self.max - self.min) };
        t.clamp(0.0, 1.0)
    }

    pub fn at(&self, share: f32) -> f32 {
        let t = share.clamp(0.0, 1.0);
        self.fit(if self.scale == Scale::Log { self.min * (t * (self.max / self.min).ln()).exp() } else { self.min + t * (self.max - self.min) })
    }

    pub fn words(&self, v: f32) -> String {
        let suffix = match self.unit {
            "" => String::new(),
            "%" | "°" | "×" | ":1" => self.unit.to_string(),
            unit => format!(" {unit}"),
        };
        if self.unit == "Hz" && v >= 1000.0 {
            return if v >= 10_000.0 { format!("{:.1} kHz", v / 1000.0) } else { format!("{:.2} kHz", v / 1000.0) };
        }
        if self.unit == "s" && v < 1.0 {
            return format!("{:.0} ms", v * 1000.0);
        }
        let span = self.max - self.min;
        let number = if span >= 100.0 || v.abs() >= 100.0 { format!("{v:.0}") } else if span >= 10.0 { format!("{v:.1}") } else { format!("{v:.2}") };
        let number = if number.trim_matches(['-', '0', '.']).is_empty() { number.replace('-', "") } else { number };
        number + &suffix
    }
}

const fn line(name: &'static str, unit: &'static str, min: f32, max: f32, usual: f32) -> Knob {
    Knob { name, unit, min, max, usual, scale: Scale::Line }
}

const fn log(name: &'static str, unit: &'static str, min: f32, max: f32, usual: f32) -> Knob {
    Knob { name, unit, min, max, usual, scale: Scale::Log }
}

const fn switch(name: &'static str) -> Knob {
    Knob { name, unit: "", min: 0.0, max: 1.0, usual: 0.0, scale: Scale::Switch }
}

const fn pick(name: &'static str, of: &'static [&'static str], usual: f32) -> Knob {
    Knob { name, unit: "", min: 0.0, max: of.len() as f32 - 1.0, usual, scale: Scale::Pick(of) }
}

pub type Preset = (&'static str, &'static [f32]);

pub struct Kind {
    pub key: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub about: &'static str,
    pub knobs: &'static [Knob],
    pub presets: &'static [Preset],
    pub reduction: Option<f32>,
    pub tail: bool,
    make: fn(f32) -> Box<dyn Plugin>,
}

impl Kind {
    pub fn find(key: &str) -> Option<&'static Self> {
        KINDS.iter().find(|k| k.key == key)
    }

    pub fn make(&self, rate: f32) -> Box<dyn Plugin> {
        let mut plugin = (self.make)(rate);
        plugin.update(&self.usual());
        plugin
    }

    pub fn usual(&self) -> Vec<f32> {
        self.knobs.iter().map(|k| k.usual).collect()
    }

    pub fn fit(&self, values: &[f32]) -> Vec<f32> {
        self.knobs.iter().enumerate().map(|(i, k)| values.get(i).map_or(k.usual, |v| k.fit(*v))).collect()
    }

    pub fn knob(&self, name: &str) -> Option<usize> {
        self.knobs.iter().position(|k| k.name == name)
    }
}

macro_rules! kind {
    ($key:literal, $name:literal, $group:literal, $about:literal, $make:expr, $knobs:expr) => {
        Kind { key: $key, name: $name, group: $group, about: $about, knobs: $knobs, presets: &[], reduction: None, tail: false, make: $make }
    };
}

pub const KINDS: &[Kind] = &[
    Kind {
        presets: space::PRESETS,
        tail: true,
        ..kind!("space", "Space", "Reverb", "A room whose bass, middle and treble each fade over their own time", |r| Box::new(space::Space::new(r)), &[
            line("Pre-delay", "ms", 0.0, 250.0, 20.0),
            log("Decay", "s", 0.2, 20.0, 2.2),
            line("Bass decay", "×", 0.3, 2.5, 1.2),
            line("Treble decay", "×", 0.1, 1.2, 0.55),
            log("Bass split", "Hz", 80.0, 800.0, 300.0),
            log("Treble split", "Hz", 1500.0, 12000.0, 4500.0),
            line("Size", "%", 0.0, 100.0, 55.0),
            line("Diffusion", "%", 0.0, 100.0, 75.0),
            line("Early", "%", 0.0, 100.0, 35.0),
            log("Drift rate", "Hz", 0.05, 4.0, 0.6),
            line("Drift", "%", 0.0, 100.0, 30.0),
            log("Low cut", "Hz", 20.0, 1000.0, 120.0),
            log("High cut", "Hz", 1000.0, 20000.0, 11000.0),
            line("Width", "%", 0.0, 200.0, 100.0),
            line("Duck", "%", 0.0, 100.0, 0.0),
            switch("Freeze"),
            line("Mix", "%", 0.0, 100.0, 30.0),
        ])
    },
    Kind {
        presets: progenitor::PRESETS,
        tail: true,
        ..kind!("progenitor", "Progenitor", "Reverb", "Progenitor 2, the dense hall from JamesDSP, with every knob open", |r| Box::new(progenitor::Hall::new(r)), &[
            pick("Oversample", &["1x", "2x"], 0.0),
            line("Early to tail", "%", 0.0, 100.0, 40.0),
            line("Early level", "dB", -70.0, 0.0, -9.0),
            line("Dry", "dB", -70.0, 6.0, -7.0),
            line("Early size", "", 0.5, 2.5, 1.6),
            line("Early width", "", -1.0, 1.0, 0.7),
            line("Width", "", 0.0, 1.0, 1.0),
            line("Wet", "dB", -70.0, 6.0, 0.0),
            line("Wander", "", 0.05, 0.6, 0.25),
            line("Bass boost", "", 0.0, 0.6, 0.15),
            log("Spin", "Hz", 0.1, 5.0, 0.7),
            log("Input cut", "Hz", 1000.0, 20000.0, 17000.0),
            log("Bass cut", "Hz", 50.0, 1500.0, 500.0),
            log("Damping", "Hz", 1000.0, 20000.0, 7000.0),
            log("Output cut", "Hz", 1000.0, 20000.0, 10000.0),
            log("Decay", "s", 0.1, 30.0, 3.2),
            line("Delay", "ms", -100.0, 100.0, 20.0),
        ])
    },
    kind!("eq", "Parametric EQ", "EQ & filter", "Low and high cut, two shelves and three bells", |r| Box::new(tone::Eq::new(r)), &[
        log("Low cut", "Hz", 10.0, 1000.0, 10.0),
        log("Low shelf", "Hz", 30.0, 500.0, 100.0),
        line("Low gain", "dB", -18.0, 18.0, 0.0),
        log("Bell 1", "Hz", 40.0, 2000.0, 250.0),
        line("Bell 1 gain", "dB", -18.0, 18.0, 0.0),
        log("Bell 1 Q", "", 0.2, 10.0, 1.0),
        log("Bell 2", "Hz", 150.0, 8000.0, 1000.0),
        line("Bell 2 gain", "dB", -18.0, 18.0, 0.0),
        log("Bell 2 Q", "", 0.2, 10.0, 1.0),
        log("Bell 3", "Hz", 600.0, 18000.0, 4000.0),
        line("Bell 3 gain", "dB", -18.0, 18.0, 0.0),
        log("Bell 3 Q", "", 0.2, 10.0, 1.0),
        log("High shelf", "Hz", 1500.0, 18000.0, 8000.0),
        line("High gain", "dB", -18.0, 18.0, 0.0),
        log("High cut", "Hz", 1000.0, 22000.0, 22000.0),
        line("Output", "dB", -18.0, 18.0, 0.0),
    ]),
    kind!("filter", "Filter", "EQ & filter", "A resonant low, high, band or notch filter that sweeps smoothly", |r| Box::new(tone::Filter::new(r)), &[
        pick("Type", &["Low pass", "High pass", "Band pass", "Notch"], 0.0),
        log("Cutoff", "Hz", 20.0, 20000.0, 2000.0),
        line("Resonance", "%", 0.0, 100.0, 20.0),
        pick("Slope", &["12 dB", "24 dB"], 0.0),
        line("Drive", "dB", 0.0, 24.0, 0.0),
        line("Mix", "%", 0.0, 100.0, 100.0),
    ]),
    Kind {
        reduction: Some(-24.0),
        ..kind!("compressor", "Compressor", "Dynamics", "Evens out the level, with a soft knee and a parallel mix", |r| Box::new(dynamics::Compressor::new(r)), &[
            line("Threshold", "dB", -60.0, 0.0, -18.0),
            log("Ratio", ":1", 1.0, 20.0, 3.0),
            line("Knee", "dB", 0.0, 24.0, 6.0),
            log("Attack", "ms", 0.1, 100.0, 10.0),
            log("Release", "ms", 10.0, 2000.0, 120.0),
            line("Makeup", "dB", 0.0, 24.0, 0.0),
            switch("Auto makeup"),
            pick("Detector", &["Peak", "RMS"], 1.0),
            line("Stereo link", "%", 0.0, 100.0, 100.0),
            log("Sidechain cut", "Hz", 20.0, 300.0, 20.0),
            line("Mix", "%", 0.0, 100.0, 100.0),
        ])
    },
    Kind {
        reduction: Some(-24.0),
        ..kind!("limiter", "Limiter", "Dynamics", "A brickwall that looks ahead, so no sample goes past the ceiling", |r| Box::new(dynamics::Limiter::new(r)), &[
            line("Input", "dB", 0.0, 24.0, 0.0),
            line("Ceiling", "dB", -12.0, 0.0, -1.0),
            log("Release", "ms", 1.0, 1000.0, 80.0),
        ])
    },
    Kind {
        reduction: Some(-80.0),
        ..kind!("gate", "Gate", "Dynamics", "Turns down whatever falls under the threshold", |r| Box::new(dynamics::Gate::new(r)), &[
            line("Threshold", "dB", -80.0, 0.0, -50.0),
            line("Range", "dB", -80.0, 0.0, -40.0),
            log("Attack", "ms", 0.1, 50.0, 1.0),
            line("Hold", "ms", 0.0, 500.0, 50.0),
            log("Release", "ms", 5.0, 2000.0, 150.0),
        ])
    },
    kind!("transient", "Transient shaper", "Dynamics", "Brings hits forward or tucks them in, and stretches or shortens their tail", |r| Box::new(dynamics::Transient::new(r)), &[
        line("Attack", "%", -100.0, 100.0, 0.0),
        line("Sustain", "%", -100.0, 100.0, 0.0),
        line("Output", "dB", -18.0, 18.0, 0.0),
    ]),
    kind!("saturation", "Saturation", "Colour", "Tape, tube or hard clipping, kept clean of aliasing", |r| Box::new(colour::Saturation::new(r)), &[
        line("Drive", "dB", 0.0, 36.0, 6.0),
        pick("Type", &["Tape", "Tube", "Clip"], 0.0),
        line("Tone", "", -100.0, 100.0, 0.0),
        line("Mix", "%", 0.0, 100.0, 100.0),
        line("Output", "dB", -18.0, 18.0, 0.0),
    ]),
    Kind {
        tail: true,
        ..kind!("delay", "Delay", "Echoes", "Echoes that darken as they repeat, with ping-pong and ducking", |r| Box::new(colour::Delay::new(r)), &[
            log("Delay time", "ms", 1.0, colour::LONGEST_MS, 350.0),
            line("Feedback", "%", 0.0, 95.0, 35.0),
            switch("Ping-pong"),
            log("Low cut", "Hz", 20.0, 2000.0, 150.0),
            log("High cut", "Hz", 1000.0, 20000.0, 6000.0),
            line("Wow", "%", 0.0, 100.0, 10.0),
            line("Duck", "%", 0.0, 100.0, 0.0),
            line("Mix", "%", 0.0, 100.0, 25.0),
        ])
    },
    kind!("chorus", "Chorus", "Echoes", "Chorus, flanger or vibrato from one moving delay per side", |r| Box::new(colour::Chorus::new(r)), &[
        pick("Mode", &["Chorus", "Flanger", "Vibrato"], 0.0),
        log("Speed", "Hz", 0.05, 10.0, 0.8),
        line("Depth", "%", 0.0, 100.0, 40.0),
        log("Delay", "ms", 0.5, 30.0, 12.0),
        line("Feedback", "%", -95.0, 95.0, 0.0),
        line("Stereo", "°", 0.0, 180.0, 90.0),
        line("Mix", "%", 0.0, 100.0, 50.0),
    ]),
    kind!("stereo", "Stereo", "Utility", "Width, mid and side levels, mono bass and a haas widener", |r| Box::new(tone::Stereo::new(r)), &[
        line("Width", "%", 0.0, 200.0, 100.0),
        line("Mid", "dB", -18.0, 12.0, 0.0),
        line("Side", "dB", -18.0, 12.0, 0.0),
        log("Mono bass", "Hz", 20.0, 400.0, 20.0),
        line("Haas", "ms", 0.0, 30.0, 0.0),
        line("Balance", "", -100.0, 100.0, 0.0),
    ]),
    kind!("utility", "Utility", "Utility", "Gain, pan, width, polarity and channel swap", |r| Box::new(tone::Utility::new(r)), &[
        line("Gain", "dB", -36.0, 24.0, 0.0),
        line("Pan", "", -100.0, 100.0, 0.0),
        line("Width", "%", 0.0, 200.0, 100.0),
        switch("Flip left"),
        switch("Flip right"),
        switch("Swap sides"),
    ]),
];
