use super::effect_pictures::{dot, trace, Point};
use super::settings_prefs::animations_enabled;
use super::yearly_story::{ease_back, gone, into, moved, part, Chapter, Story};
use super::Shell;
use crate::backend::Backend;
use crate::gfx::{Color, Layer, Rect, RuntimeShader, Scene, TextSystem};
use crate::i18n::{day_label, grouped, hour_label, month_span, tr, tr_str};
use crate::images::Images;
use crate::theme::bold;
use crate::ui::{div, icon, id, row, text, Curve, El, Id, Ui};
use crate::widgets::{bounce, hover};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use vinyl_core::library::yearly::{YearAlbum, YearArtist, YearRecap};
use vinyl_core::library::TopSongEntry;

pub(super) const WIDE: f32 = 401.0;
pub(super) const TALL: f32 = 874.0;
const SOFT: f32 = 0.72;
const BASELINE: f32 = 0.864;
const EXPORT: (u32, u32) = (1080, 1920);

#[derive(Default)]
pub(crate) struct YearlyUi {
    pub open: bool,
    pub shown: f32,
    pub exporting: bool,
    data: Option<YearRecap>,
    missing: bool,
    faces: HashMap<String, String>,
    genres: Vec<(String, usize)>,
    covers: Vec<String>,
    story: Story,
    sky: Option<Rc<RuntimeShader>>,
}

impl YearlyUi {
    pub fn wants_sky(&self) -> bool {
        self.open && self.sky.is_none()
    }

    pub fn give_sky(&mut self, sky: Rc<RuntimeShader>) {
        self.sky = Some(sky);
    }

    pub fn accept(&mut self, data: Option<YearRecap>) {
        self.missing = data.is_none();
        let mut met = std::collections::HashSet::new();
        let covers = data.iter().flat_map(|d| d.top_songs.iter().map(|s| &s.song.thumbnail).chain(d.top_albums.iter().map(|a| &a.cover)));
        self.covers = covers.filter(|c| !c.is_empty() && met.insert((*c).clone())).cloned().collect();
        self.data = data;
        self.lay_out();
    }

    pub fn accept_face(&mut self, name: &str, url: String) {
        self.faces.insert(name.to_lowercase(), url);
    }

    pub fn accept_genres(&mut self, genres: Vec<(String, usize)>) {
        self.genres = genres;
        self.lay_out();
    }

    fn lay_out(&mut self) {
        let Some(data) = &self.data else { return };
        let mut chapters = vec![Chapter::Intro, Chapter::Part, Chapter::Minutes, Chapter::Artist, Chapter::Artists];
        if data.streak.is_some() {
            chapters.push(Chapter::Streak);
        }
        chapters.extend([Chapter::Songs, Chapter::Song]);
        if data.top_albums.first().is_some_and(|a| a.plays >= 3) {
            chapters.extend([Chapter::Albums, Chapter::Album]);
        }
        if !self.genres.is_empty() {
            chapters.push(Chapter::Genre);
        }
        chapters.push(Chapter::Card);
        self.story.set(chapters);
    }

    fn face<'a>(&'a self, artist: &'a YearArtist) -> &'a str {
        self.faces.get(&artist.name.to_lowercase()).map_or(artist.cover.as_str(), String::as_str)
    }
}

#[derive(Clone, Copy)]
struct Tone {
    colors: [u32; 4],
    stops: [f32; 4],
    slant: f32,
    scrim: f32,
}

