use super::bars;
use crate::audio::stage::dsp::Fft;
use std::f32::consts::TAU;
use std::sync::OnceLock;

pub const RATE: u32 = 22_050;
const FRAME: usize = 1024;
const HOP: usize = 256;
const BINS: usize = FRAME / 2 + 1;
pub const FPS: f32 = RATE as f32 / HOP as f32;
const AUDIBLE: f32 = 0.35;
const WEIGHTS: [f32; 4] = [1.0, 0.8, 0.55, 0.2];
const EDGES: [f32; 3] = [160.0, 600.0, 3000.0];
const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vibe {
    pub energy: f32,
    pub dance: f32,
    pub bass: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Rhythm {
    pub ms: f64,
    pub bpm: Option<f32>,
    pub sure: f32,
    pub beats: Vec<f64>,
    pub bars: Vec<usize>,
    pub sections: Vec<usize>,
    pub key: Option<(usize, bool)>,
    pub key_sure: f32,
    pub starts: f64,
    pub ends: f64,
    pub energy: Vec<f32>,
    pub bass: Vec<f32>,
    pub vocal: Vec<f32>,
    pub vibe: Vibe,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub first: f64,
    pub period: f64,
}

impl Grid {
    pub fn snap(&self, ms: f64) -> f64 {
        self.first + ((ms - self.first) / self.period).round() * self.period
    }
}

impl Rhythm {
    pub fn steady(&self) -> bool {
        self.bpm.is_some() && self.sure >= 0.35 && self.beats.len() >= 16
    }

    pub fn bar_starts(&self) -> Vec<f64> {
        self.bars.iter().filter_map(|b| self.beats.get(*b).copied()).collect()
    }

    pub fn phrase(&self, bar: usize) -> u8 {
        let level = |bars: usize| match bars {
            b if b.is_multiple_of(8) => 8,
            b if b.is_multiple_of(4) => 4,
            b if b.is_multiple_of(2) => 2,
            _ => 1,
        };
        let before = self.sections.iter().rfind(|s| **s <= bar).copied().unwrap_or(0);
        let after = self.sections.iter().find(|s| **s > bar);
        level(bar - before).max(after.map_or(0, |s| level(s - bar)))
    }

    fn around(values: &[f32], ms: f64, window: f64) -> f32 {
        if values.is_empty() {
            return 0.5;
        }
        let at = |ms: f64| ((ms / 1000.0).max(0.0) as usize).min(values.len() - 1);
        let part = &values[at(ms - window / 2.0)..=at(ms + window / 2.0)];
        part.iter().sum::<f32>() / part.len() as f32
    }

    pub fn energy_at(&self, ms: f64, window: f64) -> f32 {
        Self::around(&self.energy, ms, window)
    }

    pub fn bass_at(&self, ms: f64) -> f32 {
        Self::around(&self.bass, ms, 4000.0)
    }

    pub fn heard_seconds(&self, from: f64, to: f64) -> f32 {
        let at = |ms: f64| ((ms / 1000.0).max(0.0) as usize).min(self.energy.len());
        let (a, b) = (at(from), at(to));
        if b <= a { 0.0 } else { self.energy[a..b].iter().filter(|e| **e >= AUDIBLE).count() as f32 }
    }

    pub fn grid(&self, ms: f64) -> Option<Grid> {
        const SPAN: usize = 12;
        if self.beats.len() < 4 {
            return None;
        }
        let near = self.beats.partition_point(|b| *b < ms);
        let near = if near > 0 && (near == self.beats.len() || ms - self.beats[near - 1] < self.beats[near] - ms) { near - 1 } else { near };
        let (from, to) = (near.saturating_sub(SPAN), (near + SPAN).min(self.beats.len() - 1));
        let part = &self.beats[from..=to];
        let count = part.len() as f64;
        if part.len() < 4 {
            return None;
        }
        let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
        for (i, y) in part.iter().enumerate() {
            let x = i as f64;
            (sx, sy, sxx, sxy) = (sx + x, sy + y, sxx + x * x, sxy + x * y);
        }
        let period = (count * sxy - sx * sy) / (count * sxx - sx * sx);
        (period > 200.0 && period < 1500.0).then(|| Grid { first: (sy - period * sx) / count, period })
    }
}

pub fn key_distance(a: Option<(usize, bool)>, b: Option<(usize, bool)>) -> Option<u32> {
    let wheel = |(root, minor): (usize, bool)| ((if minor { (root + 3) % 12 } else { root }) * 7 % 12, minor);
    let (a, b) = (wheel(a?), wheel(b?));
    let ring = a.0.abs_diff(b.0);
    let ring = ring.min(12 - ring) as u32;
    Some(if a.1 == b.1 { ring } else if ring == 0 { 1 } else { ring + 1 })
}

struct Tables {
    window: Vec<f32>,
    band: Vec<usize>,
    band_bins: [f32; 4],
    pitch: Vec<Option<usize>>,
}

fn bin_of(hz: f32) -> usize {
    (hz * FRAME as f32 / RATE as f32).round() as usize
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let hz = |bin: usize| bin as f32 * RATE as f32 / FRAME as f32;
        let band: Vec<usize> = (0..BINS).map(|b| EDGES.iter().position(|e| hz(b) < *e).unwrap_or(3)).collect();
        let band_bins = std::array::from_fn(|k| band[1..].iter().filter(|b| **b == k).count().max(1) as f32);
        let note = |hz: f32| (69.0 + 12.0 * (hz / 440.0).log2()).round().rem_euclid(12.0) as usize;
        let pitch = (0..BINS).map(|b| (55.0..=5000.0).contains(&hz(b)).then(|| note(hz(b)))).collect();
        Tables { window: (0..FRAME).map(|i| 0.5 - 0.5 * (TAU * i as f32 / (FRAME - 1) as f32).cos()).collect(), band, band_bins, pitch }
    })
}

