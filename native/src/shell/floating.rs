use super::cover_fade::cover;
use super::effect_pictures::dot;
use super::player::{clock, round_button, wash};
use super::settings_prefs::{animations_enabled, high_bloom_enabled, pref_bool, pref_f32, romanize_enabled, set_pref};
use super::LyricsState;
use super::{lyrics, Shell, WindowRequest};
use crate::gfx::{Color, Fill, GlyphLook, Rect, Scene, TextSystem};
use crate::theme::{bold, font};
use crate::transport::{play_glyph, scrubbed, skip_glyph};
use crate::ui::{col, div, icon, id, row, text_paint, text_raw, Curve, El, Id, Ui};
use crate::widgets::{bounce, hover};
use serde_json::json;
use vinyl_core::lyrics::models::LyricLine;

const WIDTH: f32 = 480.0;
const LOW: f32 = 148.0;
const TALL: f32 = 640.0;
const COVER: f32 = 100.0;
const EDGE: f32 = 24.0;
const DISC: f32 = 45.0;
const PEEK: f32 = 30.0;
const TEXT_AT: f32 = EDGE + COVER + PEEK + 18.0;
const SLIDE: f32 = 0.42;
const TURN: f32 = 40.0;
const DIM: f32 = 0.42;
const ON: &[&str] = &["floating", "on"];

#[derive(Clone, PartialEq)]
pub(crate) struct Shown {
    song: Option<String>,
    line: Option<usize>,
    words: bool,
    playing: bool,
    liked: bool,
    tall: bool,
}

pub(crate) fn window_size(tall: bool) -> (f32, f32) {
    (WIDTH, if tall { TALL } else { LOW })
}

#[derive(Default)]
struct Slide {
    song: Id,
    line: usize,
    shown: String,
    before: String,
    since: f32,
}

#[derive(Clone, Copy, Default)]
struct Turning {
    angle: f32,
    speed: f32,
}

#[derive(Clone, Copy, Default)]
struct Steady {
    at: f64,
    ready: bool,
}

pub(super) fn steady(ui: &mut Ui, real: f64, playing: bool) -> f64 {
    let dt = f64::from(ui.dt());
    let kept = ui.memory::<Steady>(id("float-clock"));
    let guess = kept.at + if playing { dt } else { 0.0 };
    let away = real - guess;
    let at = if !kept.ready || !playing || away.abs() > 0.15 { real } else { guess + away * 0.1 };
    *kept = Steady { at, ready: true };
    at
}

pub(super) fn sung_up_to(line: &LyricLine, shown: &str, now: f64) -> Option<f32> {
    if line.words.is_empty() {
        return None;
    }
    let mut from = 0;
    let mut head = 0.0;
    for word in &line.words {
        let part = tidy(&word.text);
        let Some(at) = shown[from..].find(&part).map(|i| i + from) else { continue };
        let long = (word.end - word.start).max(0.05);
        let share = ((now - word.start) / long).clamp(0.0, 1.0) as f32;
        if share <= 0.0 {
            break;
        }
        head = at as f32 + part.len() as f32 * share;
        from = at + part.len();
    }
    Some(head)
}

fn sung_words<'a>(shown: String, head: Option<f32>) -> El<'a> {
    let style = bold(19.0, Color::WHITE).line_height(1.2).tracking(-0.02).lines(2);
    let owned = shown.clone();
    text_paint(shown, style, move |p, rect, style| {
        p.scene.text_glyphs(p.text, &owned, rect.x, rect.y, style, |g| {
            let lit = head.map_or(1.0, |head| ((head - g.start as f32) / 1.5).clamp(0.0, 1.0));
            GlyphLook::plain(Color::WHITE.with_alpha(DIM + (1.0 - DIM) * lit))
        });
    })
}

pub(super) fn tidy(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn small<'a>(ui: &mut Ui, me: Id, name: &'static str, size: f32, on: bool) -> El<'a> {
    let lit = hover(ui, me);
    let press = bounce(ui, me, 1.06, 0.88);
    let ink = Color::WHITE.with_alpha(if on { 1.0 } else { 0.62 + 0.38 * lit });
    row().id(me).size(size, size).radius(size * 0.5).center().no_shrink().bg(Color::WHITE.with_alpha(0.14 * lit)).scale(press).child(icon(name, size * 0.5, ink))
}

