use super::dsp::gain;
use super::kinds::{Plugin, Preset};
use std::array::from_fn;
use std::f32::consts::{PI, TAU};

pub const PRESETS: &[Preset] = &[
    ("Default", &[0.0, 40.0, -9.0, -7.0, 1.6, 0.7, 1.0, 0.0, 0.25, 0.15, 0.7, 17000.0, 500.0, 7000.0, 10000.0, 3.2, 20.0]),
    ("Small hall 1", &[0.0, 30.0, -9.0, -7.0, 1.0, 0.7, 1.0, -8.0, 0.3, 0.25, 0.7, 18000.0, 600.0, 9000.0, 17000.0, 2.1, 10.0]),
    ("Small hall 2", &[0.0, 30.0, -9.0, -7.0, 1.0, 0.7, 1.0, -8.0, 0.25, 0.2, 0.5, 18000.0, 600.0, 7000.0, 9000.0, 2.3, 10.0]),
    ("Medium hall 1", &[0.0, 30.0, -9.0, -7.0, 1.2, 0.7, 1.0, -8.0, 0.25, 0.2, 0.7, 18000.0, 500.0, 8000.0, 16000.0, 2.8, 10.0]),
    ("Medium hall 2", &[0.0, 30.0, -9.0, -7.0, 1.2, 0.7, 1.0, -8.0, 0.2, 0.15, 0.5, 18000.0, 500.0, 6000.0, 8000.0, 2.9, 10.0]),
    ("Large hall 1", &[0.0, 20.0, -9.0, -7.0, 1.4, 0.7, 1.0, -8.0, 0.15, 0.2, 1.0, 18000.0, 400.0, 9000.0, 14000.0, 3.8, 18.0]),
    ("Large hall 2", &[0.0, 20.0, -9.0, -7.0, 1.5, 0.7, 1.0, -8.0, 0.2, 0.2, 0.5, 18000.0, 400.0, 5000.0, 7000.0, 4.2, 18.0]),
    ("Small room 1", &[0.0, 70.0, -8.0, -7.0, 0.7, -0.4, 0.8, -8.0, 0.2, 0.3, 1.6, 18000.0, 1000.0, 18000.0, 18000.0, 0.5, 5.0]),
    ("Small room 2", &[0.0, 70.0, -8.0, -7.0, 0.8, 0.6, 0.9, -8.0, 0.3, 0.3, 0.4, 18000.0, 300.0, 10000.0, 18000.0, 0.5, 5.0]),
    ("Medium room 1", &[0.0, 50.0, -8.0, -7.0, 1.2, -0.4, 0.8, -8.0, 0.2, 0.1, 1.6, 18000.0, 1000.0, 18000.0, 18000.0, 0.8, 8.0]),
    ("Medium room 2", &[0.0, 50.0, -8.0, -7.0, 1.2, 0.6, 0.9, -8.0, 0.3, 0.1, 0.4, 18000.0, 300.0, 10000.0, 18000.0, 1.2, 16.0]),
    ("Large room 1", &[0.0, 20.0, -8.0, -7.0, 2.2, -0.4, 0.9, -8.0, 0.2, 0.1, 1.6, 18000.0, 1000.0, 16000.0, 18000.0, 1.8, 10.0]),
    ("Large room 2", &[0.0, 20.0, -8.0, -7.0, 2.2, 0.6, 0.9, -8.0, 0.3, 0.1, 0.4, 18000.0, 500.0, 9000.0, 18000.0, 1.9, 20.0]),
    ("Medium early 1", &[0.0, 50.0, -7.0, -6.0, 1.2, -0.4, 0.8, -70.0, 0.2, 0.1, 1.6, 18000.0, 1000.0, 18000.0, 18000.0, 0.8, 8.0]),
    ("Medium early 2", &[0.0, 50.0, -7.0, -6.0, 1.2, 0.6, 0.9, -70.0, 0.3, 0.1, 0.4, 18000.0, 300.0, 10000.0, 18000.0, 1.2, 16.0]),
    ("Plate high", &[1.0, 0.0, -30.0, -12.0, 1.0, 1.0, 1.0, -8.0, 0.2, 0.1, 1.6, 18000.0, 1000.0, 16000.0, 18000.0, 1.8, 0.0]),
    ("Plate low", &[1.0, 0.0, -30.0, -12.0, 1.0, 1.0, 1.0, -8.0, 0.3, 0.2, 0.4, 18000.0, 500.0, 9000.0, 18000.0, 1.9, 0.0]),
    ("Long reverb 1", &[1.0, 10.0, -16.0, -14.0, 1.0, 0.1, 1.0, -5.0, 0.35, 0.05, 1.0, 18000.0, 100.0, 10000.0, 18000.0, 12.0, 0.0]),
    ("Long reverb 2", &[1.0, 10.0, -16.0, -14.0, 1.0, 0.1, 1.0, -5.0, 0.4, 0.05, 1.0, 18000.0, 100.0, 9000.0, 18000.0, 30.0, 0.0]),
];