#[derive(Default)]
pub struct Heard {
    pub flux: Vec<f32>,
    pub rms: Vec<f32>,
    pub low: Vec<f32>,
    pub centroid: Vec<f32>,
    pub kick: Vec<f32>,
    pub snap: Vec<f32>,
    pub chroma: Vec<[f32; 12]>,
    lead: Vec<f32>,
    share: Vec<f32>,
    tonal: Vec<f32>,
}

pub struct Listener {
    fft: Fft,
    waiting: Vec<f32>,
    before: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    total: u64,
    chroma: [f32; 12],
    heard: Heard,
}

impl Default for Listener {
    fn default() -> Self {
        Self {
            fft: Fft::new(FRAME),
            waiting: Vec::new(),
            before: vec![0.0; BINS],
            re: vec![0.0; FRAME],
            im: vec![0.0; FRAME],
            total: 0,
            chroma: [0.0; 12],
            heard: Heard::default(),
        }
    }
}

impl Listener {
    pub fn feed(&mut self, stereo: &[f32]) {
        self.total += (stereo.len() / 2) as u64;
        self.waiting.extend(stereo.chunks_exact(2).map(|f| (f[0] + f[1]) * 0.5));
        let mut at = 0;
        while self.waiting.len() - at >= FRAME {
            self.frame(at);
            at += HOP;
        }
        self.waiting.drain(..at);
    }

    fn frame(&mut self, at: usize) {
        let t = tables();
        let mut power = 0.0f32;
        for i in 0..FRAME {
            let x = self.waiting[at + i];
            power += x * x;
            self.re[i] = x * t.window[i];
        }
        self.im.fill(0.0);
        self.fft.run(&mut self.re, &mut self.im, false);
        let (low_to, voice, harmony) = (bin_of(150.0), bin_of(1000.0)..=bin_of(4000.0), bin_of(300.0));
        let mut rise = [0.0f32; 4];
        let mut chroma = [0.0f32; 12];
        let (mut low, mut whole, mut weighted, mut lead, mut logs) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for bin in 1..BINS {
            let square = self.re[bin] * self.re[bin] + self.im[bin] * self.im[bin];
            let size = square.sqrt();
            let pressed = (1000.0 * size).ln_1p();
            rise[t.band[bin]] += (pressed - self.before[bin]).max(0.0);
            self.before[bin] = pressed;
            whole += square;
            weighted += square * bin as f32;
            if bin <= low_to {
                low += square;
            }
            if voice.contains(&bin) {
                lead += square;
                logs += (square + 1e-10).ln();
            }
            if let Some(note) = t.pitch[bin] {
                self.chroma[note] += size;
                if bin >= harmony {
                    chroma[note] += size;
                }
            }
        }
        let per = |k: usize| rise[k] / t.band_bins[k];
        let h = &mut self.heard;
        h.flux.push((0..4).map(|k| WEIGHTS[k] * per(k)).sum());
        h.kick.push(per(0));
        h.snap.push(0.5 * (per(2) + per(3)));
        h.chroma.push(chroma);
        h.rms.push((power / FRAME as f32).sqrt());
        h.low.push(if whole > 0.0 { low / whole } else { 0.0 });
        h.centroid.push(if whole > 0.0 { weighted / whole * RATE as f32 / FRAME as f32 } else { 0.0 });
        h.lead.push(lead);
        h.share.push(if whole > 0.0 { lead / whole } else { 0.0 });
        let bins = voice.count() as f32;
        h.tonal.push(if lead > 0.0 { 1.0 - ((logs / bins).exp() / (lead / bins)).clamp(0.0, 1.0) } else { 0.0 });
    }

