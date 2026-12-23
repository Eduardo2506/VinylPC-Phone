use super::rhythm::{key_distance, Grid, Rhythm};
use super::style::{yield_voices, Shape, Style, Use, STYLES};
use super::Taste;

pub const LEAD: f64 = 30_000.0;
const ENTRY: f64 = 120_000.0;
const CLASH: f32 = 0.35;
const YIELD: f32 = 0.3;
const OVERLAP: f64 = 16_000.0;
const CALM_OVERLAP: f64 = 24_000.0;
const LOOSE_OVERLAP: f64 = 8_500.0;
const LEAST: f64 = 3_500.0;
const LEAST_FAST: f64 = 6_000.0;
const LEAST_BLEND: f64 = 4_800.0;
const SKIPPED: f32 = 12.0;
const SHARP: f32 = 0.3;
const CALM: f32 = 0.45;
const LEAN: f32 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub style: Style,
    pub quick: bool,
    pub length: f32,
    pub swap: f32,
    pub out_start: f64,
    pub out_beat: f64,
    pub in_cue: f64,
    pub in_beat: f64,
    pub out_speed: f32,
    pub matched: bool,
    pub yields: f32,
}

impl Plan {
    pub fn in_at(&self, beat: f64) -> f64 {
        self.in_cue + (beat - f64::from(self.swap)) * self.in_beat
    }

    pub fn out_at(&self, beat: f64) -> f64 {
        self.out_start + beat * self.out_beat
    }

    pub fn heard_from(&self) -> f32 {
        if self.style.at_end() { self.length } else { 0.0 }
    }

    pub fn in_speed(&self) -> f32 {
        if self.matched { (self.in_beat / self.out_beat) as f32 * self.out_speed } else { 1.0 }
    }

    pub fn shapes(&self, beat: f32) -> (Shape, Shape) {
        let mut out = self.style.leaving(beat, self.length, self.swap, self.quick);
        let mut inc = self.style.coming(beat, self.length, self.swap);
        yield_voices(&mut out, true, beat, self.length, self.swap, self.yields);
        yield_voices(&mut inc, false, beat, self.length, self.swap, self.yields);
        (out, inc)
    }
}

#[derive(Clone, Copy)]
pub struct Song<'a> {
    pub ms: f64,
    pub rhythm: Option<&'a Rhythm>,
}

impl Song<'_> {
    pub fn real_end(&self) -> f64 {
        self.rhythm.filter(|r| r.ends > self.ms / 2.0).map_or(self.ms, |r| r.ends.min(self.ms))
    }

    fn voice(&self, ms: f64) -> f32 {
        match self.rhythm.map(|r| &r.vocal).filter(|v| !v.is_empty()) {
            Some(v) if ms >= 0.0 => v.get((ms / 1000.0) as usize).map_or(0.0, |x| x * 0.85),
            Some(_) => 0.0,
            None => 0.35,
        }
    }

    fn sings(&self, from: f64, to: f64) -> f32 {
        let count = (((to - from) / 500.0).max(0.0) as usize) + 1;
        (0..count).map(|i| self.voice(from + i as f64 * 500.0)).sum::<f32>() / count as f32
    }
}

#[derive(Clone, Copy)]
struct Tempo {
    factor: f64,
    beat: f64,
}

fn tempos(out: &Rhythm, inc: Option<&Rhythm>, up: f32) -> Option<Tempo> {
    let inc = inc.filter(|i| i.steady())?;
    let (a, b) = (f64::from(out.bpm?), f64::from(inc.bpm?));
    let most = 1.0 + f64::from(up);
    [1.0, 2.0, 0.5].into_iter().find(|f| (1.0 / most..=most).contains(&(a / (b * f)))).map(|factor| Tempo { factor, beat: 60_000.0 / (b * factor) })
}

fn matched(inc: &Rhythm, landing: f64, tempo: Tempo, out_beat: f64, up: f32) -> Option<(f64, f32)> {
    let beat = inc.grid(landing)?.period / tempo.factor;
    let ratio = beat / out_beat;
    let most = f64::from(up) + 1e-6;
    if (ratio - 1.0).abs() < 0.003 {
        return Some((beat, 1.0));
    }
    if ratio > 1.0 {
        return (ratio - 1.0 <= most).then_some((beat, 1.0));
    }
    (1.0 / ratio - 1.0 <= most).then_some((beat, (1.0 / ratio) as f32))
}

