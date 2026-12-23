use super::rhythm::Heard;

const THREE: f32 = 0.35;
const BACKBEAT: f32 = 0.6;
const TEXTURE: f32 = 0.5;
const ACCENT: f32 = 0.3;
const JUMP: f32 = 8.0;
const CHANGE: f32 = 2.5;
const FLOORS: [f32; 4] = [1.0, 0.02, 150.0, 0.02];

#[derive(Clone, Copy, Default)]
struct Beat {
    kick: f32,
    snap: f32,
    accent: f32,
    power: f32,
    low: f32,
    bright: f32,
    busy: f32,
    chroma: [f32; 12],
}

impl Beat {
    fn sound(&self) -> [f32; 4] {
        [10.0 * (self.power + 1e-12).log10(), self.low, self.bright, self.busy]
    }
}

pub fn find(frames: &[usize], onset: &[f32], h: &Heard) -> (Vec<usize>, Vec<usize>) {
    if frames.len() < 8 || h.rms.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut gaps: Vec<usize> = frames.windows(2).map(|w| w[1].saturating_sub(w[0])).collect();
    gaps.sort_unstable();
    let period = gaps[gaps.len() / 2].max(1) as f32;
    let beats = gather(frames, period, onset, h);
    let place = places(frames, period, &beats);
    let bars: Vec<usize> = (0..place.len()).filter(|i| place[*i] == 0).collect();
    let sections = sections(&bars, &beats);
    (bars, sections)
}

fn gather(frames: &[usize], period: f32, onset: &[f32], h: &Heard) -> Vec<Beat> {
    let last = h.rms.len() - 1;
    let near = |v: &[f32], at: usize| v[at.saturating_sub(2)..=(at + 2).min(last)].iter().copied().fold(0.0, f32::max);
    let one = |i: usize| {
        let at = frames[i].min(last);
        let until = frames.get(i + 1).copied().unwrap_or((at as f32 + period).round() as usize).clamp(at + 1, last + 1);
        let accent = (at.saturating_sub(1)..=(at + 4).min(last)).map(|f| h.rms[f] * h.low[f].sqrt()).fold(0.0, f32::max);
        let mut beat = Beat { kick: near(&h.kick, at), snap: near(&h.snap, at), accent, ..Beat::default() };
        let count = (until - at) as f32;
        for f in at..until {
            beat.power += h.rms[f] * h.rms[f] / count;
            beat.low += h.low[f] / count;
            beat.bright += h.centroid[f] / count;
            beat.busy += onset[f] / count;
            for k in 0..12 {
                beat.chroma[k] += h.chroma[f][k];
            }
        }
        beat
    };
    (0..frames.len()).map(one).collect()
}

fn places(frames: &[usize], period: f32, beats: &[Beat]) -> Vec<usize> {
    let n = beats.len();
    let harmony = harmony(beats);
    let sounds: Vec<[f32; 4]> = beats.iter().map(Beat::sound).collect();
    let change = changes(&sounds);
    let texture = |i: usize| if change[i] >= CHANGE && peaks(&change, i) { (change[i] - 1.5).min(6.0) } else { 0.0 };
    let mean = |f: fn(&Beat) -> f32| beats.iter().map(f).sum::<f32>() / n as f32;
    let drums = 2.0 / (mean(|b| b.kick) + mean(|b| b.snap)).max(1e-6);
    let accents = 1.0 / mean(|b| b.accent).max(1e-9);
    let fit = |i: usize| {
        let back = ((beats[i].kick - beats[i].snap) * drums).clamp(-2.0, 2.0) * BACKBEAT;
        let one = harmony[i] + TEXTURE * texture(i) + ACCENT * beats[i].accent * accents;
        [one + back, -back, THREE * harmony[i] + back, -back]
    };
    let mut score = fit(0);
    let mut from = vec![[0usize; 4]; n];
    for i in 1..n {
        let step = ((frames[i].saturating_sub(frames[i - 1])) as f32 / period).round().max(1.0) as usize;
        let leader = (0..4).max_by(|a, b| score[*a].total_cmp(&score[*b])).unwrap_or(0);
        let jump = score[leader] - JUMP;
        let now = fit(i);
        let mut next = [0.0f32; 4];
        for k in 0..4 {
            let was = (k + 4 - step % 4) % 4;
            let kept = score[was] >= jump;
            next[k] = if kept { score[was] } else { jump } + now[k];
            from[i][k] = if kept { was } else { leader };
        }
        score = next;
    }
    let mut state = (0..4).max_by(|a, b| score[*a].total_cmp(&score[*b])).unwrap_or(0);
    let mut out = vec![0; n];
    for i in (0..n).rev() {
        out[i] = state;
        state = from[i][state];
    }
    out
}