    pub fn finish(self) -> Option<Rhythm> {
        let h = self.heard;
        if (h.flux.len() as f32) < FPS * 8.0 {
            return None;
        }
        let ms = self.total as f64 * 1000.0 / RATE as f64;
        let (onset, usual) = onsets(&h.flux);
        let tempo = tempo(&onset);
        let beats = tempo.map(|t| beats(&onset, t.0)).unwrap_or_default();
        let frames: Vec<usize> = beats.iter().map(|b| frame_at(*b)).collect();
        let (bars, sections) = bars::find(&frames, &onset, &h);
        let (key, key_sure) = key(&self.chroma);
        let floor = h.rms.iter().copied().fold(0.0, f32::max) * 0.0056;
        let first = h.rms.iter().position(|r| *r > floor).unwrap_or(0);
        let last = h.rms.iter().rposition(|r| *r > floor).unwrap_or(first);
        let (energy, bass) = curves(&h);
        let pulse = pulse(&frames, &onset);
        let sure = tempo.map_or(0.0, |t| t.1);
        let vibe = Vibe { energy: overall(&h.rms, &onset, usual), dance: (sure * 0.7 + pulse * 0.3).clamp(0.0, 1.0), bass: loud_average(&bass, &energy) };
        Some(Rhythm {
            ms,
            bpm: tempo.map(|t| t.0),
            sure,
            beats,
            bars,
            sections,
            key,
            key_sure,
            starts: ms_at(first as f32).max(0.0) * f64::from(u8::from(first > 0)),
            ends: ms_at(last as f32 + 1.0).min(ms),
            vocal: vocal(&h),
            energy,
            bass,
            vibe,
        })
    }
}

fn ms_at(frame: f32) -> f64 {
    (f64::from(frame) * HOP as f64 + FRAME as f64 * 0.77) * 1000.0 / RATE as f64
}

fn frame_at(ms: f64) -> usize {
    ((ms * RATE as f64 / 1000.0 - FRAME as f64 * 0.77) / HOP as f64).round().max(0.0) as usize
}

fn onsets(raw: &[f32]) -> (Vec<f32>, f32) {
    let half = (FPS / 2.0).round() as usize;
    let mut sums = vec![0.0f64; raw.len() + 1];
    for (i, x) in raw.iter().enumerate() {
        sums[i + 1] = sums[i] + f64::from(*x);
    }
    let mut out: Vec<f32> = (0..raw.len())
        .map(|i| {
            let (from, to) = (i.saturating_sub(half), (i + half).min(raw.len()));
            (raw[i] - ((sums[to] - sums[from]) / (to - from) as f64) as f32).max(0.0)
        })
        .collect();
    let mut sorted = out.clone();
    sorted.sort_by(f32::total_cmp);
    let peak = sorted[((sorted.len() as f32 * 0.995) as usize).min(sorted.len() - 1)];
    if peak > 0.0 {
        out.iter_mut().for_each(|x| *x = (*x / peak).min(1.0));
    }
    let top = sorted.last().copied().unwrap_or(0.0);
    (out, if top > 0.0 { peak / top } else { 1.0 })
}

fn peak_shift(a: f32, b: f32, c: f32) -> f32 {
    let bend = a - 2.0 * b + c;
    if bend < 0.0 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 }
}