fn tone(chapter: Chapter) -> Tone {
    use Chapter::*;
    match chapter {
        Intro | Part | Card => Tone { colors: [0x5e908c, 0x514cab, 0x3d3944, 0x35321c], stops: [180.0, 450.0, 780.0, 930.0], slant: 0.46, scrim: 1.0 },
        Minutes => Tone { colors: [0xbd6565, 0xa28985, 0x9e8b7e, 0x9a8068], stops: [180.0, 420.0, 620.0, 900.0], slant: 0.3, scrim: 1.0 },
        Artist | Artists | Streak => Tone { colors: [0xc76969, 0x9f807e, 0x8b6c6a, 0x7e5a57], stops: [180.0, 430.0, 690.0, 900.0], slant: 0.36, scrim: 1.0 },
        Genre => Tone { colors: [0x9e5ce0, 0x887dae, 0x778795, 0x577e7e], stops: [30.0, 330.0, 540.0, 900.0], slant: 0.38, scrim: 0.0 },
        _ => Tone { colors: [0x936dc7, 0x8288a0, 0x6d848e, 0x577e7e], stops: [180.0, 420.0, 660.0, 900.0], slant: 0.38, scrim: 1.0 },
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn hump(t: f32) -> f32 {
    (PI * t.clamp(0.0, 1.0)).sin()
}

#[derive(Clone, Copy)]
struct Words {
    size: f32,
    x: f32,
    y: f32,
    right: bool,
    width: f32,
    ink: Color,
    lead: f32,
    show: f32,
    blur: f32,
}

fn words(size: f32, x: f32, y: f32, show: f32, blur: f32) -> Words {
    Words { size, x, y, right: false, width: 0.0, ink: Color::WHITE, lead: 1.05, show, blur }
}

impl Words {
    fn right(self) -> Self {
        Self { right: true, ..self }
    }

    fn within(self, width: f32) -> Self {
        Self { width, ..self }
    }

    fn ink(self, alpha: f32) -> Self {
        Self { ink: Color::WHITE.with_alpha(alpha), ..self }
    }

    fn lead(self, lead: f32) -> Self {
        Self { lead, ..self }
    }
}

enum Edge {
    Round(f32),
    Circle,
}

struct Stage<'p> {
    scene: &'p mut Scene,
    text: &'p mut TextSystem,
    images: &'p mut Images,
    backend: &'p Backend,
    year: &'p YearlyUi,
    data: &'p YearRecap,
    w: f32,
    h: f32,
    u: f32,
    left: f32,
    grain: f32,
}

impl Stage<'_> {
    fn at(&self, x: f32, y: f32) -> Point {
        (self.left + x * self.u, y * self.u)
    }

    fn span(&self) -> (f32, f32) {
        (-self.left / self.u, (self.w - self.left) / self.u)
    }

    fn veil(&mut self, bounds: Rect, show: f32, blur: f32, draw: impl FnOnce(&mut Self)) {
        let blur = blur * self.u * 0.55;
        if blur > 1.2 {
            self.scene.push_layer(Layer::new(bounds.outset(blur * 3.0)).blur(blur).opacity(show.min(1.0)));
            draw(self);
            self.scene.pop_layer();
        } else {
            self.scene.push_opacity(show);
            draw(self);
            self.scene.pop_opacity();
        }
    }

    fn wide(&mut self, s: &str, size: f32) -> f32 {
        let style = bold(size * self.u, Color::WHITE).line_height(1.0).tracking(-0.045);
        self.text.layout(s, &style, self.grain).width / self.u
    }

    fn say(&mut self, s: &str, t: Words) {
        if t.show <= 0.004 {
            return;
        }
        for (i, line) in s.split('\n').enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let mut size = t.size;
            let mut wide = self.wide(line, size);
            if t.width > 0.0 && wide > t.width {
                size *= (t.width / wide).max(0.5);
                wide = self.wide(line, size);
            }
            let mut style = bold(size * self.u, t.ink).line_height(1.0).tracking(-0.045);
            if t.width > 0.0 && wide > t.width + 0.5 {
                style = style.wrap(t.width * self.u).lines(1);
                wide = t.width;
            }
            let x = if t.right { t.x - wide } else { t.x };
            let (left, line_y) = self.at(x, t.y + i as f32 * t.size * t.lead);
            let (from, to) = self.span();
            if x > to + 10.0 || x + wide < from - 10.0 || line_y < -size * self.u || line_y > self.h + size * self.u * 1.2 {
                continue;
            }
            let top = line_y - BASELINE * size * self.u;
            let bounds = Rect::new(left, top - size * self.u * 0.1, wide * self.u, size * self.u * 1.3);
            self.veil(bounds, t.show, t.blur, |p| {
                p.scene.text(p.text, line, left, top, &style);
            });
        }
    }

    fn art(&mut self, url: &str, base: f32, [x, y, size]: [f32; 3], edge: Edge, show: f32, blur: f32) {
        let (from, to) = self.span();
        if show <= 0.004 || x > to || x + size < from || y > TALL || y + size < 0.0 {
            return;
        }
        let (left, top) = self.at(x, y);
        let side = size * self.u;
        let rect = Rect::new(left, top, side, side);
        let radius = match edge {
            Edge::Circle => side * 0.5,
            Edge::Round(share) => side * share,
        };
        let held = self.held(base > 210.0);
        let image = if url.is_empty() { None } else { self.images.get(self.backend, url, held, held, self.grain) };
        self.veil(rect, show, blur, |p| {
            if let Some(image) = image {
                p.scene.image(image, rect, radius, 1.0);
            } else {
                p.scene.fill(rect, radius, Color::WHITE.with_alpha(0.16));
            }
        });
    }

    fn held(&self, big: bool) -> f32 {
        ((if big { 345.0 } else { 210.0 }) * self.u / 40.0).ceil() * 40.0
    }

    fn warm(&mut self) {
        let (small, big) = (self.held(false), self.held(true));
        let faces: Vec<String> = self.data.top_artists.iter().map(|a| self.year.face(a).to_string()).collect();
        for url in self.year.covers.iter().chain(&faces).filter(|u| !u.is_empty()) {
            let _ = self.images.get(self.backend, url, small, small, self.grain);
        }
        let album = self.data.top_albums.first().map(|a| &a.cover);
        for url in self.year.covers.iter().take(9).chain(album) {
            let _ = self.images.get(self.backend, url, big, big, self.grain);
        }
        for url in self.year.covers.iter().take(6).chain(faces.iter().take(6)).filter(|u| !u.is_empty()) {
            let _ = self.images.soft(self.backend, url);
        }
    }

    fn folded(&mut self, s: &str, size: f32, wide: f32) -> String {
        if self.wide(s, size) <= wide {
            return s.to_string();
        }
        let mut lines = vec![String::new()];
        for word in s.split_whitespace() {
            let last = lines.last().cloned().unwrap_or_default();
            let joined = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
            if last.is_empty() || lines.len() == 2 || self.wide(&joined, size) <= wide {
                *lines.last_mut().unwrap_or(&mut String::new()) = joined;
            } else {
                lines.push(word.to_string());
            }
        }
        lines.join("\n")
    }

    fn mark(&mut self, x: f32, y: f32, size: f32, show: f32, blur: f32) {
        if show <= 0.004 {
            return;
        }
        let (cx, cy) = self.at(x + size * 0.5, y + size * 0.5);
        let r = size * 0.5 * self.u;
        let shade = Color::hex(0x2b2d3a).with_alpha(0.85);
        self.veil(Rect::new(cx - r, cy - r, r * 2.0, r * 2.0), show, blur, |p| {
            dot(p.scene, (cx, cy), r, Color::WHITE);
            for from in [PI, 0.0] {
                let arc: Vec<Point> = (0..=14).map(|k| (from + k as f32 / 14.0 * PI * 0.5).sin_cos()).map(|(sin, cos)| (cx + cos * r * 0.61, cy + sin * r * 0.61)).collect();
                trace(p.scene, &arc, r * 0.2, shade);
            }
            dot(p.scene, (cx, cy), r * 0.25, shade);
        });
    }

    fn cover(&self, i: usize) -> &str {
        let covers = &self.year.covers;
        covers.get(i % covers.len().max(1)).map_or("", String::as_str)
    }

    fn artist(&self, i: usize) -> &str {
        let artists = &self.data.top_artists;
        artists.get(i % artists.len().max(1)).map_or("", |a| self.year.face(a))
    }

    fn sky(&mut self, chapters: &[Chapter], starts: &[f32], t: f32) {
        let index = (0..chapters.len()).rev().find(|i| t >= starts[*i] - 0.3).unwrap_or(0);
        let (now, was) = (tone(chapters[index]), tone(chapters[index.saturating_sub(1)]));
        let k = if index == 0 { 1.0 } else { Curve::Ease.at(part(t, starts[index] - 0.3, starts[index] + 1.1)) };
        let full = Rect::new(0.0, 0.0, self.w, self.h);
        let color = |i: usize| Color::hex(was.colors[i]).lerp(Color::hex(now.colors[i]), k);
        if let Some(sky) = &self.year.sky {
            let s = self.grain;
            let mut effect = sky.effect().float2("resolution", self.w * s, self.h * s).float("time", t);
            for (i, name) in ["glow", "mid", "low", "bottom"].into_iter().enumerate() {
                let c = color(i);
                effect = effect.float4(name, c.r, c.g, c.b, 1.0);
            }
            let stop = |i: usize| lerp(was.stops[i], now.stops[i], k);
            effect = effect.float4("stops", stop(0), stop(1), stop(2), stop(3)).float("slant", lerp(was.slant, now.slant, k)).float("scrim", lerp(was.scrim, now.scrim, k));
            self.scene.shader(full, effect);
        } else {
            self.scene.fill(full, 0.0, color(1));
        }
        for i in index.saturating_sub(1)..=(index + 1).min(chapters.len() - 1) {
            self.photos(chapters[i], t - starts[i]);
        }
    }

    fn photos(&mut self, chapter: Chapter, s: f32) {
        let long = chapter.seconds();
        let top = |n: usize| (0..n.min(self.year.covers.len())).map(|i| self.cover(i).to_string()).collect::<Vec<_>>();
        let (urls, from, until, hold) = match chapter {
            Chapter::Intro => (top(6), 0.0, 4.9, 1.6),
            Chapter::Minutes => ((1..6).map(|i| self.artist(i).to_string()).collect(), 0.0, long, 2.4),
            Chapter::Artist => ([1, 2, 3, 0].map(|i| self.artist(i).to_string()).to_vec(), 0.0, long, 1.6),
            Chapter::Streak => (vec![self.streak_face().to_string()], 0.2, long, 10.0),
            Chapter::Song => (top(1), 0.2, long, 10.0),
            Chapter::Album => (vec![self.data.top_albums[0].cover.clone()], 0.3, long, 10.0),
            Chapter::Card => (top(6), 0.2, 1e6, 1.8),
            _ => return,
        };
        if s < from || urls.is_empty() {
            return;
        }
        let loops = matches!(chapter, Chapter::Intro | Chapter::Minutes | Chapter::Card);
        let current = ((s - from) / hold) as usize;
        let current = if loops { current } else { current.min(urls.len() - 1) };
        for j in current.saturating_sub(1)..=current {
            let start = from + j as f32 * hold;
            if j > 0 && start > until - 0.5 {
                continue;
            }
            let next = start + hold;
            let ends = if (loops || j + 1 < urls.len()) && next <= until - 0.5 { next } else { until };
            let (enter, leave) = (into(s, start, 1.0), moved(s, ends, 1.0));
            let show = enter * (1.0 - leave);
            if show <= 0.004 {
                continue;
            }
            let slide = lerp(0.06, -0.06, part(s, start, ends + 1.0)) + 0.16 * (1.0 - enter) - 0.16 * leave;
            let side = self.w.max(self.h) * 1.16;
            if let Some(image) = self.images.soft(self.backend, &urls[j % urls.len()]) {
                let rect = Rect::new((self.w - side) * 0.5 + slide * side, (self.h - side) * 0.5, side, side);
                self.scene.image(image, rect, 0.0, 0.5 * show);
            }
        }
    }

    fn streak_face(&self) -> &str {
        let name = self.data.streak.as_ref().map_or("", |s| s.0.as_str());
        self.data.top_artists.iter().find(|a| a.name.eq_ignore_ascii_case(name)).map_or_else(|| self.artist(0), |a| self.year.face(a))
    }

    fn hero_mark(&mut self, s: f32) {
        let (e, l) = (into(s, 0.1, 1.0), gone(s, 4.95, 0.8));
        self.mark(36.0, 484.0 + (1.0 - e) * 40.0 + l * 70.0, 76.0, e * (1.0 - l), (1.0 - e) * 14.0 + l * 14.0);
        let (e, l) = (into(s, 0.2, 1.0), gone(s, 5.05, 0.8));
        self.say("Rewind", words(62.0, 37.0, 648.0 + (1.0 - e) * 40.0 + l * 70.0, e * (1.0 - l), (1.0 - e) * 14.0 + l * 14.0).ink(SOFT));
    }

    fn intro(&mut self, s: f32) {
        const ROWS: [[f32; 6]; 4] =
            [[252.0, 1.0, 6.5, 58.0, 58.0, 40.0], [376.0, 0.84, 6.1, 84.0, 40.0, 30.0], [491.0, 0.64, 5.9, 100.0, 70.0, 26.0], [616.0, 0.44, 6.0, 118.0, 24.0, 64.0]];
        const COVER: f32 = 98.0;
        self.hero_mark(s);
        let year = self.data.year.to_string();
        let wide = self.wide(&year, 130.0);
        let fly = moved(s, 5.0, 1.1);
        for (i, [line, ink, start, speed, gap, gap2]) in ROWS.into_iter().enumerate().rev() {
            let fan = 5.45 + 0.12 * i as f32;
            let since = (s - start).max(0.0);
            let slid = speed * (since - (1.0 - (-2.2 * since).exp()) / 2.2) + 900.0 * gone(s, 12.5, 1.7);
            let rush = speed * (1.0 - (-2.2 * since).exp()) / 60.0 + hump(part(s, 12.5, 14.2)) * 16.0;
            let (y, left) = if i == 0 { (lerp(777.0, line, fly), lerp(36.0, 118.0, fly)) } else { (lerp(ROWS[0][0], line, moved(s, fan, 0.9)), 118.0) };
            let left = left - slid;
            let fade = 1.0 - part(s, 14.0, 14.8);
            let shown = if i == 0 { part(fly, 0.95, 1.0) } else { into(s, fan, 0.6) };
            for j in 0..9 {
                let x = left + wide + gap + j as f32 * (COVER + gap2);
                let url = self.cover(i * 3 + j).to_string();
                self.art(&url, COVER, [x, y - 100.0, COVER], Edge::Round(0.2), shown * fade * ink.max(0.6), rush);
            }
            let e = if i == 0 { into(s, 0.3, 1.0) } else { into(s, fan, 0.6) };
            let (lift, soft) = if i == 0 { ((1.0 - e) * 44.0, (1.0 - e) * 14.0 + hump(fly) * 12.0) } else { (0.0, hump(moved(s, fan, 0.9)) * 8.0) };
            self.say(&year, words(130.0, left, y + lift, e * fade, soft.max(rush)).ink(ink));
        }
        let raised = moved(s, 5.6, 0.9) * (1.0 - moved(s, 8.7, 0.9));
        if raised > 0.001 {
            let top = self.h - 222.0 * self.u * raised;
            self.scene.fill(Rect::new(0.0, top, self.w, self.h), 0.0, Color::WHITE);
            let from = self.span().0;
            let mut band = words(234.0, from + 30.0 - 440.0 * part(s, 5.6, 9.6), TALL - 222.0 * raised + 198.0, 1.0, 0.0);
            band.ink = Color::hex(0x8c8c8c);
            let step = self.wide("Rewind", 234.0) + 70.0;
            for _ in 0..6 {
                self.say("Rewind", band);
                band.x += step;
            }
        }
        let (e, l) = (into(s, 9.6, 1.0), gone(s, Chapter::Intro.seconds(), 0.8));
        self.say(tr_str("A year can have a\nlot of stories"), words(31.0, 43.0, 769.0 + (1.0 - e) * 34.0 - l * 44.0, e * (1.0 - l), (1.0 - e) * 12.0 + l * 12.0).lead(1.29));
    }

    fn part(&mut self, s: f32) {
        let d = Chapter::Part.seconds();
        for (words_, size, x, y, start, ink) in [("and this is", 32.0, 362.0, 368.0, 0.15, SOFT), ("a small part\nof them", 64.0, 372.0, 432.0, 0.28, 1.0)] {
            let (e, l) = (into(s, start, 1.1), gone(s, d + start * 0.4, 0.9));
            self.say(tr_str(words_), words(size, x + 160.0 * (1.0 - e) - 260.0 * l, y, e * (1.0 - l), (1.0 - e) * 16.0 + l * 18.0).right().ink(ink).within(350.0));
        }
    }

    fn minutes(&mut self, s: f32) {
        let d = Chapter::Minutes.seconds();
        let count = self.data.minutes;
        let (e, sweep) = (into(s, 0.15, 1.3), moved(s, 3.0, 2.3));
        let giant = tr_str("MINUTES");
        let wide = self.wide(giant, 200.0);
        let edge = self.span();
        if sweep < 0.999 {
            let x = 62.0 + 520.0 * (1.0 - e) - (wide + 62.0 - edge.0 + 40.0) * sweep;
            self.say(giant, words(200.0, x, 771.0, e, (1.0 - e) * 18.0 + hump(sweep) * 22.0).ink(0.82));
        }
        let rolled = Curve::Ios.at(part(s, 0.2, 1.9));
        let shown = grouped((count as f32 * rolled).round() as usize);
        let l = gone(s, 3.7, 1.3);
        if l < 0.999 {
            let far = self.wide(&grouped(count), 116.0);
            let e = into(s, 0.1, 1.3);
            self.say(&shown, words(116.0, 39.0 + 420.0 * (1.0 - e) - (far + 39.0 - edge.0 + 40.0) * l, 591.0, e, (1.0 - e) * 16.0 + hump(l) * 18.0).within(420.0));
        }
        let dock = |s: f32| (lerp(158.0, 41.0, moved(s, 4.8, 1.2)) + 90.0 * (1.0 - into(s, 3.5, 1.0)), (1.0 - into(s, 3.5, 1.0)) * 12.0 + hump(moved(s, 4.8, 1.2)) * 10.0);
        let l = gone(s, d, 0.8);
        let (x, soft) = dock(s);
        self.say(tr_str("My minutes"), words(31.0, x, 168.0 - l * 36.0, into(s, 3.5, 1.0) * (1.0 - l), soft + l * 12.0).ink(SOFT));
        let (x, soft) = dock(s - 0.1);
        self.say(&grouped(count), words(65.0, x, 233.0 - l * 36.0, into(s, 3.6, 1.0) * (1.0 - l), soft + l * 12.0));
        let (month, day) = self.data.biggest_day;
        let (e, l) = (into(s, 5.9, 1.1), gone(s, d, 0.9));
        self.say(&day_label(month, day), words(96.0, 353.0, 680.0 + (1.0 - e) * 56.0 + l * 70.0, e * (1.0 - l), (1.0 - e) * 14.0 + l * 14.0).right().within(330.0));
        let (e, l) = (into(s, 6.05, 1.1), gone(s, d + 0.05, 0.9));
        self.say(tr_str("my biggest\nlistening day"), words(31.0, 360.0, 734.0 + (1.0 - e) * 56.0 + l * 70.0, e * (1.0 - l), (1.0 - e) * 14.0 + l * 14.0).right().ink(SOFT));
    }

    fn top_artist(&mut self, s: f32) {
        const NEAR: [[f32; 3]; 6] = [[195.0, 22.0, 181.0], [40.0, 287.0, 155.0], [207.0, 352.0, 181.0], [63.0, 473.0, 155.0], [233.0, 643.0, 155.0], [55.0, 762.0, 181.0]];
        const FAR: [[f32; 4]; 7] =
            [[300.0, 120.0, 92.0, 9.0], [118.0, 196.0, 78.0, 11.0], [318.0, 470.0, 104.0, 8.0], [8.0, 560.0, 86.0, 10.0], [172.0, 690.0, 96.0, 9.0], [304.0, 820.0, 80.0, 11.0], [150.0, 40.0, 70.0, 12.0]];
        let d = Chapter::Artist.seconds();
        let edge = self.span();
        let lanes: Vec<f32> = (-3..=3).map(|k| k as f32 * 300.0).filter(|x| *x == 0.0 || (x + 401.0 > edge.0 && *x < edge.1)).collect();
        for (n, lane) in lanes.iter().enumerate() {
            for (k, [x, y, size, soft]) in FAR.into_iter().enumerate() {
                let (e, fly) = (into(s, 0.1 + 0.07 * k as f32, 1.1), gone(s, 3.2, 2.0));
                let y = y + (2.4 - s) * 66.0 + (1.0 - e) * 70.0 - 900.0 * fly;
                let url = self.artist(1 + n * 3 + k + 6).to_string();
                self.art(&url, 104.0, [lane + x + (s * 0.7 + k as f32 * 2.1).sin() * 4.0, y, size], Edge::Circle, e * 0.8, soft.max(hump(fly) * 14.0));
            }
        }
        let (e, l) = (into(s, 0.1, 1.0), gone(s, d, 0.9));
        let x = lerp(80.0, 36.0, moved(s, 0.5, 3.9)) + 70.0 * (1.0 - e) - 300.0 * l;
        self.say(tr_str("Again and again\n\nYou listened to\nthis artist"), words(32.0, x, 193.0, e * (1.0 - l), (1.0 - e) * 12.0 + l * 16.0).ink(SOFT).lead(1.03));
        for (n, lane) in lanes.iter().enumerate() {
            for (k, [x, y, size]) in NEAR.into_iter().enumerate() {
                let (e, fly) = (into(s, 0.05 + 0.08 * k as f32, 0.9), gone(s, 3.1, 2.0));
                let y = y + (2.4 - s) * 110.0 + (1.0 - e) * 120.0 - 1050.0 * fly;
                let grown = size * lerp(0.7, 1.0, e);
                let url = self.artist(1 + n * 2 + k).to_string();
                let place = [lane * 1.4 + x + (s * 0.9 + k as f32 * 1.3).sin() * 5.0 + (size - grown) * 0.5, y + (size - grown) * 0.5, grown];
                self.art(&url, 181.0, place, Edge::Circle, e, hump(fly) * 18.0 + (1.0 - e) * 8.0);
            }
        }
        let Some(hero) = self.data.top_artists.first().cloned() else { return };
        let e = into(s, 4.9, 1.3);
        if s < d {
            let grown = 208.0 * lerp(0.86, 1.0, e);
            let url = self.artist(0).to_string();
            self.art(&url, 208.0, [156.0 + (208.0 - grown) * 0.5, 337.0 + (1.0 - e) * 560.0 + (208.0 - grown) * 0.5, grown], Edge::Circle, e, (1.0 - e) * 18.0);
        }
        let plays = tr_str("{n} plays this year").replace("{n}", &grouped(hero.plays));
        let minutes = tr_str("{n} minutes").replace("{n}", &grouped(hero.minutes));
        for (i, (line, size, y)) in [(hero.name.as_str(), 63.0, 624.0), (&plays, 23.0, 667.0), (&minutes, 23.0, 703.0)].into_iter().enumerate() {
            let k = i as f32;
            let (e, l) = (into(s, 5.5 + 0.15 * k, 1.0), gone(s, d + 0.04 * k, 0.9));
            self.say(line, words(size, 363.0 - 320.0 * l, y + (1.0 - e) * 40.0, e * (1.0 - l), (1.0 - e) * 13.0 + l * 16.0).right().within(330.0));
        }
    }

    fn list_spot(i: usize, s: f32) -> [f32; 3] {
        const TOPS: [f32; 5] = [198.0, 302.0, 410.0, 518.0, 630.0];
        const ZIG: [f32; 5] = [31.0, 143.0, 23.0, 156.0, 26.0];
        const STRETCH: [f32; 5] = [-46.0, -22.0, 6.0, 61.0, 109.0];
        let p = moved(s, 0.09 * i as f32, 1.5);
        let (from, size) = if i == 0 { (156.0, lerp(208.0, 90.0, p)) } else { (455.0, 90.0) };
        let y = if i == 0 { lerp(337.0, TOPS[0], p) } else { TOPS[i] + STRETCH[i] * (1.0 - p) };
        [lerp(from, 35.0, p) + ZIG[i] * hump(p), y, size]
    }

    fn artists(&mut self, s: f32, kept: Option<usize>) {
        let d = Chapter::Artists.seconds();
        let (e, l) = (into(s, 0.8, 1.0), gone(s, d, 0.8));
        self.say(tr_str("my top artists"), words(34.0, 37.0, 163.0 - (1.0 - e) * 24.0 - l * 40.0, e * (1.0 - l), (1.0 - e) * 12.0 + l * 12.0));
        for (i, artist) in self.data.top_artists.iter().take(5).enumerate() {
            let k = i as f32;
            let leave = gone(s, d - 0.1 + 0.06 * k, 0.9);
            let [x, y, size] = Self::list_spot(i, s);
            let rush = hump(moved(s, 0.09 * k, 1.5));
            let stays = kept == Some(i);
            let e = if i == 0 { if s >= 0.0 { 1.0 } else { 0.0 } } else { into(s, 0.09 * k, 0.6) };
            let l = if stays { 0.0 } else { leave };
            if !(stays && s >= d) {
                let url = self.year.face(artist).to_string();
                self.art(&url, if i == 0 { 208.0 } else { 90.0 }, [x - 360.0 * l, y, size], Edge::Circle, e * (1.0 - l), rush * if i == 0 { 6.0 } else { 14.0 } + l * 16.0);
            }
            let e = if i == 0 { into(s, 0.9, 0.6) } else { into(s, 0.09 * k + 0.2, 0.7) };
            let (x, y, soft) = (x + size + 31.0 - 360.0 * leave, y + size * 0.52, rush * 12.0 + leave * 16.0);
            self.say(&format!("{}", i + 1), words(32.0, x, y, e * (1.0 - leave), soft));
            self.say(&artist.name, words(20.0, x, y + 24.0, e * (1.0 - leave), soft).within(230.0));
        }
    }

    fn streak(&mut self, s: f32, slot: Option<usize>) {
        let Some((name, from, to)) = self.data.streak.clone() else { return };
        let d = Chapter::Streak.seconds();
        let l = gone(s, d, 0.9);
        let url = self.streak_face().to_string();
        match slot {
            Some(slot) if s >= 0.0 => {
                let p = moved(s, 0.0, 1.3);
                let [x, y, size] = Self::list_spot(slot, 9.0);
                self.art(&url, 209.0, [lerp(x, 41.0, p) - 320.0 * l, lerp(y, 201.0, p), lerp(size, 209.0, p)], Edge::Circle, 1.0 - l, hump(p) * 8.0 + l * 16.0);
            }
            Some(_) => {}
            None => {
                let e = into(s, 0.2, 1.2);
                self.art(&url, 209.0, [41.0 - 320.0 * l, 201.0 + (1.0 - e) * 560.0, 209.0], Edge::Circle, e * (1.0 - l), (1.0 - e) * 18.0 + l * 16.0);
            }
        }
        let row = tr_str("{n} months in a row").replace("{n}", &(to - from + 1).to_string());
        let best = tr_str("your favorite from {span}").replace("{span}", &month_span(from, to));
        for (i, (line, size, x, y)) in [(row.as_str(), 24.0, 46.0, 156.0), (&name, 63.0, 42.0, 489.0), (&best, 23.0, 45.0, 527.0)].into_iter().enumerate() {
            let k = i as f32;
            let (e, l) = (into(s, 0.4 + 0.22 * k, 1.0), gone(s, d + 0.04 * k, 0.9));
            self.say(line, words(size, x - 320.0 * l, y + (1.0 - e) * 36.0, e * (1.0 - l), (1.0 - e) * 14.0 + l * 16.0).within(330.0));
        }
    }

    fn deck(i: i32) -> usize {
        match i {
            0 => 0,
            i if i < 0 => (-i) as usize * 2 - 1,
            i => i as usize * 2,
        }
    }

    fn reach(&self) -> i32 {
        ((self.w / self.u - WIDE) * 0.5 / 200.0).ceil().clamp(0.0, 5.0) as i32 + 2
    }

    fn songs(&mut self, s: f32) {
        const ZOOM: f32 = 3.7;
        let d = Chapter::Songs.seconds();
        let settle = if s > ZOOM { 0.35 * (1.0 - (-(s - ZOOM) / 0.35).exp()) } else { 0.0 };
        let drift = |pace: f32| pace * (ZOOM + 0.35) - pace * (s.clamp(0.0, ZOOM) + settle);
        let spread = moved(s, ZOOM, 1.2);
        let reach = self.reach();
        for k in (-reach..=reach + 3).rev() {
            let (e, l) = (into(s, 0.08 + 0.05 * k.max(0) as f32, 1.4), gone(s, d, 1.0));
            let size = lerp(148.0, 190.0, spread);
            let x = lerp(74.0 + 110.0 * k as f32 + drift(24.0), -65.0 + 140.0 * k as f32, spread) + 330.0 * (1.0 - e);
            let url = self.cover((5 + k + reach) as usize).to_string();
            self.art(&url, 190.0, [x, 142.0 - 260.0 * l, size], Edge::Round(0.15), e * (1.0 - l), (1.0 - e) * 16.0 + hump(spread) * 6.0 + l * 16.0);
        }
        if s < d {
            let mut order: Vec<i32> = (-reach..=reach).collect();
            order.sort_by_key(|j| std::cmp::Reverse(j.abs()));
            for j in order {
                let e = into(s, 0.04 * (j + 2).max(0) as f32, 1.4);
                let x = lerp(87.0 + 110.0 * j as f32 + drift(30.0), 119.0 + 211.0 * j as f32, spread) + 330.0 * (1.0 - e);
                let url = self.cover(Self::deck(j)).to_string();
                self.art(&url, 273.0, [x, lerp(304.0, 349.0, spread), lerp(148.0, 190.0, spread)], Edge::Round(0.11), e, (1.0 - e) * 16.0 + hump(spread) * 6.0);
            }
        }
        let count = grouped(self.data.songs);
        for (i, (line, size, y)) in [(tr_str("In total you listened to"), 23.0, 668.0), (count.as_str(), 65.0, 730.0), (tr_str("songs this year"), 23.0, 761.0)].into_iter().enumerate() {
            let k = i as f32;
            let (e, l) = (into(s, 0.15 + 0.08 * k, 1.2), gone(s, ZOOM - 0.1 + 0.05 * k, 0.8));
            self.say(line, words(size, 45.0 + 200.0 * (1.0 - e), y - 30.0 * l, e * (1.0 - l), (1.0 - e) * 16.0 + l * 12.0));
        }
        for (line, size, y, start) in [("1", 63.0, 648.0, 4.2), (tr_str("became your favorite"), 23.0, 686.0, 4.3)] {
            let (e, l) = (into(s, start, 1.0), gone(s, d, 0.7));
            self.say(line, words(size, 47.0, y + (1.0 - e) * 30.0 - l * 80.0, e * (1.0 - l), (1.0 - e) * 12.0 + l * 12.0));
        }
    }

    fn song(&mut self, s: f32) {
        let d = Chapter::Song.seconds();
        let (p, l) = (moved(s, 0.0, 1.3), gone(s, d, 1.2));
        let reach = self.reach();
        if s >= 0.0 {
            let mut order: Vec<i32> = (-reach..=reach).collect();
            order.sort_by_key(|j| std::cmp::Reverse(j.abs()));
            for j in order {
                let card = lerp(190.0, 273.0, p) * lerp(1.0, 0.7, l);
                let x = lerp(119.0 + 211.0 * j as f32, 69.0 + 277.0 * j as f32, p) + (273.0 - card) * 0.5 * l;
                let url = self.cover(Self::deck(j)).to_string();
                self.art(&url, 273.0, [x, lerp(349.0, 151.0, p) + 700.0 * l, card], Edge::Round(0.11), 1.0 - part(l, 0.85, 1.0), hump(p) * 6.0 + l * 20.0);
            }
        }
        let Some(TopSongEntry { song, plays }) = self.data.top_songs.first().cloned() else { return };
        let plays = tr_str("{n} plays").replace("{n}", &grouped(plays));
        let by = tr_str("by {artist}").replace("{artist}", &song.artist_names());
        let lines = [
            (tr_str("Top song"), 23.0, 34.0, 488.0, 0.6, false),
            (song.title.as_str(), 63.0, 39.0, 557.0, 0.72, false),
            (&plays, 56.0, 358.0, 675.0, 0.95, true),
            (&by, 23.0, 357.0, 715.0, 1.05, true),
        ];
        for (line, size, x, y, start, right) in lines {
            let (e, l) = (into(s, start, 1.0), gone(s, d - 0.05 + 0.1 * (start - 0.6), 0.8));
            let shift = if right { (60.0 * (1.0 - e), 0.0) } else { (0.0, 40.0 * (1.0 - e)) };
            let place = words(size, x + shift.0, y + shift.1 + 180.0 * l, e * (1.0 - l), (1.0 - e) * 13.0 + l * 14.0).within(330.0);
            self.say(line, if right { place.right() } else { place });
        }
    }

    fn albums(&mut self, s: f32) {
        const JITTER: [f32; 6] = [0.0, 9.0, -6.0, 14.0, -3.0, 8.0];
        let d = Chapter::Albums.seconds();
        let covers = &self.year.covers;
        let flow = 150.0 * (s - 2.2) - 560.0 * (1.0 - into(s, 0.0, 2.0)) + 520.0 * gone(s, d - 0.3, 1.7);
        let edge = self.span();
        let rush = (1.0 - into(s, 0.0, 2.0)) * 14.0 + hump(part(s, d - 0.3, d + 1.4)) * 16.0;
        if s > -0.5 && !covers.is_empty() {
            for lane in -4i32..=4 {
                let (x, y) = (226.0 + lane as f32 * 238.0, 198.0 + if lane.rem_euclid(2) == 1 { -120.0 } else { 0.0 });
                if x + 700.0 < edge.0 || x - 500.0 > edge.1 {
                    continue;
                }
                for k in -6i32..8 {
                    let along = k as f32 * 214.0 + flow;
                    let card = lerp(132.0, 186.0, into(s, 0.0, 2.2));
                    let bump = JITTER[k.rem_euclid(6) as usize];
                    let (cx, cy) = (x + along * 0.61 - bump * 0.79, y + along * 0.79 + bump * 0.61);
                    let url = covers[(lane * 5 + k).rem_euclid(covers.len() as i32) as usize].clone();
                    self.art(&url, 186.0, [cx - card * 0.5, cy - card * 0.5, card], Edge::Round(0.17), 1.0, rush);
                }
            }
        }
        let (e, l) = (into(s, 0.9, 1.1), gone(s, d, 1.4));
        let line = tr_str("This album\nmade your year");
        let (left, top) = self.at(30.0, 372.0 - (1.0 - e) * 40.0 + 420.0 * l);
        self.scene.push_opacity(e * (1.0 - l));
        self.scene.soft(Rect::new(left, top, 330.0 * self.u, 100.0 * self.u), 40.0 * self.u, 60.0 * self.u, Color::BLACK.with_alpha(0.55));
        self.scene.pop_opacity();
        self.say(line, words(39.0, 48.0, 414.0 - (1.0 - e) * 40.0 + 420.0 * l, e * (1.0 - l), (1.0 - e) * 12.0 + hump(l) * 14.0));
    }

    fn album(&mut self, s: f32) {
        let Some(YearAlbum { title, artist, cover, plays, first }) = self.data.top_albums.first().cloned() else { return };
        let d = Chapter::Album.seconds();
        let (e, l) = (into(s, 0.15, 1.3), gone(s, d, 0.9));
        let size = 342.0 * lerp(0.92, 1.0, e);
        self.art(&cover, 342.0, [29.0 + (342.0 - size) * 0.5, 126.0 - 520.0 * (1.0 - e) + 760.0 * l, size], Edge::Round(0.105), e * (1.0 - l), (1.0 - e) * 20.0 + l * 22.0);
        let plays = tr_str("{n} plays").replace("{n}", &grouped(plays));
        let line = format!("{artist} · {plays}");
        let size = if self.wide(&title, 38.0) > 335.0 { 28.0 } else { 38.0 };
        let title = self.folded(&title, size, 335.0);
        let under = if title.contains('\n') { 628.0 } else { 600.0 };
        for (words_, size, y, start) in [(tr_str("Top album"), 23.0, 521.0, 0.7), (title.as_str(), size, 562.0, 0.82), (&line, 20.0, under, 0.95)] {
            let (e, l) = (into(s, start, 1.0), gone(s, d + (start - 0.7) * 0.3, 0.9));
            self.say(words_, words(size, 35.0, y + (1.0 - e) * 30.0 + 420.0 * l, e * (1.0 - l), (1.0 - e) * 12.0 + l * 18.0).within(335.0));
        }
        let first = tr_str("first play: {day}").replace("{day}", &day_label(first.0, first.1));
        let (e, l) = (into(s, 1.4, 1.0), gone(s, d + 0.1, 0.9));
        self.say(&first, words(20.0, 353.0 + 50.0 * (1.0 - e), 799.0 + 200.0 * l, e * (1.0 - l), (1.0 - e) * 12.0 + l * 16.0).right());
    }

    fn genre(&mut self, s: f32) {
        const LAND: f32 = 4.6;
        const GAP: f32 = 82.0;
        const STACK: [[f32; 2]; 4] = [[-22.0, 135.0], [55.0, 197.0], [181.0, 292.0], [288.0, 405.0]];
        let d = Chapter::Genre.seconds();
        let names: Vec<String> = self.year.genres.iter().map(|g| tr(g.0.clone().into()).into_owned()).collect();
        if names.is_empty() {
            return;
        }
        let spins = (names.len() * 2 + 3).max(9) as f32;
        let (e, l) = (into(s, 0.0, 0.8), gone(s, d, 0.9));
        let p = part(s, 0.1, LAND);
        let u = -spins * (1.0 - p).powi(3);
        let landed = into(s, LAND - 0.2, 0.8);
        let rush = (spins * 3.0 * (1.0 - p).powi(2) / LAND * GAP / 60.0).min(20.0);
        let first = (u - (900.0 - 669.0) / GAP).floor() as i32 - 1;
        let last = (u + 669.0 / GAP).ceil() as i32 + 1;
        for i in first..=last {
            let ink = if i == 0 { lerp(0.5, 1.0, landed) } else { 0.5 * (1.0 - landed) };
            let name = &names[i.rem_euclid(names.len() as i32) as usize];
            self.say(name, words(63.0, 47.0, 669.0 + (u - i as f32) * GAP + 120.0 * l, ink * e * (1.0 - l), rush + l * 12.0).within(340.0));
        }
        let zoom = gone(s, 3.6, 1.4);
        for c in 0..8 {
            let e = into(s, 0.1 + 0.04 * c as f32, 1.1);
            let angle = TAU * c as f32 / 8.0 + 0.5 * s - PI * 0.5;
            let radius = lerp(70.0, 150.0, e) * (1.0 + 3.6 * zoom);
            let cover = lerp(70.0, 104.0, e) * (1.0 + 2.2 * zoom);
            let place = [200.5 + radius * angle.cos() - cover * 0.5, 437.0 + radius * angle.sin() - cover * 0.5, cover];
            let url = self.cover(c).to_string();
            self.art(&url, 200.0, place, Edge::Round(0.17), e * (1.0 - part(zoom, 0.75, 1.0)), (1.0 - e) * 10.0 + zoom * 18.0);
        }
        for (c, [x, y]) in STACK.into_iter().enumerate() {
            let (e, drain) = (into(s, 4.9 + 0.08 * c as f32, 1.2), gone(s, d, 1.3));
            let shift = 360.0 * (drain - 1.0 + e);
            let url = self.cover(c).to_string();
            self.art(&url, 172.0, [x + shift, y - 360.0 * (1.0 - e) + 480.0 * drain, 172.0], Edge::Round(0.17), e * (1.0 - part(drain, 0.8, 1.0)), (1.0 - e) * 16.0 + hump(drain) * 16.0);
        }
        let (e, l) = (into(s, 5.0, 1.0), gone(s, d + 0.05, 0.9));
        self.say(tr_str("your favorite genre"), words(23.0, 45.0, 705.0 + (1.0 - e) * 24.0 + 120.0 * l, e * (1.0 - l), (1.0 - e) * 10.0 + l * 12.0));
    }

    fn card(&mut self, s: f32, name: &str) {
        let (e, data) = (into(s, 0.25, 1.2), self.data.clone());
        if e <= 0.004 {
            return;
        }
        let lift = (1.0 - e) * 90.0;
        let (left, top) = self.at(20.0, 78.0 + lift);
        let panel = Rect::new(left, top, 361.0 * self.u, 622.0 * self.u);
        self.scene.push_opacity(e);
        self.scene.soft(Rect::new(panel.x, panel.y + 14.0 * self.u, panel.w, panel.h), 34.0 * self.u, 46.0 * self.u, Color::BLACK.with_alpha(0.4));
        self.scene.fill(panel, 34.0 * self.u, Color::hex(0x15161c).with_alpha(0.62));
        self.scene.stroke(panel, 34.0 * self.u, 1.2 * self.u, Color::WHITE.with_alpha(0.14));
        self.scene.pop_opacity();
        let show = |start: f32| into(s, start, 0.9);
        let rise = |start: f32| lift + (1.0 - into(s, start, 0.9)) * 26.0;
        self.mark(44.0, 100.0 + rise(0.5), 32.0, show(0.5), 0.0);
        self.say(&format!("Rewind {}", data.year), words(24.0, 86.0, 125.0 + rise(0.5), show(0.5), 0.0));
        self.say(name, words(14.0, 357.0, 121.0 + rise(0.5), show(0.5), 0.0).right().ink(0.66).within(96.0));
        for i in 0..4 {
            let start = 0.6 + 0.07 * i as f32;
            let url = if i < self.year.covers.len() { self.cover(i).to_string() } else { String::new() };
            self.art(&url, 90.0, [44.0 + i as f32 * 79.6, 152.0 + rise(start), 74.0], Edge::Round(0.16), show(start), 0.0);
        }
        let rolled = grouped((data.minutes as f32 * Curve::Ios.at(part(s, 0.9, 2.4))).round() as usize);
        self.say(&rolled, words(60.0, 42.0, 294.0 + rise(0.9), show(0.9), 0.0).within(200.0));
        self.say(tr_str("minutes of music"), words(15.0, 45.0, 317.0 + rise(0.95), show(0.95), 0.0).ink(0.72));
        for (i, (count, key)) in [(data.songs, "{n} songs"), (data.artists, "{n} artists"), (data.plays, "{n} total plays")].into_iter().enumerate() {
            let line = tr_str(key).replace("{n}", &grouped(count));
            self.say(&line, words(15.0, 357.0, 273.0 + 22.0 * i as f32 + rise(1.0), show(1.0), 0.0).right().ink(0.86).within(120.0));
        }
        let songs: Vec<(String, String)> = data.top_songs.iter().take(5).map(|s| (s.song.title.clone(), s.song.artist_names())).collect();
        let artists: Vec<(String, String)> = data.top_artists.iter().take(5).map(|a| (a.name.clone(), tr_str("{n} plays").replace("{n}", &grouped(a.plays)))).collect();
        for (x, wide, title, rows) in [(44.0, 158.0, "My top songs", songs), (218.0, 140.0, "My artists", artists)] {
            self.say(tr_str(title), words(13.0, x, 358.0 + rise(1.15), show(1.15), 0.0).ink(0.56));
            for (i, (line, under)) in rows.iter().enumerate() {
                let start = 1.25 + 0.09 * i as f32;
                let y = 385.0 + 39.0 * i as f32 + rise(start);
                let mut big = words(17.0, x, y, show(start), 0.0).within(wide);
                let mut small = words(11.5, x, y + 15.0, show(start), 0.0).ink(0.56).within(wide);
                (big.lead, small.lead) = (1.0, 1.0);
                self.say_clipped(line, big);
                self.say_clipped(under, small);
            }
        }
        let genre = self.year.genres.first().map(|g| tr(g.0.clone().into()).into_owned());
        let album = data.top_albums.first().map(|a| a.title.clone()).unwrap_or_default();
        let (title, value) = genre.map_or((tr_str("My album"), album), |g| (tr_str("My genre"), g));
        let day = day_label(data.biggest_day.0, data.biggest_day.1);
        for (x, wide, title, value) in [(44.0, 158.0, title, value.as_str()), (218.0, 140.0, tr_str("My biggest day"), &day)] {
            self.say(title, words(13.0, x, 598.0 + rise(1.8), show(1.8), 0.0).ink(0.56));
            self.say(value, words(24.0, x, 625.0 + rise(1.85), show(1.85), 0.0).within(wide));
        }
        let hour = tr_str("I listen most around {hour}").replace("{hour}", &hour_label(data.busiest_hour));
        self.say(&hour, words(14.0, 44.0, 668.0 + rise(1.95), show(1.95), 0.0).ink(0.72).within(313.0));
    }

    fn say_clipped(&mut self, s: &str, t: Words) {
        if t.show <= 0.004 {
            return;
        }
        let style = bold(t.size * self.u, t.ink).line_height(1.0).tracking(-0.03).wrap(t.width * self.u).lines(1);
        let (left, y) = self.at(t.x, t.y);
        self.scene.push_opacity(t.show);
        self.scene.text(self.text, s, left, y - BASELINE * t.size * self.u, &style);
        self.scene.pop_opacity();
    }
}