const EARLY_SECONDS: [[f32; 18]; 2] = [
    [0.0043, 0.0215, 0.0225, 0.0268, 0.0270, 0.0298, 0.0458, 0.0485, 0.0572, 0.0587, 0.0595, 0.0612, 0.0707, 0.0708, 0.0726, 0.0741, 0.0753, 0.0797],
    [0.0053, 0.0225, 0.0235, 0.0278, 0.0290, 0.0288, 0.0468, 0.0475, 0.0582, 0.0577, 0.0575, 0.0622, 0.0697, 0.0718, 0.0736, 0.0751, 0.0763, 0.0817],
];
const EARLY_GAIN: [[f32; 18]; 2] = [
    [0.841, 0.504, 0.491, 0.379, 0.380, 0.346, 0.289, 0.272, 0.192, 0.193, 0.217, 0.181, 0.180, 0.181, 0.176, 0.142, 0.167, 0.134],
    [0.842, 0.506, 0.489, 0.382, 0.300, 0.346, 0.290, 0.271, 0.193, 0.192, 0.217, 0.195, 0.192, 0.166, 0.186, 0.131, 0.168, 0.133],
];
const SPREAD: [[usize; 10]; 2] = [[617, 535, 434, 347, 218, 162, 144, 122, 109, 74], [603, 547, 416, 364, 236, 162, 140, 131, 111, 79]];
const CROSS: [[usize; 4]; 2] = [[430, 341, 264, 174], [447, 324, 247, 191]];
const TAPS: [usize; 32] = [
    1, 40, 192, 276, 321, 110, 468, 1572, 121, 480, 103, 26, 780, 1200, 310, 780, 625, 468, 312, 24, 36, 790, 189, 8, 10, 359, 30, 10, 109, 1310, 800, 10,
];
const TUNED: f32 = 34_125.0;

fn prime(mut v: usize) -> usize {
    v = v.max(2);
    while (2..).take_while(|d| d * d <= v).any(|d| v.is_multiple_of(d)) {
        v += 1;
    }
    v
}

#[derive(Default)]
struct Loop {
    data: Vec<f32>,
    at: usize,
}

impl Loop {
    fn new(size: usize) -> Self {
        Self { data: vec![0.0; size.max(1)], at: 0 }
    }

    fn last(&self) -> f32 {
        self.data[self.at]
    }

    fn put(&mut self, v: f32) {
        self.data[self.at] = v;
        self.at += 1;
        if self.at == self.data.len() {
            self.at = 0;
        }
    }

    fn step(&mut self, v: f32) -> f32 {
        let out = self.last();
        self.put(v);
        out
    }

    fn get(&self, behind: usize) -> f32 {
        let size = self.data.len();
        if behind > size { self.last() } else { self.data[(self.at + size - behind.max(1)) % size] }
    }

    fn clear(&mut self) {
        self.data.fill(0.0);
    }
}

#[derive(Clone, Copy, Default)]
struct One {
    a: f32,
    b: [f32; 2],
    y: f32,
}

impl One {
    fn tune(&mut self, rate: f32, hz: f32, low: bool) {
        let t = (PI * hz.clamp(0.0, rate * 0.499) / rate).tan();
        self.b = if low { [t / (1.0 + t); 2] } else { [1.0 / (1.0 + t), -1.0 / (1.0 + t)] };
        self.a = (1.0 - t) / (1.0 + t);
    }