fn harmony(beats: &[Beat]) -> Vec<f32> {
    let n = beats.len();
    let rooted: Vec<[f32; 12]> = beats.iter().map(|b| b.chroma.map(f32::sqrt)).collect();
    let mut change = vec![0.0f32; n];
    for i in 2..n.saturating_sub(1) {
        let (mut dot, mut aa, mut bb) = (0.0f32, 0.0f32, 0.0f32);
        for k in 0..12 {
            let (a, b) = (rooted[i - 2][k] + rooted[i - 1][k], rooted[i][k] + rooted[i + 1][k]);
            (dot, aa, bb) = (dot + a * b, aa + a * a, bb + b * b);
        }
        change[i] = if aa * bb > 0.0 { 1.0 - dot / (aa * bb).sqrt() } else { 0.0 };
    }
    let usual = (change.iter().sum::<f32>() / n as f32).max(0.03);
    change.iter().map(|c| c / usual).collect()
}

fn changes(series: &[[f32; 4]]) -> Vec<f32> {
    let n = series.len();
    let mut change = vec![0.0f32; n];
    for k in 0..4 {
        let mean = series.iter().map(|s| s[k]).sum::<f32>() / n as f32;
        let wide = (series.iter().map(|s| (s[k] - mean).powi(2)).sum::<f32>() / n as f32).sqrt().max(FLOORS[k]);
        for (i, change) in change.iter_mut().enumerate() {
            let w = 4.min(i).min(n - i);
            if w >= 2 {
                let of = |r: std::ops::Range<usize>| series[r].iter().map(|s| s[k]).sum::<f32>() / w as f32;
                *change += (of(i..i + w) - of(i - w..i)).abs() / wide;
            }
        }
    }
    change
}

fn peaks(values: &[f32], at: usize) -> bool {
    values[at.saturating_sub(2)..=(at + 2).min(values.len() - 1)].iter().all(|v| *v <= values[at])
}

fn sections(bars: &[usize], beats: &[Beat]) -> Vec<usize> {
    if bars.len() < 8 {
        return Vec::new();
    }
    let sounds: Vec<[f32; 4]> = (0..bars.len())
        .map(|b| {
            let to = bars.get(b + 1).copied().unwrap_or((bars[b] + 4).min(beats.len()));
            let part = &beats[bars[b]..to];
            let mean = |f: fn(&Beat) -> f32| part.iter().map(f).sum::<f32>() / part.len().max(1) as f32;
            Beat { power: mean(|b| b.power), low: mean(|b| b.low), bright: mean(|b| b.bright), busy: mean(|b| b.busy), ..Beat::default() }.sound()
        })
        .collect();
    let change = changes(&sounds);
    let mut order: Vec<usize> = (2..=bars.len() - 2).filter(|b| change[*b] >= CHANGE && peaks(&change, *b)).collect();
    order.sort_by(|a, b| change[*b].total_cmp(&change[*a]));
    let mut picked: Vec<usize> = Vec::new();
    for b in order {
        if picked.iter().all(|p| p.abs_diff(b) >= 4) {
            picked.push(b);
        }
    }
    picked.sort_unstable();
    picked
}