fn tempo(onset: &[f32]) -> Option<(f32, f32)> {
    let low = (0.3 * FPS).round() as usize;
    let high = (FPS.round() as usize).min(onset.len() / 3);
    if high <= low + 2 {
        return None;
    }
    let likeness = |lag: usize| onset.iter().zip(&onset[lag..]).map(|(a, b)| a * b).sum::<f32>() / (onset.len() - lag) as f32;
    let curve: Vec<f32> = (low - 1..=high + 1).map(likeness).collect();
    let of = |lag: usize| curve[lag + 1 - low];
    let score = |lag: usize| of(lag) * (-0.5 * ((60.0 * FPS / lag as f32 / 120.0).log2() / 0.9).powi(2)).exp();
    let best = (low..=high).max_by(|a, b| score(*a).total_cmp(&score(*b)))?;
    if score(best) <= 0.0 {
        return None;
    }
    let mut bpm = 60.0 * FPS / (best as f32 + peak_shift(of(best - 1), of(best), of(best + 1)));
    while bpm < 78.0 {
        bpm *= 2.0;
    }
    while bpm > 168.0 {
        bpm /= 2.0;
    }
    let mean = (low..=high).map(of).sum::<f32>() / (high - low + 1) as f32;
    Some((bpm, if mean > 0.0 { ((of(best) / mean - 1.2) / 2.5).clamp(0.0, 1.0) } else { 0.0 }))
}

fn beats(onset: &[f32], bpm: f32) -> Vec<f64> {
    let period = 60.0 * FPS / bpm;
    let (longest, shortest) = ((2.0 * period).round() as usize, ((period / 2.0).round() as usize).max(1));
    let cost: Vec<f32> = (0..=longest).map(|d| if d == 0 { 0.0 } else { -400.0 * (d as f32 / period).ln().powi(2) }).collect();
    let mean = onset.iter().sum::<f32>() / onset.len() as f32;
    let wide = (onset.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / onset.len() as f32).sqrt().max(1e-6);
    let mut score = vec![0.0f32; onset.len()];
    let mut back = vec![usize::MAX; onset.len()];
    for t in 0..onset.len() {
        let mut best = (0.0f32, usize::MAX);
        if t >= shortest {
            for from in t.saturating_sub(longest)..=t - shortest {
                let now = score[from] + cost[t - from];
                if now > best.0 {
                    best = (now, from);
                }
            }
        }
        (score[t], back[t]) = (onset[t] / wide + best.0, best.1);
    }
    let from = onset.len().saturating_sub(period.round() as usize);
    let Some(mut at) = (from..onset.len()).max_by(|a, b| score[*a].total_cmp(&score[*b])) else { return Vec::new() };
    let mut found = Vec::new();
    loop {
        let side = |i: Option<usize>| i.and_then(|i| onset.get(i)).copied().unwrap_or(0.0);
        found.push(ms_at(at as f32 + peak_shift(side(at.checked_sub(1)), onset[at], side(Some(at + 1)))));
        if back[at] == usize::MAX {
            break;
        }
        at = back[at];
    }
    found.reverse();
    found
}

fn pulse(frames: &[usize], onset: &[f32]) -> f32 {
    if frames.is_empty() {
        return 0.0;
    }
    let on = frames.iter().map(|f| onset[(*f).min(onset.len() - 1)]).sum::<f32>() / frames.len() as f32;
    let all = (onset.iter().sum::<f32>() / onset.len() as f32).max(1e-4);
    ((on / all - 1.0) / 3.0).clamp(0.0, 1.0)
}

fn key(chroma: &[f32; 12]) -> (Option<(usize, bool)>, f32) {
    let mean = chroma.iter().sum::<f32>() / 12.0;
    if mean <= 0.0 {
        return (None, 0.0);
    }
    let mut best = (-1.0f32, None);
    for root in 0..12 {
        for (minor, shape) in [(false, &MAJOR), (true, &MINOR)] {
            let middle = shape.iter().sum::<f32>() / 12.0;
            let (mut xy, mut xx, mut yy) = (0.0f32, 0.0f32, 0.0f32);
            for i in 0..12 {
                let (x, y) = (chroma[(i + root) % 12] - mean, shape[i] - middle);
                (xy, xx, yy) = (xy + x * y, xx + x * x, yy + y * y);
            }
            let score = if xx * yy > 0.0 { xy / (xx * yy).sqrt() } else { 0.0 };
            if score > best.0 {
                best = (score, Some((root, minor)));
            }
        }
    }
    (best.1, best.0.clamp(0.0, 1.0))
}