    fn step(&mut self, v: f32) -> f32 {
        let out = v * self.b[0] + self.y;
        self.y = out * self.a + v * self.b[1];
        out
    }
}

#[derive(Clone, Copy, Default)]
struct Two {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Two {
    fn wide(omega: f32, octaves: f32) -> f32 {
        let sn = omega.sin();
        sn * (std::f32::consts::LN_2 * 0.5 * octaves * omega / sn).sinh()
    }

    fn low(&mut self, omega: f32, alpha: f32) {
        let (inv, cs) = (1.0 / (1.0 + alpha), omega.cos());
        let edge = inv * (1.0 - cs) * 0.5;
        self.b = [edge, 2.0 * edge, edge];
        self.a = [inv * -2.0 * cs, inv * (1.0 - alpha)];
    }

    fn low_pass(&mut self, rate: f32, hz: f32, octaves: f32) {
        let omega = TAU * hz.clamp(1.0, rate * 0.499) / rate;
        self.low(omega, Self::wide(omega, octaves));
    }

    fn turn(rate: f32, hz: f32, octaves: f32) -> Self {
        let omega = TAU * hz / rate;
        let alpha = Self::wide(omega, octaves);
        let inv = 1.0 / (1.0 + alpha);
        let (b0, b1) = (inv * (1.0 - alpha), inv * -2.0 * omega.cos());
        Self { b: [b0, b1, 1.0], a: [b1, b0], ..Self::default() }
    }

    fn step(&mut self, v: f32) -> f32 {
        let out = v * self.b[0] + self.x[0] * self.b[1] + self.x[1] * self.b[2] - self.y[0] * self.a[0] - self.y[1] * self.a[1];
        self.x = [v, self.x[0]];
        self.y = [out, self.y[0]];
        out
    }

    fn clear(&mut self) {
        (self.x, self.y) = ([0.0; 2], [0.0; 2]);
    }
}

struct Early {
    taps: [[usize; 18]; 2],
    walls: [Loop; 2],
    across: [Loop; 2],
    turns: [[Two; 2]; 2],
    highs: [One; 2],
    lows: [One; 2],
    wet: [f32; 2],
}

impl Early {
    fn new(rate: f32, factor: f32) -> Self {
        let taps = EARLY_SECONDS.map(|side| side.map(|s| (s * factor * rate) as usize));
        let mut high = One::default();
        high.tune(rate, 4.0, false);
        let mut low = One::default();
        low.tune(rate, 20_000.0, true);
        Self {
            walls: taps.map(|t| Loop::new(t[17] + 10)),
            taps,
            across: from_fn(|_| Loop::new((0.0002 * rate) as usize)),
            turns: [[Two::turn(rate, 740.0, 4.0), Two::turn(rate, 150.0, 4.0)]; 2],
            highs: [high; 2],
            lows: [low; 2],
            wet: [1.0, 0.0],
        }
    }

    fn step(&mut self, into: [f32; 2]) -> [f32; 2] {
        let mut wet = [0.0f32; 2];
        for side in 0..2 {
            self.walls[side].put(into[side]);
            wet[side] = self.taps[side].iter().zip(&EARLY_GAIN[side]).map(|(at, g)| g * self.walls[side].get(*at)).sum();
        }
        from_fn(|side| {
            let other = 1 - side;
            let x = self.across[side].step(into[other] + wet[other]);
            let x = self.turns[side][0].step(x);
            let x = self.turns[side][1].step(self.wet[0] * wet[side] + self.wet[1] * x);
            let x = self.highs[side].step(x);
            self.lows[side].step(x)
        })
    }

    fn clear(&mut self) {
        self.walls.iter_mut().chain(&mut self.across).for_each(Loop::clear);
        self.turns.iter_mut().flatten().for_each(Two::clear);
        self.highs.iter_mut().chain(&mut self.lows).for_each(|f| f.y = 0.0);
    }
}

struct Drifting {
    data: Vec<f32>,
    read: usize,
    write: usize,
    reach: f32,
    back: f32,
    fade: f32,
    z: f32,
}

impl Drifting {
    fn new(size: usize, reach: usize, back: f32) -> Self {
        let reach = reach.clamp(1, size);
        let total = size + reach;
        Self { data: vec![0.0; total], read: reach * 2 % total, write: 0, reach: reach as f32, back, fade: 1.0, z: 0.0 }
    }