impl Shell {
    pub(crate) fn floating_on(&self) -> bool {
        cfg!(any(target_os = "linux", windows)) && pref_bool(&self.settings, ON, false)
    }

    pub(crate) fn set_floating(&mut self, on: bool) {
        set_pref(&mut self.settings, ON, json!(on));
        self.backend.update_settings(self.settings.clone());
    }

    pub(crate) fn floating_tall(&self) -> bool {
        pref_bool(&self.settings, &["floating", "tall"], false)
    }

    fn flip_floating(&mut self) {
        let tall = self.floating_tall();
        set_pref(&mut self.settings, &["floating", "tall"], json!(!tall));
        self.backend.update_settings(self.settings.clone());
    }

    pub(crate) fn floating_spot(&self) -> Option<(f64, f64)> {
        let at = |key: &str| pref_f32(&self.settings, &["floating", key], f32::NAN) as f64;
        Some((at("x"), at("y"))).filter(|(x, y)| x.is_finite() && y.is_finite())
    }

    pub(crate) fn keep_floating_spot(&mut self, x: i32, y: i32) {
        if self.floating_spot() != Some((x as f64, y as f64)) {
            set_pref(&mut self.settings, &["floating", "x"], json!(x));
            set_pref(&mut self.settings, &["floating", "y"], json!(y));
            self.backend.update_settings(self.settings.clone());
        }
    }

    fn floating_clock(&self) -> f64 {
        self.on_lyrics(self.position())
    }

    pub(super) fn on_lyrics(&self, position: f64) -> f64 {
        (position + self.lyrics_offset_ms() as f64 / 1000.0).max(0.0)
    }

    pub(crate) fn prepare_floating(&mut self) {
        if let (LyricsState::Nothing, Some(song)) = (&self.lyrics, self.current.clone()) {
            self.lyrics = LyricsState::Finding;
            self.backend.lyrics(song, crate::backend::LyricsPick::Usual);
        }
    }

    pub(crate) fn picture_landed(&mut self) -> bool {
        std::mem::take(&mut self.picture_landed)
    }

    pub(crate) fn floating_shown(&self) -> Shown {
        Shown {
            song: self.current.as_ref().map(|song| song.id.clone()),
            line: lyrics::sung_line(self.shown_lyrics(), self.floating_clock()),
            words: matches!(self.shown_lyrics(), LyricsState::Found(_)),
            playing: self.playing(),
            liked: self.current_liked(),
            tall: self.floating_tall(),
        }
    }

    fn floating_actions(&mut self, ui: &mut Ui) {
        if ui.clicked(id("float-prev")) {
            self.previous();
        }
        if ui.clicked(id("float-play")) {
            self.toggle_play();
        }
        if ui.clicked(id("float-next")) {
            self.next();
        }
        if ui.clicked(id("float-like")) {
            self.toggle_like();
        }
        if ui.clicked(id("float-close")) {
            self.set_floating(false);
        }
        if ui.clicked(id("float-tall")) {
            self.flip_floating();
        }
        #[cfg(any(target_os = "linux", windows))]
        if ui.clicked(id("float-cover")) {
            self.window_request = Some(WindowRequest::Show);
        }
        let seek = id("float-seek");
        if let Some(share) = ui.scrub_fraction(seek).filter(|_| ui.released_from(seek)) {
            self.seek(f64::from(share) * self.duration());
        }
    }

