use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

const USUAL: f64 = 1.0 / 60.0;
const SLOWEST: f64 = 1.0 / 29.0;

#[derive(Clone, Copy)]
pub(crate) struct Rhythm {
    from: Instant,
    ahead: f64,
    every: f64,
    cost: f64,
    share: f64,
    beats: f64,
    pub calm: bool,
}

impl Rhythm {
    pub fn new(share: f64) -> Self {
        let mut rhythm = Self { from: Instant::now(), ahead: 0.0, every: USUAL, cost: 0.0, share, beats: 1.0, calm: false };
        rhythm.listen();
        rhythm
    }

    pub fn listen(&mut self) {
        let mut news = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
        let (mut ticks, mut second) = (0i64, 0i64);
        let heard = unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut news).is_ok() && QueryPerformanceCounter(&mut ticks).is_ok() && QueryPerformanceFrequency(&mut second).is_ok() };
        let now = Instant::now();
        let (period, blank) = (news.qpcRefreshPeriod, news.qpcVBlank);
        if !heard || second <= 0 {
            return;
        }
        let every = period as f64 / second as f64;
        if (1.0 / 500.0..=SLOWEST).contains(&every) {
            self.every = every;
            self.from = now;
            self.ahead = (blank as i64 - ticks) as f64 / second as f64;
        }
    }

    fn most(&self) -> f64 {
        (SLOWEST / self.every).floor().max(1.0)
    }

    pub fn spent(&mut self, cost: Duration) {
        let most = self.most();
        let step = self.every * 0.02;
        self.cost += (cost.as_secs_f64().min(self.every * most) - self.cost).clamp(-step, step);
        let load = self.cost / (self.every * self.share);
        if load > self.beats || load < (self.beats - 1.0) * 0.75 {
            self.beats = load.ceil();
        }
        self.beats = self.beats.clamp(1.0, most);
    }

    pub fn next(&self, now: Instant) -> Instant {
        let since = now.saturating_duration_since(self.from).as_secs_f64();
        let near = ((since - self.ahead) / self.every).round();
        let beats = if self.calm { self.most() } else { self.beats };
        let at = self.ahead + (near + beats) * self.every;
        self.from + Duration::from_secs_f64(at.max(since))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hz: f64) -> Rhythm {
        Rhythm { from: Instant::now(), ahead: -0.004, every: 1.0 / hz, cost: 0.0, share: 0.9, beats: 1.0, calm: false }
    }

    fn settled(rhythm: &mut Rhythm, cost: f64) -> f64 {
        (0..400).for_each(|_| rhythm.spent(Duration::from_secs_f64(cost)));
        rhythm.beats
    }

    #[test]
    fn it_keeps_the_screens_beat_even_when_it_wakes_late() {
        for hz in [59.94, 60.0, 75.0, 144.0, 240.0] {
            let rhythm = at(hz);
            let mut now = rhythm.next(rhythm.from);
            let begun = now;
            for i in 0..600 {
                now = rhythm.next(now + Duration::from_secs_f64((i % 4) as f64 * 0.1 / hz));
            }
            let seen = 600.0 / (now - begun).as_secs_f64();
            assert!((seen - hz).abs() < 0.05, "{hz}: {seen}");
        }
    }

    #[test]
    fn heavy_frames_take_whole_beats_and_never_fall_under_thirty() {
        for (hz, cost, beats) in [(60.0, 0.004, 1.0), (60.0, 0.0145, 1.0), (60.0, 0.016, 2.0), (60.0, 0.09, 2.0), (144.0, 0.009, 2.0), (144.0, 0.09, 4.0), (30.0, 0.09, 1.0)] {
            assert_eq!(settled(&mut at(hz), cost), beats, "{hz} {cost}");
        }
    }

    #[test]
    fn calm_stays_near_thirty_on_any_screen() {
        for (hz, seen) in [(60.0, 30.0), (75.0, 37.5), (144.0, 36.0), (30.0, 30.0)] {
            let mut rhythm = at(hz);
            rhythm.calm = true;
            let now = rhythm.next(rhythm.from);
            assert!((1.0 / (rhythm.next(now) - now).as_secs_f64() - seen).abs() < 0.1, "{hz}");
        }
    }

    #[test]
    fn it_does_not_waver_between_two_speeds() {
        let mut rhythm = at(60.0);
        for (cost, beats) in [(0.0155, 2.0), (0.0145, 2.0), (0.008, 1.0), (0.0145, 1.0)] {
            assert_eq!(settled(&mut rhythm, cost), beats, "{cost}");
        }
    }

    #[test]
    fn a_few_slow_frames_do_not_slow_it_down() {
        let mut rhythm = at(60.0);
        for i in 0..600 {
            rhythm.spent(Duration::from_secs_f64(if i % 5 == 0 { 0.03 } else { 0.009 }));
            assert_eq!(rhythm.beats, 1.0, "{i}");
        }
    }

    #[test]
    #[ignore]
    fn it_hears_this_screen() {
        let mut rhythm = Rhythm::new(0.9);
        let before = rhythm.next(Instant::now());
        std::thread::sleep(Duration::from_millis(1500));
        rhythm.listen();
        let beats = (rhythm.next(Instant::now()) - before).as_secs_f64() / rhythm.every;
        println!("{:.3} Hz, desfase {:.3}", 1.0 / rhythm.every, beats - beats.round());
    }
}