    fn heard(&self, drift: f32) -> (f32, f32, f32) {
        let size = self.data.len();
        let moved = ((drift + 1.0) * self.reach).max(0.0);
        let whole = moved.floor();
        let first = (self.read + size - (whole as usize).min(size)) % size;
        (self.data[first], self.data[(first + size - 1) % size], moved - whole)
    }

    fn turn(&mut self) {
        let size = self.data.len();
        self.read = (self.read + 1) % size;
        self.write = (self.write + 1) % size;
    }

    fn step(&mut self, v: f32, drift: f32, more: f32) -> f32 {
        let back = self.back + more;
        let (near, far, t) = self.heard(drift);
        self.z = far + (1.0 - t) * (near - self.z);
        let kept = v + self.z * back;
        self.data[self.write] = kept;
        self.turn();
        self.fade * self.z - kept * back
    }

    fn get(&self, behind: usize) -> f32 {
        let size = self.data.len();
        if behind > size { self.data[self.read] } else { self.data[(self.read + size - behind.max(1)) % size] }
    }

    fn clear(&mut self) {
        self.data.fill(0.0);
        self.z = 0.0;
    }
}

struct Pass {
    line: Loop,
    back: f32,
    fade: f32,
}

impl Pass {
    fn new(size: usize, back: f32) -> Self {
        Self { line: Loop::new(size), back, fade: 1.0 }
    }

    fn step(&mut self, v: f32) -> f32 {
        let v = v + self.back * self.line.last();
        let out = self.fade * self.line.last() - self.back * v;
        self.line.put(v);
        out
    }
}

struct PassTwo {
    one: Pass,
    two: Pass,
}

impl PassTwo {
    fn step(&mut self, v: f32) -> f32 {
        let (one, two) = (&mut self.one, &mut self.two);
        let v = v + two.back * two.line.last();
        let out = two.fade * two.line.last() - v * two.back;
        let v = v + one.back * one.line.last();
        two.line.put(one.fade * one.line.last() - v * one.back);
        one.line.put(v);
        out
    }
}

struct PassThree {
    one: Drifting,
    two: Pass,
    three: Pass,
}

impl PassThree {
    fn step(&mut self, v: f32, drift: f32) -> f32 {
        let (one, two, three) = (&mut self.one, &mut self.two, &mut self.three);
        let v = v + three.back * three.line.last();
        let out = three.fade * three.line.last() - three.back * v;
        let v = v + two.back * two.line.last();
        three.line.put(two.fade * two.line.last() - two.back * v);
        let (near, far, t) = one.heard(drift);
        let late = far * t + near * (1.0 - t);
        let v = v + one.back * late;
        two.line.put(one.fade * late - one.back * v);
        one.data[one.write] = v;
        one.turn();
        out
    }
}

struct Wander {
    data: Vec<f32>,
    at: usize,
    seed: u32,
    count: u32,
}

impl Wander {
    fn new() -> Self {
        Self { data: vec![0.0; 2048], at: 2048, seed: 123, count: 456 }
    }

    fn random(&mut self) -> f32 {
        const M: u32 = 0x5bd1_e995;
        let k = self.count.wrapping_mul(M);
        self.count = self.count.wrapping_add(1);
        self.seed = (k ^ (k >> 24) ^ self.seed.wrapping_mul(M)).wrapping_mul(M);
        f32::from_bits(0x3F80_0000 | (self.seed ^ (self.seed >> 13)) & 0x007F_FFFF) - 1.0
    }