    fn floating_record(&mut self, ui: &mut Ui, scene: &mut Scene, url: &str, anim: bool) {
        let playing = self.playing();
        let dt = ui.dt().min(0.05);
        let out = ui.anim(id("float-disc"), if playing { 1.0 } else { 0.0 }, if anim { 0.7 } else { 0.0 }, Curve::Ios);
        let turning = ui.memory::<Turning>(id("float-turn"));
        let wanted = if playing && anim { 1.0 } else { 0.0 };
        turning.speed += (wanted - turning.speed) * (1.0 - (-dt * 2.6).exp());
        if (wanted - turning.speed).abs() < 0.004 {
            turning.speed = wanted;
        }
        turning.angle = (turning.angle + dt * TURN * turning.speed) % 360.0;
        let (angle, moving) = (turning.angle.to_radians(), turning.speed > 0.0);
        if moving {
            ui.keep_moving();
        }
        let lit = hover(ui, id("float-cover"));
        let press = bounce(ui, id("float-cover"), 1.02, 0.96);
        let scale = scene.scale();
        let art = cover(ui, id("float-art"), url, anim, |u| self.images.get(&self.backend, u, COVER, COVER, scale));
        let round = Rect::new(EDGE, EDGE, COVER, COVER);
        let centre = (EDGE + COVER * 0.5 + (COVER * 0.5 + PEEK - DISC) * out, EDGE + COVER * 0.5);
        if out > 0.01 {
            scene.soft(Rect::new(centre.0 - DISC, centre.1 - DISC + 5.0, DISC * 2.0, DISC * 2.0), DISC, 14.0, Color::BLACK.with_alpha(0.35));
            dot(scene, centre, DISC, Color::hex(0x0c0c0e));
            for k in 1..=7 {
                let r = DISC - 3.0 * k as f32;
                scene.stroke(Rect::new(centre.0 - r, centre.1 - r, r * 2.0, r * 2.0), r, 0.7, Color::WHITE.with_alpha(0.05 + 0.03 * (k % 2) as f32));
            }
            scene.push_turn(angle, centre);
            for side in [-1.0f32, 1.0] {
                let shine = Rect::new(centre.0 + if side < 0.0 { -DISC + 2.0 } else { DISC * 0.52 }, centre.1 - 1.4, DISC * 0.48 - 2.0, 2.8);
                scene.soft(shine, 1.4, 5.0, Color::WHITE.with_alpha(0.2));
            }
            scene.pop_turn();
            let label = DISC * 0.42;
            let paper = Rect::new(centre.0 - label, centre.1 - label, label * 2.0, label * 2.0);
            for (image, alpha) in [art.under, art.over].into_iter().flatten() {
                scene.image_spun(image, paper, label, angle, alpha);
            }
            dot(scene, centre, 2.4, Color::hex(0x0c0c0e));
        }
        scene.push_transform(press, (EDGE + COVER * 0.5, EDGE + COVER * 0.5), (0.0, 0.0));
        scene.soft(Rect::new(EDGE, EDGE + 6.0, COVER, COVER), 14.0, 18.0, Color::BLACK.with_alpha(0.4));
        if art.gap() > 0.001 {
            scene.fill(round, 14.0, Color::hex(0x26272b));
        }
        art.draw(scene, round, 14.0, 1.0);
        scene.fill(round, 14.0, Color::BLACK.with_alpha(0.3 * lit));
        scene.stroke(round, 14.0, 1.0, Color::WHITE.with_alpha(0.12));
        scene.pop_transform();
    }