fn fits(length: u32, ms: f64, matched: bool, calm: bool, taste: &Taste) -> bool {
    let longest = if !matched { LOOSE_OVERLAP } else if calm { CALM_OVERLAP } else { OVERLAP } * f64::from(taste.scale);
    let counted = if 60_000.0 * f64::from(length) / ms >= 140.0 { LEAST_FAST } else { LEAST };
    let shortest = if taste.always { counted.max(LEAST_BLEND) } else { counted };
    (shortest..=longest.max(shortest * 1.35)).contains(&ms) && (length < 32 || calm || taste.scale > 1.2)
}

fn alike(out: &Rhythm, inc: Option<&Rhythm>, matches: bool, keys: Option<u32>) -> f32 {
    let Some(inc) = inc.filter(|_| matches) else { return 0.0 };
    let energy = 1.0 - ((inc.vibe.energy - out.vibe.energy).abs() / 0.35).min(1.0);
    let key = match keys {
        None => 0.6,
        Some(0 | 1) => 1.0,
        Some(2) => 0.5,
        _ => 0.0,
    };
    let bass = 1.0 - (inc.vibe.bass - out.vibe.bass).abs().min(1.0);
    energy * 0.35 + out.vibe.dance.min(inc.vibe.dance) * 0.3 + key * 0.25 + bass * 0.1
}

struct Pair<'a> {
    out: Song<'a>,
    inc: Song<'a>,
    rhythm: &'a Rhythm,
    end: f64,
    tempo: Option<Tempo>,
    keys: Option<u32>,
    voices: f32,
}