    fn next(&mut self) -> f32 {
        if self.at >= self.data.len() {
            self.at = 0;
            let (mut long, mut count, mut reach) = (self.data.len(), 1, 0.8f32);
            self.data[0] = 0.0;
            while long > 1 {
                let mut left = 0.0;
                for i in (0..count).rev() {
                    let right = std::mem::replace(&mut left, self.data[i * long]);
                    let bump = reach * (2.0 * self.random() - 1.0);
                    self.data[i * long + long / 2] = ((left + right) * 0.5 + bump).clamp(-1.0, 1.0);
                }
                (long, count, reach) = (long / 2, count * 2, reach * std::f32::consts::FRAC_1_SQRT_2);
            }
        }
        self.at += 1;
        self.data[self.at - 1]
    }
}

struct Side {
    up: Two,
    down: Two,
    dc: (f32, f32, f32),
    spread: [Drifting; 10],
    cross: [Pass; 4],
    input: One,
    around: Loop,
    bass_turn: Two,
    bass: Two,
    damp: One,
    damp_one: Drifting,
    damp_wait: Loop,
    damp_two: Drifting,
    waits: [Loop; 2],
    loop_one: PassTwo,
    loop_two: PassThree,
    comb: Loop,
    last: Two,
    wait: Loop,
    dry_wait: Loop,
}

impl Side {
    fn new(side: usize, factor: usize, os_rate: f32, delay: i64) -> Self {
        let f = ((os_rate / TUNED) as usize).max(1);
        let of = |a: usize, b: usize| prime([a, b][side] * f);
        let reach = prime(((10.0 * os_rate / TUNED) as usize).max(1));
        let mut up = Two::default();
        let omega = TAU / (2 * factor) as f32;
        up.low(omega, omega.sin() * 2.0 * 0.577_350_26);
        let (sin, cos) = (TAU * 5.0 / os_rate).sin_cos();
        let root = 3.0f32.sqrt();
        let pass = |size: usize, back: f32| Pass::new(size, back);
        Self {
            up,
            down: up,
            dc: ((root - 2.0 * sin) / (sin + root * cos), 0.0, 0.0),
            spread: SPREAD[side].map(|n| Drifting::new(prime(n * f), reach, -0.78)),
            cross: CROSS[side].map(|n| Pass::new(prime(n * f), 0.78)),
            input: One::default(),
            around: Loop::new(of(1572, 16)),
            bass_turn: Two::turn(os_rate, 150.0, 4.0),
            bass: Two::default(),
            damp: One::default(),
            damp_one: Drifting::new(of(239, 205), prime(32 * f), 0.375),
            damp_wait: Loop::new(of(2, 1)),
            damp_two: Drifting::new(of(392, 329), prime(32 * f), 0.312),
            waits: [Loop::new(of(1055, 1460)), Loop::new(of(344, 500))],
            loop_one: PassTwo { one: pass(of(1944, 2032), 0.25), two: pass(of(612, 368), 0.406) },
            loop_two: PassThree { one: Drifting::new(of(1212, 1452), of(121, 5), 0.25), two: pass(of(816, 688), 0.25), three: pass(of(1264, 1340), 0.406) },
            comb: Loop::new(prime((22.0 * os_rate / 1000.0) as usize)),
            last: Two::default(),
            wait: Loop::new(delay.max(0) as usize),
            dry_wait: Loop::new((-delay).max(0) as usize),
        }
    }

    fn clear(&mut self) {
        for f in [&mut self.up, &mut self.down, &mut self.bass_turn, &mut self.bass, &mut self.last] {
            f.clear();
        }
        (self.dc.1, self.dc.2, self.input.y, self.damp.y) = (0.0, 0.0, 0.0, 0.0);
        self.spread.iter_mut().chain([&mut self.damp_one, &mut self.damp_two, &mut self.loop_two.one]).for_each(Drifting::clear);
        let passes = self.cross.iter_mut().chain([&mut self.loop_one.one, &mut self.loop_one.two, &mut self.loop_two.two, &mut self.loop_two.three]);
        passes.for_each(|p| p.line.clear());
        let loops = [&mut self.around, &mut self.damp_wait, &mut self.comb, &mut self.wait, &mut self.dry_wait];
        loops.into_iter().chain(&mut self.waits).for_each(Loop::clear);
    }
}

fn picked(a: &Side, b: &Side, f: usize, tap: usize) -> [f32; 4] {
    let at = |i: usize| TAPS[tap + i] * f;
    let first = a.waits[0].get(at(0));
    let second = a.waits[1].get(at(1)) - b.waits[1].get(at(2)) + a.waits[1].get(at(3)) - b.around.get(at(4)) - b.waits[0].get(at(5)) - b.waits[1].get(at(6));
    let third = a.around.get(at(7)) + a.loop_one.one.line.get(at(8)) + a.loop_one.two.line.get(at(9)) - b.loop_one.two.line.get(at(10))
        + a.loop_two.one.get(at(11))
        + a.loop_two.two.line.get(at(12))
        + a.loop_two.three.line.get(at(13))
        - b.loop_two.two.line.get(at(14));
    [first, second, third, a.around.get(at(15))]
}

struct Turn {
    at: [f32; 2],
    by: [f32; 2],
    count: u32,
}

impl Turn {
    fn new() -> Self {
        Self { at: [1.0, 0.0], by: [1.0, 0.0], count: 0 }
    }