fn seconds(frames: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
    let count = ((frames as f32 / FPS) as usize).max(1);
    (0..count).map(move |s| {
        let at = |s: usize| ((s as f32 * FPS) as usize).min(frames);
        at(s)..at(s + 1)
    })
}

fn curves(h: &Heard) -> (Vec<f32>, Vec<f32>) {
    let mean = |v: &[f32], r: &std::ops::Range<usize>| v[r.clone()].iter().sum::<f32>() / r.len().max(1) as f32;
    let db: Vec<f32> = seconds(h.rms.len()).map(|r| 10.0 * (h.rms[r.clone()].iter().map(|x| x * x).sum::<f32>() / r.len().max(1) as f32 + 1e-12).log10()).collect();
    let bass = seconds(h.rms.len()).map(|r| (mean(&h.low, &r) * 2.5).clamp(0.0, 1.0)).collect();
    let peak = db.iter().copied().fold(f32::MIN, f32::max);
    (db.iter().map(|d| ((d - (peak - 24.0)) / 24.0).clamp(0.0, 1.0)).collect(), bass)
}

fn spread(values: &[f32]) -> Vec<f32> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    let at = |share: f32| sorted[((sorted.len() as f32 * share) as usize).min(sorted.len() - 1)];
    let (low, high) = (at(0.2), at(0.95));
    values.iter().map(|v| if high - low > 1e-6 { ((v - low) / (high - low)).clamp(0.0, 1.0) } else { 0.0 }).collect()
}

fn vocal(h: &Heard) -> Vec<f32> {
    let peak = h.rms.iter().copied().fold(1e-6, f32::max);
    let mean = |v: &[f32], r: &std::ops::Range<usize>| v[r.clone()].iter().sum::<f32>() / r.len().max(1) as f32;
    let each = |f: &dyn Fn(std::ops::Range<usize>) -> f32| spread(&seconds(h.rms.len()).map(f).collect::<Vec<f32>>());
    let lead = each(&|r| 10.0 * (mean(&h.lead, &r) + 1e-12).log10());
    let share = each(&|r| mean(&h.share, &r));
    let tonal = each(&|r| mean(&h.tonal, &r));
    let loud: Vec<bool> = seconds(h.rms.len()).map(|r| h.rms[r].iter().any(|x| *x >= peak * 0.03)).collect();
    let raw: Vec<f32> = (0..lead.len()).map(|s| if loud[s] { 0.45 * lead[s] + 0.35 * share[s] + 0.2 * tonal[s] } else { 0.0 }).collect();
    (0..raw.len()).map(|s| ((raw[s.saturating_sub(1)] + 2.0 * raw[s] + raw[(s + 1).min(raw.len() - 1)]) / 4.0).clamp(0.0, 1.0)).collect()
}

fn overall(rms: &[f32], onset: &[f32], usual: f32) -> f32 {
    let mut sorted = rms.to_vec();
    sorted.sort_by(f32::total_cmp);
    let loud = &sorted[(sorted.len() as f32 * 0.4) as usize..];
    let square = loud.iter().map(|x| x * x).sum::<f32>() / loud.len().max(1) as f32;
    let loudness = ((10.0 * (square + 1e-12).log10() + 30.0) / 22.0).clamp(0.0, 1.0);
    let busy = (onset.iter().filter(|x| **x * usual > 0.3).count() as f32 / (onset.len() as f32 / FPS) / 6.0).clamp(0.0, 1.0);
    (loudness * 0.65 + busy * 0.35).clamp(0.0, 1.0)
}

fn loud_average(values: &[f32], loudness: &[f32]) -> f32 {
    let loud: Vec<f32> = values.iter().zip(loudness).filter(|(_, l)| **l > 0.5).map(|(v, _)| *v).collect();
    let of = if loud.is_empty() { values } else { &loud };
    if of.is_empty() { 0.5 } else { of.iter().sum::<f32>() / of.len() as f32 }
}