fn pill<'a>(ui: &mut Ui, me: Id, glyph: &'static str, words: &'static str, filled: bool) -> El<'a> {
    let (lit, press) = (hover(ui, me), bounce(ui, me, 1.03, 0.95));
    let (back, ink) = if filled { (Color::WHITE.lerp(Color::BLACK, 0.08 * lit), Color::BLACK) } else { (Color::WHITE.with_alpha(0.16 + 0.1 * lit), Color::WHITE) };
    row().id(me).h(42.0).px(18.0).gap(9.0).radius(21.0).center().no_shrink().bg(back).scale(press).child(icon(glyph, 15.0, ink)).child(text(words, bold(14.0, ink).lines(1)))
}

fn disc<'a>(ui: &mut Ui, me: Id, glyph: &'static str) -> El<'a> {
    let (lit, press) = (hover(ui, me), bounce(ui, me, 1.05, 0.9));
    row().id(me).size(38.0, 38.0).radius(19.0).center().no_shrink().bg(Color::BLACK.with_alpha(0.22 + 0.16 * lit)).scale(press).child(icon(glyph, 14.0, Color::WHITE))
}

impl Shell {
    pub(crate) fn open_year(&mut self) {
        self.yearly.open = true;
        self.yearly.story = Story::default();
        self.yearly.lay_out();
        self.backend.year();
    }

