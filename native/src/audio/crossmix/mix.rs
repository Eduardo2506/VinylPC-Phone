use super::plan::Plan;
use super::side::{Side, BLOCK};
use super::stretch::Stretch;
use super::style::{headroom, ramp, soft};

pub const RUN_UP: f64 = 8.0;
const SETTLE: f32 = 8.0;

pub type Pull<'a> = &'a mut dyn FnMut() -> Option<Vec<f32>>;

pub struct Mix {
    pub plan: Plan,
    per_beat: f64,
    beat: f64,
    from: f64,
    entry: f64,
    out: Stretch,
    inc: Stretch,
    out_side: Side,
    inc_side: Side,
    waited: Option<u64>,
    pub swapped: bool,
}

impl Mix {
    pub fn new(plan: Plan, rate: u32, at_ms: f64) -> Self {
        let beat = (at_ms - plan.out_start) / plan.out_beat;
        let stunts = plan.style.at_end();
        let (a, b) = plan.shapes(beat as f32);
        let room = headroom(a.gain, b.gain);
        Self {
            per_beat: plan.out_beat * f64::from(rate) / 1000.0,
            beat,
            from: beat,
            entry: f64::from(plan.heard_from()).max(beat),
            out: Stretch::new(rate),
            inc: Stretch::new(rate),
            out_side: Side::new(rate, stunts, a, room),
            inc_side: Side::new(rate, false, b, room),
            waited: None,
            swapped: false,
            plan,
        }
    }

    pub fn entry_ms(&self) -> f64 {
        self.plan.in_at(self.entry).max(0.0)
    }

    fn speeds(&self) -> (f64, f64) {
        let (beat, p) = (self.beat as f32, &self.plan);
        let up = if p.out_speed > 1.0 { soft(ramp(beat, self.from.min(-0.01) as f32, 0.0)) } else { 1.0 };
        let done = self.done();
        let back = 1.0 - soft(ramp(beat, done, done + SETTLE));
        (1.0 + f64::from((p.out_speed - 1.0) * up), 1.0 + f64::from((p.in_speed() - 1.0) * back))
    }

    fn done(&self) -> f32 {
        self.plan.length + self.plan.style.tail().max(1.0)
    }

    fn silent(&self) -> bool {
        self.beat as f32 >= self.done()
    }

    pub fn over(&self) -> bool {
        self.silent() && self.speeds().1 == 1.0
    }

    pub fn inc_ended(&self) -> bool {
        self.waited.is_some() && self.inc.ended()
    }

    pub fn taken(&self) -> u64 {
        self.waited.map_or(0, |w| self.inc.taken().saturating_sub(w))
    }

    pub fn into_next(self) -> Vec<f32> {
        self.inc.rest()
    }

    pub fn into_current(self) -> Vec<f32> {
        self.out.rest()
    }

    pub fn render(&mut self, pull_out: Pull, pull_inc: Pull, into: &mut Vec<f32>) -> Option<usize> {
        let (out_speed, in_speed) = self.speeds();
        let hop = self.out.hop;
        let step = out_speed / self.per_beat;
        let ends = self.beat + step * hop as f64;
        let (mut a, mut b) = (Vec::with_capacity(hop * 2), Vec::with_capacity(hop * 2));
        if self.silent() {
            a.resize(hop * 2, 0.0);
        } else {
            self.out.next(out_speed, pull_out, &mut a);
        }
        if self.waited.is_none() && ends > self.entry {
            let wait = ((self.entry - self.beat) / step * in_speed).max(0.0).round() as usize;
            self.inc.wait(wait);
            self.waited = Some(wait as u64);
        }
        if self.waited.is_some() {
            self.inc.next(in_speed, pull_inc, &mut b);
        } else {
            b.resize(hop * 2, 0.0);
        }
        for (i, (a, b)) in a.chunks_mut(BLOCK * 2).zip(b.chunks_mut(BLOCK * 2)).enumerate() {
            let beat = self.beat + step * (i * BLOCK) as f64;
            let (x, y) = self.plan.shapes((beat + step * BLOCK as f64) as f32);
            let room = headroom(x.gain, y.gain);
            if !self.silent() {
                self.out_side.run(a, x, room, beat, 1.0 / step);
            }
            self.inc_side.run(b, y, room, beat, 1.0 / step);
        }
        into.extend(a.iter().zip(&b).map(|(a, b)| ease(a + b)));
        let swap = f64::from(self.plan.swap);
        let crossed = !self.swapped && ends >= swap;
        let at = ((swap - self.beat) / step).max(0.0) as usize;
        self.beat = ends;
        self.swapped |= crossed;
        crossed.then_some(at.min(hop))
    }
}

fn ease(x: f32) -> f32 {
    let size = x.abs();
    if size <= 0.95 { x } else { x.signum() * (0.95 + 0.05 * ((size - 0.95) / 0.05).tanh()) }
}
