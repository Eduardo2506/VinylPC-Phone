pub struct Stretch {
    pub hop: usize,
    reach: i64,
    input: Vec<f32>,
    dropped: u64,
    natural: u64,
    at: f64,
    ended: bool,
}

impl Stretch {
    pub fn new(rate: u32) -> Self {
        let hop = ((rate as f32 * 0.02 / 32.0).round() as usize).max(4) * 32;
        Self { hop, reach: i64::from(rate / 100), input: Vec::new(), dropped: 0, natural: 0, at: 0.0, ended: false }
    }

    pub fn wait(&mut self, frames: usize) {
        self.input.resize(self.input.len() + frames * 2, 0.0);
    }

    pub fn taken(&self) -> u64 {
        self.natural
    }

    pub fn ended(&self) -> bool {
        self.ended && (self.natural - self.dropped) as usize * 2 >= self.input.len()
    }

    pub fn rest(mut self) -> Vec<f32> {
        let from = ((self.natural - self.dropped) as usize * 2).min(self.input.len());
        self.input.split_off(from)
    }

    fn mono(&self, at: i64) -> f32 {
        let i = at * 2;
        if i < 0 { 0.0 } else { self.input.get(i as usize).copied().unwrap_or(0.0) + self.input.get(i as usize + 1).copied().unwrap_or(0.0) }
    }

    fn closest(&self, natural: i64, target: i64) -> i64 {
        const STEP: usize = 4;
        let likeness = |to: i64| {
            let (mut product, mut power) = (0.0f32, 1e-9f32);
            for k in (0..self.hop).step_by(STEP) {
                let (x, y) = (self.mono(natural + k as i64), self.mono(to + k as i64));
                product += x * y;
                power += y * y;
            }
            product / power.sqrt()
        };
        let search = |from: i64, to: i64, step: usize| {
            (from.max(0)..=to).step_by(step).map(|p| (likeness(p), p)).max_by(|a, b| a.0.total_cmp(&b.0)).map_or(target.max(0), |b| b.1)
        };
        let rough = search(target - self.reach, target + self.reach, 6);
        search(rough - 5, rough + 5, 1)
    }

    pub fn next(&mut self, speed: f64, pull: &mut dyn FnMut() -> Option<Vec<f32>>, out: &mut Vec<f32>) {
        let far = self.natural.max(self.at.max(0.0) as u64) - self.dropped;
        let need = (far as usize + self.hop * 2 + self.reach as usize * 2) * 2;
        while !self.ended && self.input.len() < need {
            match pull() {
                Some(s) => self.input.extend_from_slice(&s),
                None => self.ended = true,
            }
        }
        let natural = (self.natural - self.dropped) as i64;
        let target = (self.at - self.dropped as f64).round() as i64;
        let jump = speed != 1.0 && (target - natural).abs() > self.reach / 2 && !self.ended;
        let chosen = if jump { self.closest(natural, target) } else { natural };
        for i in 0..self.hop as i64 {
            for ch in 0..2 {
                let of = |p: i64| self.input.get(((p + i) * 2 + ch) as usize).copied().unwrap_or(0.0);
                let w = super::style::soft(i as f32 / self.hop as f32);
                out.push(if chosen == natural { of(natural) } else { of(natural) * (1.0 - w) + of(chosen) * w });
            }
        }
        self.natural = self.dropped + chosen as u64 + self.hop as u64;
        self.at += self.hop as f64 * speed;
        let keep = self.natural.min(self.at as u64).saturating_sub(self.reach as u64 * 2);
        let done = (keep.saturating_sub(self.dropped) as usize).min(self.input.len() / 2);
        if done > self.hop * 4 {
            self.input.drain(..done * 2);
            self.dropped += done as u64;
        }
    }
}