    fn tune(&mut self, rate: f32, hz: f32) {
        let (sin, cos) = (TAU * hz / rate).sin_cos();
        self.by = [cos, sin];
    }

    fn next(&mut self) -> f32 {
        let out = self.at[1];
        let [re, im] = self.at;
        let mut now = [re * self.by[0] - im * self.by[1], re * self.by[1] + im * self.by[0]];
        self.count += 1;
        if self.count > 100_000 {
            self.count = 0;
            let size = now[0].hypot(now[1]);
            now = now.map(|x| x / size);
        }
        self.at = now;
        out
    }
}

pub struct Hall {
    rate: f32,
    factor: usize,
    shape: [f32; 3],
    early: Early,
    sides: [Side; 2],
    wander: Wander,
    turns: [Turn; 2],
    turn_lows: [One; 2],
    into_tail: f32,
    early_level: f32,
    dry: f32,
    wet: [f32; 2],
    reach: f32,
    bass: f32,
    loop_fade: f32,
}

impl Hall {
    pub fn new(rate: f32) -> Self {
        Self::shaped(rate, [0.0, 1.6, 20.0])
    }

    fn shaped(rate: f32, shape: [f32; 3]) -> Self {
        let factor = if shape[0] > 0.5 { 2 } else { 1 };
        let os_rate = rate * factor as f32;
        let delay = (os_rate * shape[2] / 1000.0) as i64;
        let mut turn_lows = [One::default(); 2];
        turn_lows[0].tune(os_rate, 20.0, true);
        turn_lows[1].tune(os_rate, 12.0, true);
        Self {
            rate,
            factor,
            shape,
            early: Early::new(rate, shape[1]),
            sides: from_fn(|side| Side::new(side, factor, os_rate, delay)),
            wander: Wander::new(),
            turns: [Turn::new(), Turn::new()],
            turn_lows,
            into_tail: 0.4,
            early_level: 0.35,
            dry: 0.45,
            wet: [1.0, 0.0],
            reach: 0.25,
            bass: 0.15,
            loop_fade: 0.6,
        }
    }
}

impl Plugin for Hall {
    fn update(&mut self, v: &[f32]) {
        let shape = [v[0], v[4], v[16]];
        if shape != self.shape {
            *self = Self::shaped(self.rate, shape);
        }
        let rate = self.rate * self.factor as f32;
        self.into_tail = v[1] / 100.0;
        self.early_level = gain(v[2]);
        self.dry = gain(v[3]);
        self.early.wet = [v[5] * 0.5 + 0.5, (1.0 - v[5]) * 0.5];
        self.wet = [v[6] * 0.5 + 0.5, (1.0 - v[6]) * 0.5].map(|x| x * gain(v[7]));
        self.reach = v[8];
        self.bass = v[9];
        self.turns[0].tune(rate, v[10]);
        self.turns[1].tune(rate, (100.0 - (10.0 - v[10]).powi(2)).max(0.0).sqrt() * 0.5);
        let fade = |x: f32| x.powf(1.0 / v[15].max(0.05));
        let fades = [fade(0.938), fade(0.844), fade(0.906)];
        self.loop_fade = fade(0.237);
        for side in &mut self.sides {
            side.input.tune(rate, v[11], true);
            side.bass.low_pass(rate, v[12], 2.0);
            side.damp.tune(rate, v[13], true);
            side.last.low_pass(rate, v[14], 1.0);
            (side.damp_one.fade, side.damp_two.fade) = (fades[1], fades[2]);
            (side.loop_one.one.fade, side.loop_one.two.fade) = (fades[0], fades[1]);
            (side.loop_two.one.fade, side.loop_two.two.fade, side.loop_two.three.fade) = (fades[0], fades[0], fades[1]);
        }
    }

    fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        const CROSS_FEED: f32 = 0.4;
        let f = ((self.rate * self.factor as f32 / TUNED) as usize).max(1);
        let [a, b] = &mut self.sides;
        for (l, r) in l.iter_mut().zip(r) {
            let into = [*l, *r];
            let early = self.early.step(into);
            let fed = [0, 1].map(|s| early[s] * self.into_tail + into[s]);
            let mut done = [0.0f32; 2];
            for k in 0..self.factor {
                let mut x = fed;
                if self.factor > 1 {
                    let x_at = |s: usize| if k == 0 { fed[s] * self.factor as f32 } else { 0.0 };
                    x = [a.up.step(x_at(0)), b.up.step(x_at(1))];
                }
                let raw = x;
                let noise = self.wander.next();
                let drift = self.turn_lows[0].step((self.turns[0].next() + 0.09 * noise) * self.reach);
                let noise = noise * 0.06;
                for (s, side) in [&mut *a, &mut *b].into_iter().enumerate() {
                    let (g, was, out) = side.dc;
                    let now = x[s] - was + g * out;
                    side.dc = (g, x[s], now);
                    x[s] = now;
                    let mut sign = -1.0;
                    for line in &mut side.spread {
                        x[s] = if s == 0 { line.step(x[s], drift * sign, noise) } else { line.step(x[s], drift, noise * sign) };
                        sign = -sign;
                    }
                }
                let mut cross = x;
                for i in 0..4 {
                    cross = [a.cross[i].step(cross[0]), b.cross[i].step(cross[1])];
                }
                x = [a.input.step(x[0] + CROSS_FEED * cross[1]), b.input.step(x[1] + CROSS_FEED * cross[0])];
                let around = [b.around.last(), a.around.last()];
                for (s, side) in [&mut *a, &mut *b].into_iter().enumerate() {
                    let turned = side.bass_turn.step(around[s]);
                    let deep = side.bass.step(turned);
                    x[s] += self.loop_fade * (around[s] + self.bass * deep);
                    let sign = if s == 0 { 1.0 } else { -1.0 };
                    let y = side.damp.step(x[s]);
                    let y = side.damp_one.step(y, drift * sign, noise * sign);
                    let y = side.damp_wait.step(y);
                    let y = side.damp_two.step(y, -drift * sign, -noise * sign);
                    let y = side.waits[0].step(y);
                    let y = side.loop_one.step(y);
                    let y = side.waits[1].step(y);
                    let y = side.loop_two.step(y, drift * sign);
                    side.around.put(y);
                }
                let heard = [picked(a, b, f, 0), picked(b, a, f, 16)].map(|p| p[0] * 0.469 + p[1] * 0.219 + p[2] * 0.064 + p[3] * 0.045);
                let slow = self.turn_lows[1].step(self.turns[1].next() * self.reach);
                let mut wet = [0.0f32; 2];
                for (s, side) in [&mut *a, &mut *b].into_iter().enumerate() {
                    let y = side.comb.last() * if s == 0 { slow } else { -slow } + heard[s];
                    side.comb.put(y);
                    let y = side.last.step(y);
                    wet[s] = side.wait.step(y);
                }
                for (s, side) in [&mut *a, &mut *b].into_iter().enumerate() {
                    let y = wet[s] * self.wet[0] + wet[1 - s] * self.wet[1] + side.dry_wait.step(raw[s]) * self.dry;
                    if self.factor > 1 {
                        let low = side.down.step(y);
                        done[s] = if k == 0 { low } else { done[s] };
                    } else {
                        done[s] = y;
                    }
                }
            }
            *l = done[0] + early[0] * self.early_level + into[0] * self.dry;
            *r = done[1] + early[1] * self.early_level + into[1] * self.dry;
        }
    }

    fn clear(&mut self) {
        self.early.clear();
        self.sides.iter_mut().for_each(Side::clear);
    }
}