impl Pair<'_> {
    fn clash(&self) -> bool {
        self.keys.is_some_and(|k| k >= 3)
    }

    fn lean(&self) -> Style {
        let tenth = |r: Option<&Rhythm>| r.and_then(|r| r.bpm).map_or(0, |b| (b * 10.0).round() as u32);
        let key = |r: Option<&Rhythm>| r.and_then(|r| r.key).map_or(0, |(k, m)| (k * 2 + usize::from(m)) as u32);
        let parts = [tenth(Some(self.rhythm)), tenth(self.inc.rhythm), key(Some(self.rhythm)), key(self.inc.rhythm)];
        let hash = parts.iter().fold(17u32, |h, p| h.wrapping_mul(31).wrapping_add(*p));
        [Style::Filter, Style::Silk, Style::Echo][hash as usize % 3]
    }

    fn fit(&self, style: Style) -> f32 {
        use Style::*;
        let (out, inc) = (&self.rhythm.vibe, self.inc.rhythm.map(|r| r.vibe));
        let ending = self.rhythm.energy_at(self.end - 10_000.0, 16_000.0);
        let into = inc.map_or(0.5, |v| v.energy);
        let delta = into - out.energy;
        if (style.used() == Use::Lift && delta < SHARP) || (style.used() == Use::Fall && -delta < SHARP) {
            return -10.0;
        }
        let dance = out.dance.min(inc.map_or(0.4, |v| v.dance));
        let calm = 1.0 - out.energy.max(into);
        let loose = if self.tempo.is_none() { 1.0 } else { 0.0 };
        let clash = if self.clash() { 1.0 } else { 0.0 };
        let mut score = match style {
            Silk => 0.55 + dance * 0.3 + calm * 0.2 + loose * 0.25,
            BassSwap => 0.4 + dance * 1.4 + out.bass * 0.4,
            Filter => 0.5 + dance * 0.2 + loose * 0.3 + clash * 0.3,
            Echo => 0.38 + loose * 0.3 + (-delta).max(0.0) * 0.4,
            Handoff => -0.5 + loose * 0.3,
            DropCut => 0.1 + dance * 0.9 + into * 0.5 + delta.max(0.0) * 0.4,
            Harmonic => 0.2 + if self.keys.is_some_and(|k| k <= 1) { 1.1 } else { -0.8 } + dance * 0.3,
            FarAway => 0.05 + self.voices * 1.5 + calm * 0.5 + (1.0 - dance) * 0.2,
            Dampen => 0.05 + self.voices * 1.4 + dance * 0.1,
            HighPass => 0.3 + delta * 1.4 + dance * 0.3,
            Backspin => 0.2 + out.energy * 0.5 + delta * 0.6,
            LoopRoll => 0.2 + dance * 0.9 + delta * 0.6,
            Riser => 0.1 + delta * 1.6 + dance * 0.4,
            Thunder => 0.1 + delta * 1.3 + out.bass * 0.4,
            TapeStop => 0.2 - delta * 0.6 + out.energy * 0.3,
            PowerDown => 0.15 - delta * 0.9 + if self.rhythm.key.is_some_and(|k| k.1) { 0.2 } else { 0.0 },
            Downlifter => 0.15 - delta * 1.3,
        };
        if !style.at_end() && self.clash() && style != Filter {
            score -= 0.6;
        }
        if ending < 0.45 && style.at_end() && !matches!(style, Handoff | Echo) {
            score -= 0.3;
        }
        let alike = alike(self.rhythm, self.inc.rhythm, self.tempo.is_some(), self.keys);
        score
            + alike
                * match style {
                    BassSwap | Harmonic => 1.6,
                    Silk => 1.0,
                    Filter => 0.5,
                    Echo | Handoff | FarAway | Dampen => -0.4,
                    _ => -1.3,
                }
    }

    fn exit(&self, bars: &[f64], grid: Grid, swap: f64, end: f64) -> Option<f32> {
        let skipped = self.rhythm.heard_seconds(end, self.end);
        if skipped > SKIPPED {
            return None;
        }
        let phrase = bars.iter().position(|b| (b - swap).abs() < grid.period / 3.0).map_or(0.0, |b| match self.rhythm.phrase(b) {
            8 => 1.0,
            4 => 0.6,
            2 => 0.25,
            _ => 0.0,
        });
        let drop = (self.rhythm.energy_at(swap - 3000.0, 4000.0) - self.rhythm.energy_at(swap + 3000.0, 4000.0)).clamp(-0.3, 0.5);
        Some(phrase * 0.9 - (skipped - 4.0).max(0.0) * 0.06 + drop * 0.6)
    }

    fn landing(&self, style: Style, swap_ms: f64, swap: f64, out_beat: f64, locked: bool, latest: f64) -> Option<(f64, f32)> {
        let run = if style.at_end() { 0.0 } else { swap * self.tempo.map_or(out_beat, |t| t.beat) };
        let Some(inc) = self.inc.rhythm else { return Some((run, 0.0)) };
        let start = inc.starts;
        let bars = inc.bar_starts();
        let loud = self.rhythm.energy_at(swap_ms - 4000.0, 4000.0);
        let singing = if style.at_end() { 0.0 } else { self.out.sings(swap_ms - swap * out_beat, swap_ms) };
        let top = if style.at_end() { Some(start) } else { Some(start + run).filter(|t| *t <= latest) };
        let spots = top.into_iter().chain(bars.iter().copied().filter(|b| *b >= start && *b <= latest && b - run >= 0.0));
        let mut best: Option<(f64, f32)> = None;
        for time in spots {
            let bar = bars.iter().position(|b| (b - time).abs() < 60.0);
            let phrase = match bar.map(|b| inc.phrase(b)) {
                _ if style.at_end() && time == start => 0.7,
                None => 0.0,
                Some(8) => 1.0,
                Some(4) => 0.5,
                Some(_) => 0.1,
            };
            let section = if bar.is_some_and(|b| inc.sections.contains(&b)) { 0.3 } else { 0.0 };
            let (before, after) = (inc.energy_at(time - 3000.0, 4000.0), inc.energy_at(time + 3000.0, 4000.0));
            let energy = if style.at_end() {
                (after - before).clamp(-0.2, 0.5) + (1.0 - (after - loud.max(0.6)).abs()) * 0.5
            } else {
                let bass = inc.bass_at(time + 3000.0) - inc.bass_at(time - 3000.0);
                (after - before + 0.5 * bass).clamp(-0.2, 0.6) * 1.2 + (1.0 - (after - loud.max(0.55)).abs()) * 0.3
            };
            let from = (time - run).max(0.0);
            let skip = ((from - start).max(0.0) / 60_000.0) as f32 * 0.45;
            let sung = if style.at_end() { 0.0 } else { self.inc.sings(from, time) };
            let grid = inc.grid(time);
            let lost = if !style.at_end() && self.tempo.is_some() && grid.is_none() { 2.0 } else { 0.0 };
            let score = phrase * 0.8 + section + energy - skip - sung * (0.25 + singing * 0.9) - lost;
            if best.is_none_or(|b| score > b.1) {
                best = Some((grid.filter(|_| locked).map_or(time, |g| g.snap(time)), score));
            }
        }
        best
    }

    fn voices_meet(&self, plan: &Plan) -> (f32, f32) {
        let clear = |s: &Shape| {
            let words = ((s.high_cut / 400.0).ln() / (3500.0f32 / 400.0).ln()).clamp(0.0, 1.0);
            let body = 1.0 - ((s.low_cut.max(20.0) / 900.0).ln() / (3200.0f32 / 900.0).ln()).clamp(0.0, 1.0);
            s.gain * s.mid.clamp(0.0, 1.2) * words * body
        };
        let (mut clash, mut shared) = (0.0, 0.0);
        for beat in 0..=(plan.length + plan.style.tail()) as u32 {
            let (a, b) = plan.shapes(beat as f32);
            let (out, inc) = (self.out.voice(plan.out_at(f64::from(beat))), self.inc.voice(plan.in_at(f64::from(beat))));
            if (beat as f32) < plan.length && out > 0.5 && inc > 0.5 {
                shared += 1.0;
            }
            let both = clear(&a) * clear(&b);
            if both > 0.02 {
                clash += both * out * inc;
            }
        }
        (clash * CLASH, shared / plan.length.max(1.0))
    }
}

