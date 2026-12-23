use std::f32::consts::TAU;

pub fn gain(db: f32) -> f32 {
    10.0f32.powf(db * 0.05)
}

pub fn level_db(gain: f32) -> f32 {
    if gain > 1e-9 { 20.0 * gain.log10() } else { -180.0 }
}

pub fn quiet(x: f32) -> f32 {
    if x.abs() < 1e-20 { 0.0 } else { x }
}

pub fn follow(rate: f32, ms: f32) -> f32 {
    1.0 - (-1.0 / (rate * ms.max(0.01) * 0.001)).exp()
}

#[derive(Clone, Copy, Default)]
pub struct Glide {
    pub value: f32,
    pub target: f32,
    pub step: f32,
    ready: bool,
}

impl Glide {
    pub fn new(rate: f32, ms: f32) -> Self {
        Self { step: follow(rate, ms), ..Self::default() }
    }

    pub fn set(&mut self, to: f32) {
        if !self.ready {
            (self.value, self.ready) = (to, true);
        }
        self.target = to;
    }

    pub fn land(&mut self) {
        self.value = self.target;
    }

    pub fn next(&mut self) -> f32 {
        self.value += (self.target - self.value) * self.step;
        self.value
    }
}

#[derive(Clone, Copy, Default)]
pub struct Pole {
    a: f32,
    z: f32,
}

impl Pole {
    pub fn tune(&mut self, rate: f32, hz: f32) {
        self.a = 1.0 - (-TAU * hz / rate).exp();
    }

    pub fn low(&mut self, x: f32) -> f32 {
        self.z = quiet(self.z + self.a * (x - self.z));
        self.z
    }

    pub fn high(&mut self, x: f32) -> f32 {
        x - self.low(x)
    }

    pub fn clear(&mut self) {
        self.z = 0.0;
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Low,
    High,
    Bell,
    LowShelf,
    HighShelf,
}

#[derive(Clone, Copy)]
pub struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [[f32; 2]; 2],
}

impl Default for Biquad {
    fn default() -> Self {
        Self { b: [1.0, 0.0, 0.0], a: [0.0; 2], z: [[0.0; 2]; 2] }
    }
}

impl Biquad {
    pub fn tune(&mut self, shape: Shape, rate: f32, hz: f32, q: f32, db: f32) {
        let (sw, cw) = (TAU * hz.clamp(10.0, rate * 0.49) / rate).sin_cos();
        let alpha = sw / (2.0 * q.max(0.025));
        let amp = 10.0f32.powf(db / 40.0);
        let s = 2.0 * amp.sqrt() * alpha;
        let (up, down) = (amp + 1.0, amp - 1.0);
        let (b, a) = match shape {
            Shape::Low => ([(1.0 - cw) * 0.5, 1.0 - cw, (1.0 - cw) * 0.5], [1.0 + alpha, -2.0 * cw, 1.0 - alpha]),
            Shape::High => ([(1.0 + cw) * 0.5, -(1.0 + cw), (1.0 + cw) * 0.5], [1.0 + alpha, -2.0 * cw, 1.0 - alpha]),
            Shape::Bell => ([1.0 + alpha * amp, -2.0 * cw, 1.0 - alpha * amp], [1.0 + alpha / amp, -2.0 * cw, 1.0 - alpha / amp]),
            Shape::LowShelf => (
                [amp * (up - down * cw + s), 2.0 * amp * (down - up * cw), amp * (up - down * cw - s)],
                [up + down * cw + s, -2.0 * (down + up * cw), up + down * cw - s],
            ),
            Shape::HighShelf => (
                [amp * (up + down * cw + s), -2.0 * amp * (down + up * cw), amp * (up + down * cw - s)],
                [up - down * cw + s, 2.0 * (down - up * cw), up - down * cw - s],
            ),
        };
        self.b = b.map(|x| x / a[0]);
        self.a = [a[1] / a[0], a[2] / a[0]];
    }

    pub fn run(&mut self, side: usize, x: f32) -> f32 {
        let z = &mut self.z[side];
        let y = self.b[0] * x + z[0];
        z[0] = quiet(self.b[1] * x - self.a[0] * y + z[1]);
        z[1] = quiet(self.b[2] * x - self.a[1] * y);
        y
    }

    pub fn clear(&mut self) {
        self.z = [[0.0; 2]; 2];
    }
}

#[derive(Default)]
pub struct Line {
    data: Vec<f32>,
    at: usize,
}

impl Line {
    pub fn new(longest: usize) -> Self {
        Self { data: vec![0.0; (longest + 4).next_power_of_two()], at: 0 }
    }

    pub fn seconds(rate: f32, seconds: f32) -> Self {
        Self::new((seconds * rate) as usize + 8)
    }

    pub fn write(&mut self, x: f32) {
        self.data[self.at] = x;
        self.at = (self.at + 1) & (self.data.len() - 1);
    }

    pub fn read(&self, behind: usize) -> f32 {
        self.data[self.at.wrapping_sub(behind) & (self.data.len() - 1)]
    }

    pub fn between(&self, behind: f32) -> f32 {
        let whole = behind as usize;
        let t = behind - whole as f32;
        let (a, b, c, d) = (self.read(whole.saturating_sub(1).max(1)), self.read(whole.max(1)), self.read(whole + 1), self.read(whole + 2));
        let c1 = 0.5 * (c - a);
        let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
        let c3 = 0.5 * (d - a) + 1.5 * (b - c);
        ((c3 * t + c2) * t + c1) * t + b
    }

    pub fn room(&self) -> f32 {
        self.data.len() as f32 - 8.0
    }

    pub fn clear(&mut self) {
        self.data.fill(0.0);
    }
}

#[derive(Clone, Copy, Default)]
pub struct Wave {
    pub phase: f32,
    pub step: f32,
}

impl Wave {
    pub fn tune(&mut self, rate: f32, hz: f32) {
        self.step = hz / rate;
    }

    pub fn next(&mut self) -> f32 {
        let v = (TAU * self.phase).sin();
        self.phase = (self.phase + self.step).fract();
        v
    }
}
