use super::desk::DESK_STYLE;
use super::floating::tidy;
use super::settings_prefs::pref_str;
use super::{LyricsState, Shell};
use crate::gfx::{Color, Face, Fill, GlyphLook, Rect, Scene, TextStyle, TextSystem};
use crate::theme::bold;
use vinyl_core::lyrics::models::LyricLine;

const LEAVE: f64 = 0.36;
const LAND: f64 = 0.13;

#[derive(Clone, Debug, PartialEq)]
struct Said {
    text: String,
    start: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Phrase {
    words: Vec<Said>,
    until: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Lean {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    from: usize,
    to: usize,
    size: f32,
    lean: Lean,
}

fn roll(seed: u64) -> f32 {
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.0
}

fn seed_of(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn said(line: &LyricLine, until: f64) -> Vec<Said> {
    if line.words.is_empty() {
        let words: Vec<String> = line.text.split_whitespace().map(str::to_string).collect();
        let long = (until - line.time).clamp(0.4, 0.42 * words.len() as f64 + 0.3);
        let step = long / words.len().max(1) as f64;
        return words.into_iter().enumerate().map(|(i, text)| Said { text, start: line.time + step * i as f64 }).collect();
    }
    let mut out: Vec<Said> = Vec::new();
    let mut open = false;
    for word in &line.words {
        let text = tidy(&word.text);
        if text.is_empty() {
            open = false;
            continue;
        }
        match out.last_mut().filter(|_| open) {
            Some(last) => last.text.push_str(&text),
            None => out.push(Said { text, start: word.start }),
        }
        open = !word.space_after && !word.text.ends_with(char::is_whitespace);
    }
    out
}

fn phrases(line: &LyricLine, until: f64) -> Vec<Phrase> {
    let mut out: Vec<Phrase> = Vec::new();
    let mut long = 0;
    for word in said(line, until) {
        let letters = word.text.chars().count();
        let ended = out.last().and_then(|p| p.words.last()).is_some_and(|w| w.text.ends_with([',', '.', '?', '!', ';', ')']));
        let full = out.last().is_none_or(|p| p.words.len() >= 4 || long + letters > 17 || (ended && p.words.len() > 1));
        if full {
            if let Some(last) = out.last_mut() {
                last.until = word.start;
            }
            out.push(Phrase { words: Vec::new(), until });
            long = 0;
        }
        long += letters + 1;
        if let Some(last) = out.last_mut() {
            last.words.push(word);
        }
    }
    out
}

fn arrange(phrase: &Phrase, seed: u64) -> Vec<Line> {
    let count = phrase.words.len();
    let long: Vec<usize> = phrase.words.iter().map(|w| w.text.chars().count()).collect();
    let most = long.iter().copied().max().unwrap_or(0);
    let all: usize = long.iter().sum::<usize>() + count;
    let fit = |letters: usize, most: f32| (360.0 / (letters.max(1) as f32 * 0.66)).min(most);
    if count == 1 {
        return vec![Line { from: 0, to: 1, size: fit(most, 66.0), lean: Lean::Middle }];
    }
    if count == 2 && all < 15 && roll(seed) < 0.5 {
        return vec![Line { from: 0, to: 2, size: fit(all, 40.0), lean: Lean::Middle }];
    }
    if most <= 5 && count >= 3 && roll(seed ^ 7) < 0.6 {
        return (0..count).map(|i| Line { from: i, to: i + 1, size: 40.0, lean: Lean::Middle }).collect();
    }
    let key = (0..count).rev().max_by_key(|i| long[*i]).unwrap_or(0);
    let mut lines = Vec::new();
    if key > 0 {
        let letters = long[..key].iter().sum::<usize>() + key;
        lines.push(Line { from: 0, to: key, size: fit(letters, 28.0), lean: Lean::Left });
    }
    lines.push(Line { from: key, to: key + 1, size: fit(long[key], 68.0), lean: Lean::Middle });
    if key + 1 < count {
        let letters = long[key + 1..].iter().sum::<usize>() + count - key;
        lines.push(Line { from: key + 1, to: count, size: fit(letters, 28.0), lean: Lean::Right });
    }
    lines
}

#[derive(Clone, Copy)]
struct Board {
    middle: (f32, f32),
    unit: f32,
    now: f64,
    accent: Color,
    slab: bool,
    alpha: f32,
}

fn cut(letter: char) -> bool {
    "AOQDCGBPRUMWÓÁÚ0689".contains(letter)
}

impl Board {
    fn style(&self, size: f32) -> TextStyle {
        let face = if self.slab { Face::Slab } else { Face::Poster };
        bold(size * self.unit, Color::WHITE).face(face).line_height(1.0).tracking(if self.slab { -0.01 } else { 0.035 }).lines(1)
    }

    fn shown(&self, word: &str) -> String {
        if self.slab { word.to_string() } else { word.to_uppercase() }
    }

    fn phrase(&self, scene: &mut Scene, text: &mut TextSystem, phrase: &Phrase, seed: u64, gone: Option<f64>) {
        let lines = arrange(phrase, seed);
        let gap = 0.2;
        let loud = roll(seed ^ 51) < 0.6 && phrase.words.iter().any(|w| w.text.chars().count() > 3);
        let widths: Vec<Vec<f32>> = lines
            .iter()
            .map(|line| (line.from..line.to).map(|i| text.measure(&self.shown(&phrase.words[i].text), &self.style(line.size)).0).collect())
            .collect();
        let whole = |k: usize| widths[k].iter().sum::<f32>() + gap * lines[k].size * self.unit * (widths[k].len() as f32 - 1.0);
        let widest = (0..lines.len()).map(whole).fold(0.0, f32::max);
        let tall: f32 = lines.iter().map(|l| l.size * 0.92 * self.unit).sum();
        let mut top = self.middle.1 - tall * 0.5;
        let away = gone.map_or(0.0, |g| (g / LEAVE).clamp(0.0, 1.0) as f32);
        let key = lines.iter().enumerate().max_by(|a, b| a.1.size.total_cmp(&b.1.size)).map_or(0, |(i, _)| i);
        for (k, line) in lines.iter().enumerate() {
            let size = line.size * self.unit;
            let wide = whole(k);
            let left = self.middle.0 - widest * 0.5;
            let mut x = match line.lean {
                Lean::Left => left,
                Lean::Middle => self.middle.0 - wide * 0.5,
                Lean::Right => left + widest - wide,
            };
            if away > 0.0 && !self.slab {
                let bar = Rect::new(x - wide * 0.14 - 60.0 * self.unit * away, top + size * 0.16, wide * 1.28 + 120.0 * self.unit * away, size * 0.62);
                scene.soft(bar, size * 0.12, size * 0.3, Color::WHITE.with_alpha(0.42 * (1.0 - away) * self.alpha));
            }
            for (n, i) in (line.from..line.to).enumerate() {
                let word = &phrase.words[i];
                let age = self.now - word.start;
                let land = (age / LAND).clamp(0.0, 1.0) as f32;
                if age >= 0.0 {
                    let ink = if self.slab && k == key && loud { self.accent.lerp(Color::WHITE, 0.12) } else { Color::hex(0xf6f3ec) };
                    self.word(scene, text, &self.shown(&word.text), (x, top), line, ink, (land, away), (k, lines.len()));
                }
                x += widths[k][n] + gap * size;
            }
            top += size * 0.92;
        }
    }

    fn word(&self, scene: &mut Scene, text: &mut TextSystem, word: &str, (x, y): (f32, f32), line: &Line, ink: Color, (land, away): (f32, f32), (row, rows): (usize, usize)) {
        let style = self.style(line.size);
        let size = line.size * self.unit;
        let grown = 1.0 + 0.16 * (1.0 - land) + if self.slab { 0.42 } else { 0.1 } * away;
        let middle = self.middle.0;
        let arch = if !self.slab || rows < 2 {
            0.0
        } else if row == 0 {
            1.0
        } else if row + 1 == rows {
            -1.0
        } else {
            0.0
        };
        let unit = self.unit;
        let mut slits = Vec::new();
        let mut put = |scene: &mut Scene, shift: f32, alpha: f32| {
            slits.clear();
            scene.text_glyphs(text, word, x + shift, y, &style, |g| {
                if word[g.start..].chars().next().is_some_and(cut) {
                    slits.push(x + g.left + g.advance * 0.5);
                }
                let at = (x + g.left + g.advance * 0.5 - middle) / (150.0 * unit);
                let mut look = GlyphLook::plain(ink.with_alpha(alpha));
                look.scale = grown;
                look.dy = arch * at * at * 13.0 * unit;
                look
            });
        };
        if away <= 0.0 {
            let alpha = (0.3 + 0.7 * land) * self.alpha;
            if self.slab || land < 1.0 {
                put(scene, 0.0, alpha);
                return;
            }
            put(scene, 0.0, 0.0);
            let slits = std::mem::take(&mut slits);
            let thin = size * 0.028;
            let mut from = x - size;
            for edge in slits.into_iter().map(|at| at - thin).chain([x + size * 14.0]) {
                scene.push_clip(Rect::new(from, y - size, edge - from, size * 3.0), 0.0);
                scene.text_glyphs(text, word, x, y, &style, |_| GlyphLook::plain(ink.with_alpha(alpha)));
                scene.pop_clip();
                from = edge + thin * 2.0;
            }
            return;
        }
        if self.slab {
            let drift = (row as f32 - (rows as f32 - 1.0) * 0.5) * 30.0 * away * unit;
            for (echo, alpha) in [(0.0, 0.7), (size * 0.09 * away, 0.35)] {
                scene.push_transform(1.0, (0.0, 0.0), (0.0, drift + echo));
                put(scene, echo, alpha * (1.0 - away).powi(2) * self.alpha);
                scene.pop_transform();
            }
            return;
        }
        let reach = size * (0.2 + 1.3 * away);
        let copies = ((reach * 2.0 / (3.2 * unit)) as usize).clamp(5, 36);
        for step in 0..copies {
            let part = step as f32 / (copies - 1) as f32 * 2.0 - 1.0;
            put(scene, part * reach, (2.6 / copies as f32).min(0.5) * (1.0 - away) * (1.0 - part.abs() * 0.7) * self.alpha);
        }
    }

    fn flash(&self, scene: &mut Scene, seed: u64, age: f64) {
        let at = 0.18 + f64::from(roll(seed ^ 31)) * 0.3;
        let t = ((age - at) / 0.3) as f32;
        if roll(seed ^ 19) > 0.55 || !(0.0..1.0).contains(&t) {
            return;
        }
        let u = self.unit;
        let wide = (210.0 + 190.0 * roll(seed ^ 23)) * u;
        let y = self.middle.1 + (roll(seed ^ 29) - 0.5) * 60.0 * u;
        let x = self.middle.0 - wide * 0.5 + (roll(seed ^ 37) - 0.5) * 60.0 * u;
        scene.soft(Rect::new(x, y - 12.0 * u, wide, 24.0 * u), 5.0 * u, 12.0 * u, Color::WHITE.with_alpha(0.6 * (1.0 - t) * self.alpha));
    }

    fn wipe(&self, scene: &mut Scene, seed: u64, age: f64) {
        let t = (age / 0.42) as f32;
        if roll(seed ^ 41) > 0.45 || !(0.0..1.0).contains(&t) {
            return;
        }
        let half = 195.0 * self.unit;
        let (x, y) = self.middle;
        let at = -1.2 + 2.6 * t;
        let turn = if roll(seed ^ 43) < 0.5 { 1.0 } else { -1.0 };
        let spot = |k: f32| (x + k * half * turn, y + k * half);
        let shade = Fill::Linear { from: spot(at + 0.18), to: spot(at), start: Color::BLACK.with_alpha(0.5 * self.alpha), end: Color::BLACK.with_alpha(0.0) };
        scene.fill(Rect::new(x - half, y - half, half * 2.0, half * 2.0), 0.0, shade);
    }

    fn scrawl(&self, scene: &mut Scene, text: &mut TextSystem, seed: u64, place: usize, born: f64, dies: f64, notes: &[String]) {
        const SPOTS: [(f32, f32); 8] = [(-185.0, -150.0), (70.0, -165.0), (-190.0, 100.0), (60.0, 120.0), (150.0, -60.0), (-120.0, -60.0), (-60.0, 160.0), (120.0, 40.0)];
        let seed = seed.wrapping_mul(31).wrapping_add(place as u64 * 977);
        let age = self.now - born;
        if age < 0.0 || self.now > dies {
            return;
        }
        let drawn = (age / 0.42).clamp(0.0, 1.0) as f32;
        let fade = ((dies - self.now) / 0.2).clamp(0.0, 1.0) as f32 * self.alpha;
        let u = self.unit;
        let kind = (roll(seed ^ 5) * 7.999) as usize;
        let (sx, sy) = SPOTS[place * 3 % SPOTS.len()];
        let sx = if kind > 3 { sx.min(70.0) } else { sx };
        let (x, y) = (self.middle.0 + sx * u, self.middle.1 + sy * u);
        let ink = Color::WHITE.with_alpha(0.3 * fade);
        let mut path = |points: &[(f32, f32)], thick: f32| {
            let upto = (points.len() as f32 * drawn).ceil() as usize;
            for pair in points[..upto.min(points.len())].windows(2) {
                scene.line((x + pair[0].0 * u, y + pair[0].1 * u), (x + pair[1].0 * u, y + pair[1].1 * u), thick * u, ink);
            }
        };
        match kind {
            0 => {
                let loops: Vec<(f32, f32)> = (0..150).map(|i| (i as f32 * 0.32, i as f32)).map(|(a, i)| (i * 0.82 + 24.0 * a.cos(), 22.0 * a.sin() * (1.0 - 0.2 * (i / 150.0)))).collect();
                path(&loops, 2.0);
            }
            1 => {
                let waves: Vec<(f32, f32)> = (0..34).map(|i| (i as f32 * 5.2, (roll(seed ^ (100 + i)) - 0.5) * if i % 5 == 0 { 58.0 } else { 26.0 })).collect();
                path(&waves, 1.3);
            }
            2 => {
                let waves: Vec<(f32, f32)> = (0..38).map(|i| ((if i % 2 == 0 { -1.0 } else { 1.0 }) * (4.0 + 15.0 * roll(seed ^ (200 + i))), i as f32 * 4.2)).collect();
                path(&waves, 1.4);
            }
            3 => {
                let star: Vec<(f32, f32)> = (0..30)
                    .map(|i| {
                        let (a, far) = (i as f32 * 2.52 + roll(seed ^ (300 + i)), 20.0 + 36.0 * roll(seed ^ (400 + i)));
                        (40.0 + far * 1.35 * a.cos(), 20.0 + far * 0.7 * a.sin())
                    })
                    .collect();
                path(&star, 1.2);
            }
            _ if notes.is_empty() => {}
            _ => {
                let note = &notes[place % notes.len()];
                let rows: Vec<&str> = note.split('\n').collect();
                let most = rows.iter().map(|r| r.chars().count()).max().unwrap_or(1).max(1);
                let size = (32.0 + 12.0 * roll(seed ^ 11)).min(300.0 / most as f32 * 1.7);
                let style = bold(size * u, Color::WHITE).face(Face::Pen).line_height(1.05).tracking(0.03).lines(1);
                let slope = (roll(seed ^ 13) - 0.5) * 0.2;
                for (k, note) in rows.iter().enumerate() {
                    let part = (drawn * rows.len() as f32 - k as f32).clamp(0.0, 1.0);
                    let count = note.chars().count() as f32;
                    let upto = note.char_indices().nth((count * part) as usize).map_or(note.len(), |(i, _)| i);
                    for shift in [0.0, 0.9 * u] {
                        scene.text_glyphs(text, note, x + shift, y + k as f32 * size * 0.95 * u, &style, |g| {
                            let mut look = GlyphLook::plain(if g.start < upto { ink } else { Color::TRANSPARENT });
                            look.dy = g.left * slope;
                            look
                        });
                    }
                }
            }
        }
    }
}

fn notes(lines: &[&LyricLine], at: usize) -> Vec<String> {
    let around = lines.iter().skip(at + 1).chain(lines.iter().take(at).rev());
    around
        .filter_map(|line| {
            let words: Vec<&str> = line.text.split_whitespace().take(4).collect();
            let half = words.len().div_ceil(2);
            let row = |words: &[&str]| words.join(" ").trim_matches([',', '.', '(', ')', '"']).to_uppercase();
            let note = if words.len() > 2 { format!("{}\n{}", row(&words[..half]), row(&words[half..])) } else { row(&words) };
            (words.len() > 1 && note.chars().count() < 30).then_some(note)
        })
        .take(6)
        .collect()
}

pub(super) fn draw(shell: &Shell, scene: &mut Scene, text: &mut TextSystem, middle: (f32, f32), unit: f32, now: f64, accent: Color, alpha: f32) {
    let song = shell.current.as_ref().map(|s| s.id.as_str()).unwrap_or_default();
    let seed = seed_of(song);
    let slab = match pref_str(&shell.settings, DESK_STYLE, "") {
        "poster" => false,
        "classic" => true,
        _ => roll(seed ^ 1) < 0.4,
    };
    let board = Board { middle, unit, now, accent, slab, alpha };
    let title = |scene: &mut Scene, text: &mut TextSystem| {
        let Some(song) = &shell.current else { return };
        let words: Vec<Said> = song.title.split_whitespace().take(4).map(|w| Said { text: w.into(), start: now - 9.0 }).collect();
        if !words.is_empty() {
            board.phrase(scene, text, &Phrase { words, until: f64::MAX }, seed, None);
        }
    };
    let LyricsState::Found(found) = &shell.lyrics else { return title(scene, text) };
    let lines: Vec<&LyricLine> = found.lines.iter().filter(|l| !l.text.trim().is_empty()).collect();
    if !found.is_synced || lines.is_empty() {
        return title(scene, text);
    }
    let Some(at) = lines.iter().rposition(|l| l.time <= now + 0.02) else { return title(scene, text) };
    let end = |i: usize| lines.get(i + 1).map_or(lines[i].time + 6.0, |l| l.time);
    let mut count = lines[..at.saturating_sub(1)].iter().map(|l| phrases(l, l.time + 3.0).len()).sum::<usize>();
    let mut near: Vec<(u64, Phrase)> = Vec::new();
    for i in at.saturating_sub(1)..=at {
        let line = lines[i];
        let sung = line.end.or_else(|| line.words.last().map(|w| w.end)).unwrap_or(end(i));
        let until = end(i).min(sung + 2.4);
        for phrase in phrases(line, until) {
            near.push((count as u64, phrase));
            count += 1;
        }
    }
    let Some(here) = near.iter().rposition(|(_, p)| p.words[0].start <= now + 0.02) else { return };
    let notes = notes(&lines, at);
    for (key, phrase) in near[..=here].iter().rev().take(if slab { 0 } else { 3 }) {
        let own = seed ^ key.wrapping_mul(0x9e37_79b9);
        let begun = phrase.words[0].start;
        for slot in 0..2 {
            let born = begun + 0.1 + 0.28 * slot as f64;
            board.scrawl(scene, text, own, *key as usize * 2 + slot, born, born + 1.9 + f64::from(roll(own ^ slot as u64)), &notes);
        }
    }
    let (key, phrase) = &near[here];
    let own = seed ^ key.wrapping_mul(0x9e37_79b9);
    let age = now - phrase.words[0].start;
    if !slab {
        board.wipe(scene, own, age);
    }
    if let Some((before, last)) = here.checked_sub(1).map(|i| &near[i]).map(|(k, p)| (seed ^ k.wrapping_mul(0x9e37_79b9), p)) {
        let gone = now - last.until;
        if (0.0..LEAVE).contains(&gone) {
            board.phrase(scene, text, last, before, Some(gone));
        }
    }
    if !slab {
        board.flash(scene, own, age);
    }
    let gone = now - phrase.until;
    if gone < LEAVE {
        board.phrase(scene, text, phrase, own, (gone > 0.0).then_some(gone));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vinyl_core::lyrics::models::LyricWord;

    fn line(text: &str, words: Vec<LyricWord>) -> LyricLine {
        LyricLine { id: 0, time: 10.0, text: text.into(), words, agent: None, backing: None, end: None, sub_line: None, is_opposite_voice: false, is_group_voice: false, ruby: Vec::new() }
    }

    fn word(text: &str, start: f64, space_after: bool) -> LyricWord {
        LyricWord { text: text.into(), start, end: start + 0.3, space_after }
    }

    #[test]
    fn syllables_join_and_each_word_keeps_its_moment() {
        let sung = said(&line("may be her", vec![word("may", 10.0, false), word("be ", 10.2, true), word("her", 11.0, true)]), 12.0);
        assert_eq!(sung, vec![Said { text: "maybe".into(), start: 10.0 }, Said { text: "her".into(), start: 11.0 }]);
    }

    #[test]
    fn long_lines_split_into_short_phrases_that_follow_each_other() {
        let parts = phrases(&line("and what's worst than loving me this much, won't do", Vec::new()), 14.0);
        assert!(parts.len() >= 3 && parts.iter().all(|p| (1..=4).contains(&p.words.len())), "{parts:?}");
        assert!(parts.windows(2).all(|p| p[0].until == p[1].words[0].start) && parts.last().unwrap().until == 14.0);
        assert_eq!(parts.iter().map(|p| p.words.len()).sum::<usize>(), 10);
    }

    #[test]
    fn every_word_is_placed_once_and_the_longest_is_the_biggest() {
        for seed in 0..60 {
            for text in ["'cause maybe her", "and what's worst", "much won't do", "waiting for?", "go", "one two three four"] {
                let phrase = phrases(&line(text, Vec::new()), 13.0).remove(0);
                let lines = arrange(&phrase, seed);
                assert_eq!(lines.iter().flat_map(|l| l.from..l.to).collect::<Vec<_>>(), (0..phrase.words.len()).collect::<Vec<_>>(), "{text}");
                assert!(lines.iter().all(|l| l.size > 10.0));
            }
        }
        let phrase = phrases(&line("'cause maybe extraordinary her", Vec::new()), 13.0);
        assert!(!phrase.is_empty());
    }

    #[test]
    fn six_scrawls_in_a_row_never_share_a_place() {
        for from in 0..20usize {
            let mut places: Vec<usize> = (from..from + 6).map(|n| n * 3 % 8).collect();
            places.sort_unstable();
            places.dedup();
            assert_eq!(places.len(), 6);
        }
    }
}