    pub(crate) fn year_seek(&mut self, at: f32) {
        self.yearly.story.at = at;
    }

    pub(crate) fn year_key(&mut self, key: &str) -> bool {
        match key {
            " " => self.yearly.story.toggle(),
            "right" => self.yearly.story.next(),
            "left" => self.yearly.story.back(),
            "escape" => self.yearly.open = false,
            _ => return false,
        }
        true
    }

    fn year_name(&self) -> String {
        self.profiles.active().map(|p| p.name.clone()).unwrap_or_default()
    }

    pub(crate) fn year_export(&mut self, scene: &mut Scene, text: &mut TextSystem) -> (u32, u32) {
        let (w, h) = EXPORT;
        scene.begin(w as f32, h as f32, 1.0);
        let name = self.year_name();
        let Some(data) = self.yearly.data.clone() else { return EXPORT };
        let u = h as f32 / TALL;
        let mut stage = Stage {
            scene,
            text,
            images: &mut self.images,
            backend: &self.backend,
            year: &self.yearly,
            data: &data,
            w: w as f32,
            h: h as f32,
            u,
            left: (w as f32 - WIDE * u) * 0.5,
            grain: 1.0,
        };
        stage.sky(&[Chapter::Card], &[0.0], 2.6);
        stage.card(30.0, &name);
        let made = tr_str("Made with Vinyl");
        let wide = stage.wide(made, 19.0);
        stage.mark((WIDE - wide - 32.0) * 0.5, 741.0, 24.0, 0.9, 0.0);
        stage.say(made, words(19.0, (WIDE - wide + 32.0) * 0.5, 760.0, 0.9, 0.0));
        EXPORT
    }