pub fn plan(out: Song, inc: Song, taste: &Taste, earliest: f64) -> Option<Plan> {
    let end = out.real_end();
    let window = (out.ms - LEAD).max(earliest).max(0.0);
    let loose = || loose_blend(out, inc, taste, window, end);
    let Some(rhythm) = out.rhythm.filter(|r| r.steady()) else { return loose() };
    let Some(last_grid) = rhythm.grid((end - 12_000.0).max(0.0)) else { return loose() };
    let keys = key_distance(rhythm.key, inc.rhythm.and_then(|r| r.key)).filter(|_| rhythm.key_sure > 0.3 && inc.rhythm.is_some_and(|r| r.key_sure > 0.3));
    let voices = out.sings(window, end) * inc.sings(0.0, 60_000.0);
    let pair = Pair { out, inc, rhythm, end, tempo: tempos(rhythm, inc.rhythm, taste.speed_up), keys, voices };
    let calm = pair.tempo.is_some() && rhythm.vibe.energy.max(inc.rhythm.map_or(0.5, |r| r.vibe.energy)) < CALM;
    let latest = if inc.ms > 0.0 { ENTRY.min(inc.ms / 4.0) } else { ENTRY };
    let bars = rhythm.bar_starts();
    let mut exits: Vec<(f64, Grid)> = bars.iter().filter(|b| (window..=end).contains(*b)).map(|b| (*b, rhythm.grid(*b).unwrap_or(last_grid))).map(|(b, g)| (g.snap(b), g)).collect();
    if exits.is_empty() {
        let first = last_grid.snap(window);
        exits = (0..).map(|i| first + f64::from(i) * 4.0 * last_grid.period).take_while(|t| *t <= end).filter(|t| *t >= window).map(|t| (t, last_grid)).collect();
    }
    let lean = pair.lean();
    let quick = 60_000.0 / last_grid.period >= 118.0;
    let mut best: Option<(f32, Plan)> = None;
    let consider = |best: &mut Option<(f32, Plan)>, style: Style, picked: bool| {
        if (style.needs_match() && pair.tempo.is_none()) || (taste.always && !picked && !style.blends()) {
            return;
        }
        let fit = if picked { pair.fit(style).max(0.0) } else { pair.fit(style) };
        if fit <= -5.0 {
            return;
        }
        let bonus = if pair.tempo.is_none() && style == lean { LEAN } else { 0.0 };
        let locked = pair.tempo.is_some() && (style.needs_match() || !style.at_end());
        for &length in style.lengths() {
            if !style.at_end() && !fits(length, f64::from(length) * last_grid.period, pair.tempo.is_some(), calm, taste) {
                continue;
            }
            let swap = f64::from(style.swap_at(length));
            for &(swap_ms, grid) in &exits {
                let period = grid.period;
                let start = swap_ms - swap * period;
                let over = start + f64::from(length) * period;
                if start < window || over > end - 150.0 {
                    continue;
                }
                let Some(exit) = pair.exit(&bars, grid, swap_ms, over) else { continue };
                let Some((cue, landing)) = pair.landing(style, swap_ms, swap, period, locked, latest) else { continue };
                let lock = inc.rhythm.zip(pair.tempo).filter(|_| locked).and_then(|(r, t)| matched(r, cue, t, period, taste.speed_up));
                if (style.needs_match() && lock.is_none()) || (!style.at_end() && !fits(length, f64::from(length) * period, lock.is_some(), calm, taste)) {
                    continue;
                }
                let (in_beat, out_speed) = lock.unwrap_or((period, 1.0));
                let mut plan = Plan {
                    style,
                    quick,
                    length: length as f32,
                    swap: swap as f32,
                    out_start: start,
                    out_beat: period,
                    in_cue: cue,
                    in_beat,
                    out_speed,
                    matched: lock.is_some(),
                    yields: 0.0,
                };
                if plan.in_at(f64::from(plan.heard_from())) < -1.0 {
                    continue;
                }
                let calmness = 1.0 - rhythm.vibe.energy.max(inc.rhythm.map_or(0.5, |r| r.vibe.energy));
                let longest = *style.lengths().last().unwrap_or(&16) as f32;
                let mut size = (length as f32 / longest - 0.5) * (calmness - 0.4) * 0.6;
                if pair.clash() && !style.at_end() && length > 8 {
                    size -= 0.3;
                }
                let (mut clash, shared) = pair.voices_meet(&plan);
                if clash > 0.08 && style.blends() {
                    let kinder = Plan { yields: (shared / 0.5).clamp(0.35, 1.0), ..plan };
                    let less = pair.voices_meet(&kinder).0 + YIELD;
                    if less < clash {
                        (plan, clash) = (kinder, less);
                    }
                }
                let score = fit + bonus + exit + landing + size - clash;
                if best.is_none_or(|(b, p)| score > b || (score == b && length as f32 > p.length)) {
                    *best = Some((score, plan));
                }
            }
        }
    };
    if let Some(style) = taste.style {
        consider(&mut best, style, true);
    }
    if best.is_none() {
        STYLES.iter().filter(|s| taste.stunts || s.0.used() == Use::Everyday).for_each(|s| consider(&mut best, s.0, false));
    }
    best.map(|b| b.1).or_else(loose)
}

fn loose_blend(out: Song, inc: Song, taste: &Taste, earliest: f64, end: f64) -> Option<Plan> {
    let most = (LOOSE_OVERLAP * f64::from(taste.scale)).min(end - earliest).min(end / 2.0);
    if most < 2500.0 {
        return None;
    }
    let known = out.rhythm.and_then(|r| r.bpm).map(|b| 60_000.0 / f64::from(b));
    let beat = known.unwrap_or(most / 16.0).min(most / 16.0);
    let style = if taste.always { Style::Filter } else { Style::Dampen };
    let swap = f64::from(style.swap_at(16));
    let first = inc.rhythm.map_or(0.0, |r| r.starts.min(ENTRY));
    Some(Plan {
        style,
        quick: false,
        length: 16.0,
        swap: swap as f32,
        out_start: end - beat * 16.0,
        out_beat: beat,
        in_cue: first + swap * beat,
        in_beat: beat,
        out_speed: 1.0,
        matched: false,
        yields: 0.0,
    })
}