    fn floating_line<'a>(&self, ui: &mut Ui, now: f64, anim: bool) -> Option<(El<'a>, String)> {
        let song = id(self.current.as_ref()?.id.as_str());
        let (line, at, coming) = lyrics::sung_and_coming(self.shown_lyrics(), now)?;
        let shown = tidy(&line.text);
        let coming = coming.map(|l| tidy(&l.text)).unwrap_or_default();
        let time = ui.time();
        let slide = ui.memory::<Slide>(id("float-slide"));
        if slide.song != song || slide.line != at || slide.shown != shown {
            slide.before = if slide.song == song { std::mem::take(&mut slide.shown) } else { String::new() };
            (slide.song, slide.line, slide.shown, slide.since) = (song, at, shown.clone(), time);
        }
        let t = if anim { Curve::Ios.at(((time - slide.since) / SLIDE).clamp(0.0, 1.0)) } else { 1.0 };
        let before = if t < 1.0 { slide.before.clone() } else { String::new() };
        if t < 1.0 {
            ui.keep_moving();
        }
        let whole = || col().absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).justify_center();
        let fresh = whole().offset(0.0, 18.0 * (1.0 - t)).opacity(t.max(0.002)).child(sung_words(shown.clone(), sung_up_to(line, &shown, now)));
        let mut stack = div().w_full().h_full();
        if !before.is_empty() {
            stack = stack.child(whole().offset(0.0, -18.0 * t).opacity(1.0 - t).child(sung_words(before, None)));
        }
        Some((stack.child(fresh), coming))
    }

    fn floating_controls<'a>(&self, ui: &mut Ui, position: f64) -> El<'a> {
        let (back, play, on, like) = (id("float-prev"), id("float-play"), id("float-next"), id("float-like"));
        let (went_back, went_on) = (ui.clicked(back), ui.clicked(on));
        let glyph = skip_glyph(ui, back, true, went_back, (17.0, 12.0), Color::WHITE);
        let prev = round_button(ui, back, glyph, 32.0);
        let glyph = play_glyph(ui, play, self.playing(), (14.0, 17.0), Color::WHITE);
        let play = round_button(ui, play, glyph, 36.0);
        let glyph = skip_glyph(ui, on, false, went_on, (17.0, 12.0), Color::WHITE);
        let next = round_button(ui, on, glyph, 32.0);
        let liked = self.current_liked();
        let like = small(ui, like, if liked { "heartFilled" } else { "heart" }, 32.0, liked);
        let time = text_raw(format!("{} / {}", clock(position), clock(self.duration())), font(11.5, Color::WHITE.with_alpha(0.66)).lines(1));
        row().w_full().h_full().align_center().gap(4.0).child(prev).child(play).child(next).child(like).child(div().grow(1.0)).child(time.no_shrink())
    }

    pub(crate) fn draw_floating(&mut self, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, h: f32) {
        self.floating_actions(ui);
        let anim = animations_enabled(&self.settings);
        let tall = self.floating_tall() && h > LOW * 2.0;
        let song = self.current.clone();
        let url = song.as_ref().map(|s| self.backend.downloads.song_cover(s)).unwrap_or_default();
        let time = ui.time();
        let position = steady(ui, self.position(), self.playing());
        let now = self.on_lyrics(position);
        let position = scrubbed(ui, id("float-seek"), position, self.duration());
        let full = Rect::new(0.0, 0.0, w, h);

        wash(self, ui, scene, w, h, time, &url, anim);
        scene.fill(full, 0.0, Color::BLACK.with_alpha(0.34));
        let shade = Fill::Linear { from: (0.0, h), to: (0.0, h - 90.0), start: Color::BLACK.with_alpha(0.3), end: Color::TRANSPARENT };
        scene.fill(Rect::new(0.0, h - 90.0, w, 90.0), 0.0, shade);
        self.floating_record(ui, scene, &url, anim);
        ui.render(scene, text_system, div().id(id("float-cover")).w_full().h_full(), Rect::new(EDGE, EDGE, COVER, COVER));

        let inside = ui.input.pointer.is_some() || ui.dragging(id("float-seek"));
        let over = ui.flag(id("float-inside"), inside, if anim { 0.24 } else { 0.0 });
        let open = if tall { 1.0 } else { over };
        let title = song.as_ref().map_or_else(|| crate::i18n::tr_str("Nothing playing").to_string(), |s| s.title.clone());
        let artist = song.as_ref().map(|s| s.artist_names()).unwrap_or_default();
        let wide = w - TEXT_AT - 22.0;
        let line = if tall { None } else { self.floating_line(ui, now, anim) };

        let corner = 58.0 * over;
        let small_name = if artist.is_empty() { title.clone() } else { format!("{title} · {artist}") };
        let (middle, coming) = match line {
            Some((words, coming)) => {
                let name = text_raw(small_name, font(12.0, Color::WHITE.with_alpha(0.7)).lines(1));
                ui.render(scene, text_system, row().w_full().h_full().align_center().child(name), Rect::new(TEXT_AT, 19.0, wide - corner, 18.0));
                (words, coming)
            }
            None => {
                let by = text_raw(artist, font(13.5, Color::WHITE.with_alpha(0.7)).lines(1));
                let name = text_raw(title, bold(19.0, Color::WHITE).line_height(1.2).tracking(-0.02).lines(if tall { 1 } else { 2 }));
                (col().w_full().h_full().justify_center().gap(4.0).child(name).child(by), String::new())
            }
        };
        ui.render(scene, text_system, middle, Rect::new(TEXT_AT, 40.0, wide, 52.0));

        let low = Rect::new(TEXT_AT, 93.0, wide, 34.0);
        if open < 0.99 && !coming.is_empty() {
            let next = text_raw(coming, font(13.0, Color::WHITE.with_alpha(0.5)).lines(1));
            ui.render(scene, text_system, row().w_full().h_full().align_center().opacity(1.0 - open).offset(0.0, -5.0 * open).child(next), low);
        }
        if open > 0.01 {
            let controls = self.floating_controls(ui, position).opacity(open).offset(0.0, 6.0 * (1.0 - open));
            ui.render(scene, text_system, controls, Rect::new(TEXT_AT - 8.0, low.y, wide + 8.0, low.h));
        }
        if over > 0.01 {
            let shape = if tall { "winMin" } else { "lyrics" };
            let buttons = row().w_full().h_full().justify_end().align_center().gap(4.0).opacity(over);
            let buttons = buttons.child(small(ui, id("float-tall"), shape, 26.0, false)).child(small(ui, id("float-close"), "close", 26.0, false));
            ui.render(scene, text_system, buttons, Rect::new(w - 76.0, 12.0, 64.0, 28.0));
        }

        let seek = id("float-seek");
        let share = if self.duration() > 0.0 { (position / self.duration()) as f32 } else { 0.0 };
        let share = share.clamp(0.0, 1.0);
        let grab = hover(ui, seek).max(if ui.dragging(seek) { 1.0 } else { 0.0 });
        ui.render(scene, text_system, div().id(seek).w_full().h_full(), Rect::new(TEXT_AT, 126.0, wide, 14.0));
        let thick = 3.0 + 2.0 * grab;
        let track = Rect::new(TEXT_AT, 133.0 - thick * 0.5, wide, thick);
        scene.fill(track, thick * 0.5, Color::WHITE.with_alpha(0.22));
        scene.fill(Rect::new(track.x, track.y, (wide * share).max(thick), thick), thick * 0.5, Color::WHITE.with_alpha(0.92));
        if grab > 0.01 {
            dot(scene, (track.x + wide * share, 133.0), 5.0 * grab, Color::WHITE);
        }

        if tall {
            self.floating_lyrics(ui, scene, text_system, Rect::new(0.0, LOW, w, h - LOW), now, anim);
        }
        scene.stroke(full.outset(-0.5), 8.0, 1.0, Color::WHITE.with_alpha(0.1));
    }

    fn floating_lyrics(&mut self, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, area: Rect, now: f64, anim: bool) {
        let size = 25.0 * (self.settings.lyrics_size as f32).clamp(0.8, 1.35);
        let look = lyrics::LyricsLook {
            view: id("float-lyrics"),
            size,
            gap: size * 0.8,
            pad: (area.h * 0.12, size * 1.5, area.h * 0.55, EDGE),
            follow_at: 0.3,
            blur_step: size * 0.06,
            blur_enabled: self.settings.lyrics_blur,
            high_bloom: high_bloom_enabled(&self.settings),
            romanize: romanize_enabled(&self.settings),
            animations: anim,
            bloom_shader: self.lyrics_bloom.clone(),
            edge_fade: true,
        };
        if let Some(t) = lyrics::clicked_time(ui, &look, self.shown_lyrics()) {
            self.seek_to_lyric(t);
        }
        let sung = lyrics::sung_line(self.shown_lyrics(), now);
        lyrics::follow(ui, &look, self.shown_lyrics(), sung);
        let words = col().w_full().h_full().child(lyrics::view(ui, self.shown_lyrics(), sung, &look, now));
        ui.render(scene, text_system, words, area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vinyl_core::lyrics::models::LyricWord;

    #[test]
    fn the_sung_part_follows_each_word() {
        let word = |text: &str, start: f64, end: f64| LyricWord { text: text.into(), start, end, space_after: true };
        let line = LyricLine {
            id: 0,
            time: 1.0,
            text: "hola  mi amor".into(),
            words: vec![word("hola ", 1.0, 2.0), word("mi", 2.0, 2.5), word("amor", 3.0, 4.0)],
            agent: None,
            backing: None,
            end: None,
            sub_line: None,
            is_opposite_voice: false,
            is_group_voice: false,
            ruby: Vec::new(),
        };
        let shown = tidy(&line.text);
        let at = |t: f64| sung_up_to(&line, &shown, t).unwrap();
        assert_eq!((at(0.5), at(1.5), at(2.7), at(9.0)), (0.0, 2.0, 7.0, shown.len() as f32));
        assert_eq!(sung_up_to(&LyricLine { words: Vec::new(), ..line.clone() }, &shown, 2.0), None);
    }
}