    pub(crate) fn year_picture(&self, width: u32, height: u32, rgba: Vec<u8>) {
        let year = self.yearly.data.as_ref().map_or(0, |d| d.year);
        self.backend.keep_picture(format!("Vinyl Rewind {year}.png"), width, height, rgba);
    }

    pub(crate) fn year_card_ready(&mut self) -> bool {
        let held = (210.0 * EXPORT.1 as f32 / TALL / 40.0).ceil() * 40.0;
        self.yearly.covers.iter().take(4).fold(true, |all, url| self.images.get(&self.backend, url, held, held, 1.0).is_some() && all)
    }
}

pub(super) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, h: f32) {
    let anim = animations_enabled(&shell.settings);
    let shown = ui.flag(id("year-open"), shell.yearly.open, if anim { 0.5 } else { 0.0 });
    shell.yearly.shown = shown;
    if shown <= 0.001 {
        return;
    }
    let (stage_id, close, hold, keep, listen, again) = (id("year-stage"), id("year-close"), id("year-hold"), id("year-keep"), id("year-listen"), id("year-again"));
    if ui.clicked(close) {
        shell.yearly.open = false;
    }
    if ui.clicked(hold) {
        shell.yearly.story.toggle();
    }
    if ui.clicked(again) {
        shell.yearly.story.restart();
    }
    if ui.clicked(keep) {
        shell.yearly.exporting = true;
    }
    if ui.clicked(listen) {
        let songs: Vec<_> = shell.yearly.data.iter().flat_map(|d| d.top_songs.iter().map(|s| s.song.clone())).collect();
        shell.play_list(songs, 0);
        shell.yearly.open = false;
    }
    if ui.clicked(stage_id) {
        match ui.input.pointer {
            Some((x, _)) if x < w * 0.25 => shell.yearly.story.back(),
            _ => shell.yearly.story.next(),
        }
    }
    let dt = ui.dt().min(0.05);
    if shell.yearly.open && shell.yearly.data.is_some() {
        shell.yearly.story.step(dt);
    }
    if !shell.yearly.story.paused {
        ui.keep_moving();
    }
    let name = shell.year_name();
    let full = Rect::new(0.0, 0.0, w, h);
    let fading = shown < 0.999;
    if fading {
        scene.push_layer(Layer::new(full).opacity(shown).scale(lerp(1.04, 1.0, shown)));
    }
    scene.fill(full, 0.0, Color::hex(0x35394a));
    let u = h / TALL;
    let grain = scene.scale();
    let (story, data) = (&shell.yearly.story, &shell.yearly.data);
    let (t, chapters, starts) = (story.at, story.chapters.clone(), story.starts.clone());
    if let Some(data) = data {
        let mut p = Stage { scene, text: text_system, images: &mut shell.images, backend: &shell.backend, year: &shell.yearly, data, w, h, u, left: (w - WIDE * u) * 0.5, grain };
        p.warm();
        p.sky(&chapters, &starts, t);
        let streak = data.streak.as_ref().and_then(|s| data.top_artists.iter().take(5).position(|a| a.name.eq_ignore_ascii_case(&s.0)));
        for (i, chapter) in chapters.iter().enumerate() {
            let s = t - starts[i];
            if s < -1.0 || s > chapter.seconds() + 1.9 && *chapter != Chapter::Card {
                continue;
            }
            match chapter {
                Chapter::Intro => p.intro(s),
                Chapter::Part => p.part(s),
                Chapter::Minutes => p.minutes(s),
                Chapter::Artist => p.top_artist(s),
                Chapter::Artists => p.artists(s, streak),
                Chapter::Streak => p.streak(s, streak),
                Chapter::Songs => p.songs(s),
                Chapter::Song => p.song(s),
                Chapter::Albums => p.albums(s),
                Chapter::Album => p.album(s),
                Chapter::Genre => p.genre(s),
                Chapter::Card => p.card(s, &name),
            }
        }
    }
    ui.render(scene, text_system, div().id(stage_id).w_full().h_full(), full);

    let story = &shell.yearly.story;
    if shell.yearly.missing {
        let words = text("Listen to a few more songs to unlock your Rewind.", bold(18.0, Color::WHITE));
        ui.render(scene, text_system, row().w_full().h_full().center().child(words), full);
    } else {
        let wide = (w - 300.0).clamp(180.0, 560.0);
        let count = chapters.len().max(1) as f32;
        let each = (wide - (count - 1.0) * 5.0) / count;
        for i in 0..chapters.len() {
            let x = (w - wide) * 0.5 + i as f32 * (each + 5.0);
            scene.fill(Rect::new(x, 22.0, each, 3.0), 1.5, Color::WHITE.with_alpha(0.28));
            let done = story.progress(i);
            if done > 0.0 {
                scene.fill(Rect::new(x, 22.0, (each * done).max(3.0), 3.0), 1.5, Color::WHITE.with_alpha(0.95));
            }
        }
    }
    let paused = story.paused;
    let left = row().gap(8.0).child(disc(ui, close, "close")).child(disc(ui, hold, if paused { "play" } else { "pause" }));
    ui.render(scene, text_system, left, Rect::new(16.0, 14.0, 90.0, 38.0));
    let last = chapters.last().map_or(0.0, |_| t - starts[starts.len() - 1]);
    if chapters.last() == Some(&Chapter::Card) && last > 1.4 {
        let e = ease_back(part(last, 1.6, 2.4));
        let buttons = row()
            .w_full()
            .h_full()
            .center()
            .gap(10.0)
            .opacity(part(last, 1.5, 2.1).max(0.002))
            .offset(0.0, 30.0 * (1.0 - e))
            .child(pill(ui, keep, "download", "Save picture", true))
            .child(pill(ui, listen, "play", "Play my songs", false))
            .child(pill(ui, again, "repeat", "Watch again", false));
        ui.render(scene, text_system, buttons, Rect::new(0.0, (724.0 * u).min(h - 60.0), w, 48.0));
    }
    if fading {
        scene.pop_layer();
    }
}
