use super::stage::dsp::Fft;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

const KEPT: usize = 4096;
const SIZE: usize = 2048;
pub const BARS: usize = 56;

pub struct Tap {
    sound: Vec<AtomicU32>,
    at: AtomicUsize,
}

impl Default for Tap {
    fn default() -> Self {
        Self { sound: (0..KEPT).map(|_| AtomicU32::new(0)).collect(), at: AtomicUsize::new(0) }
    }
}

impl Tap {
    pub fn push(&self, x: f32) {
        let at = self.at.load(Ordering::Relaxed);
        self.sound[at % KEPT].store(x.to_bits(), Ordering::Relaxed);
        self.at.store(at.wrapping_add(1), Ordering::Release);
    }

    fn read(&self, out: &mut [f32]) {
        let from = self.at.load(Ordering::Acquire).wrapping_sub(out.len());
        for (i, x) in out.iter_mut().enumerate() {
            *x = f32::from_bits(self.sound[from.wrapping_add(i) % KEPT].load(Ordering::Relaxed));
        }
    }
}

pub fn bar_hz(bar: usize) -> f32 {
    24.0 * 750f32.powf(bar as f32 / (BARS - 1) as f32)
}

pub struct Spectrum {
    fft: Fft,
    re: Vec<f32>,
    im: Vec<f32>,
    pub levels: [f32; BARS],
}

impl Default for Spectrum {
    fn default() -> Self {
        Self { fft: Fft::new(SIZE), re: vec![0.0; SIZE], im: vec![0.0; SIZE], levels: [-90.0; BARS] }
    }
}

impl Spectrum {
    pub fn settled(&self) -> bool {
        self.levels.iter().all(|l| *l <= -89.0)
    }

    pub fn listen(&mut self, tap: Option<(&Tap, u32)>) {
        let Some((tap, rate)) = tap else {
            self.levels.iter_mut().for_each(|l| *l = (*l - 2.5).max(-90.0));
            return;
        };
        tap.read(&mut self.re);
        self.im.fill(0.0);
        for (i, x) in self.re.iter_mut().enumerate() {
            *x *= 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos();
        }
        self.fft.run(&mut self.re, &mut self.im, false);
        let wide = rate as f32 / SIZE as f32;
        for (bar, level) in self.levels.iter_mut().enumerate() {
            let edge = |b: f32| 24.0 * 750f32.powf(b / (BARS - 1) as f32) / wide;
            let from = (edge(bar as f32 - 0.5) as usize).clamp(1, SIZE / 2 - 1);
            let to = (edge(bar as f32 + 0.5) as usize).clamp(from, SIZE / 2 - 1);
            let peak = (from..=to).map(|k| self.re[k].hypot(self.im[k])).fold(0.0, f32::max) * 4.0 / SIZE as f32;
            let db = 20.0 * peak.max(1e-6).log10();
            *level = if db > *level { *level + (db - *level) * 0.6 } else { db.max(*level - 1.6) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_its_own_bar() {
        let tap = Tap::default();
        (0..KEPT * 2).for_each(|i| tap.push((std::f32::consts::TAU * 1000.0 * i as f32 / 48e3).sin()));
        let mut spectrum = Spectrum::default();
        (0..20).for_each(|_| spectrum.listen(Some((&tap, 48_000))));
        let top = (0..BARS).max_by(|a, b| spectrum.levels[*a].total_cmp(&spectrum.levels[*b])).unwrap();
        assert!((bar_hz(top) / 1000.0).log2().abs() < 0.25 && spectrum.levels[top].abs() < 2.0, "{top} {}", spectrum.levels[top]);
        assert!(spectrum.levels[4] < -40.0);
        (0..60).for_each(|_| spectrum.listen(None));
        assert!(spectrum.settled());
    }
}
