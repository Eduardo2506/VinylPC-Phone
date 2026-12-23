use super::dsp::{one_pole, Ring, SOUND};

const LINES: usize = 8;
const SPREAD: [f32; LINES] = [1.0, 1.137, 1.271, 1.414, 1.553, 1.693, 1.836, 1.972];
const LONGEST: f32 = 0.6;

#[derive(Clone, Copy, Default)]
struct Shape {
    length: [f32; LINES],
    keep: [f32; LINES],
    level: f32,
    damp: f32,
    wait: f32,
}

pub struct Tail {
    rate: f32,
    lines: [Ring; LINES],
    before: Ring,
    now: Shape,
    wanted: Shape,
    damped: [f32; LINES],
    placed: bool,
}

impl Tail {
    pub fn new(rate: f32) -> Self {
        let line = |seconds: f32| Ring::new((seconds * rate) as usize + 8);
        Self {
            rate,
            lines: std::array::from_fn(|_| line(LONGEST)),
            before: line(0.15),
            now: Shape::default(),
            wanted: Shape::default(),
            damped: [0.0; LINES],
            placed: false,
        }
    }

    pub fn set_room(&mut self, [w, d, h]: [f32; 3], absorb: f32, damp: f32) {
        let volume = w * d * h;
        let surface = 2.0 * (w * d + w * h + d * h);
        let path = 4.0 * volume / surface;
        let fades = (0.161 * volume / (surface * absorb.max(0.02))).clamp(0.15, 3.5);
        let base = 0.025 + 3.0 * path / SOUND;
        let seconds = SPREAD.map(|s| (base * s).min(LONGEST - 0.01));
        let keep = seconds.map(|s| 10f32.powf(-3.0 * s / fades));
        let square: f32 = keep.iter().map(|k| k * k / LINES as f32).sum();
        self.wanted = Shape {
            length: seconds.map(|s| s * self.rate),
            keep,
            level: (1.0 - square).max(0.0).sqrt(),
            damp: one_pole(self.rate, 12_000.0 - 9_500.0 * damp),
            wait: (path / SOUND).min(0.14) * self.rate,
        };
        if !self.placed {
            self.now = self.wanted;
            self.placed = true;
        }
    }

    pub fn step(&mut self, frames: usize) {
        let k = 1.0 - (-(frames as f32) / (0.08 * self.rate)).exp();
        let (now, to) = (&mut self.now, &self.wanted);
        for i in 0..LINES {
            now.length[i] += (to.length[i] - now.length[i]) * k;
            now.keep[i] += (to.keep[i] - now.keep[i]) * k;
        }
        now.level += (to.level - now.level) * k;
        now.damp += (to.damp - now.damp) * k;
        now.wait += (to.wait - now.wait) * k;
    }

    pub fn run(&mut self, input: f32) -> [f32; 2] {
        self.before.push(input);
        let x = self.before.read(self.now.wait);
        let mut y = [0.0f32; LINES];
        for i in 0..LINES {
            self.damped[i] += (self.lines[i].read(self.now.length[i]) - self.damped[i]) * self.now.damp;
            y[i] = self.damped[i] * self.now.keep[i];
        }
        let mut mixed = y;
        let mut span = 1;
        while span < LINES {
            for pair in mixed.chunks_exact_mut(span * 2) {
                let (a, b) = pair.split_at_mut(span);
                for (a, b) in a.iter_mut().zip(b) {
                    (*a, *b) = (*a + *b, *a - *b);
                }
            }
            span *= 2;
        }
        for (line, back) in self.lines.iter_mut().zip(mixed) {
            line.push(x + back * 0.353_553_4 + 1e-20);
        }
        [(y[0] - y[2] + y[4] - y[6] + y[1] * 0.5) * self.now.level, (y[1] + y[3] - y[5] - y[7] + y[2] * 0.5) * self.now.level]
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Ring::clear);
        self.before.clear();
        self.damped = [0.0; LINES];
    }
}
