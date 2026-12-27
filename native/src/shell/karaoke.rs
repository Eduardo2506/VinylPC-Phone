use super::effect_pictures::dot;
use super::floating::{sung_up_to, tidy};
use super::player::{clock, wash};
use super::settings_prefs::{animations_enabled, pref_f32, set_pref};
use super::visualizer::tones_of;
use super::{LyricsState, Shell, WindowRequest};
use crate::gfx::{Align, Color, Fill, GlyphLook, Rect, Scene, TextSystem};
use crate::theme::{bold, font, TEXT};
use crate::transport::{play_glyph, skip_glyph};
use crate::ui::{col, div, icon, id, paint, row, text, text_raw, Curve, El, Id, Spring, Ui};
use crate::widgets::{bounce, hover, slider};
use vinyl_core::lyrics::models::LyricLine;

const REST: f32 = 2.8;
const VOICE: f32 = 0.1;
const LEAD: f64 = 2.4;
const REACH: f32 = 6.0;

#[derive(Default)]
pub(crate) struct KaraokeUi {
    pub open: bool,
    pub shown: f32,
    pub pinned: bool,
    pub tone: f32,
    grew: bool,
    clock: f32,
    moved_at: f32,
    pointer: Option<(f32, f32)>,
    song: String,
    spot: Spring,
}

impl KaraokeUi {
    pub fn awake(&self) -> bool {
        self.pinned || self.clock - self.moved_at < REST
    }

    pub fn covers(&self) -> bool {
        self.open && self.shown > 0.999
    }

    pub fn hides_pointer(&self) -> bool {
        self.open && self.shown > 0.9 && !self.awake()
    }
}

pub(super) struct Verse {
    pub at: usize,
    pub head: Option<f32>,
    pub wait: Option<f64>,
}

pub(super) fn ends(line: &LyricLine, next: Option<&LyricLine>) -> f64 {
    let sung = line.end.or_else(|| line.words.last().map(|w| w.end));
    match (sung, next) {
        (Some(sung), Some(next)) => sung.min(next.time),
        (Some(sung), None) => sung,
        (None, Some(next)) => next.time,
        (None, None) => line.time + 5.0,
    }
}

pub(super) fn verse(lines: &[&LyricLine], now: f64) -> Option<Verse> {
    let first = lines.first()?;
    if now < first.time {
        return Some(Verse { at: 0, head: Some(0.0), wait: Some(first.time - now) });
    }
    let at = lines.iter().take_while(|l| l.time <= now).count() - 1;
    let next = lines.get(at + 1).copied();
    if let Some(next) = next.filter(|n| now > ends(lines[at], Some(n)) + 0.8 && n.time - ends(lines[at], Some(n)) > LEAD + 1.2) {
        return Some(Verse { at: at + 1, head: Some(0.0), wait: Some(next.time - now) });
    }
    let line = lines[at];
    let head = sung_up_to(line, &tidy(&line.text), now).or_else(|| {
        let long = (ends(line, next) - line.time).clamp(0.6, 7.0);
        Some(tidy(&line.text).len() as f32 * ((now - line.time) / long).clamp(0.0, 1.0) as f32)
    });
    Some(Verse { at, head, wait: None })
}

pub(super) fn round<'a>(ui: &mut Ui, me: Id, size: f32, glyph: El<'a>) -> El<'a> {
    let (lit, press) = (hover(ui, me), bounce(ui, me, 1.05, 0.9));
    row().id(me).size(size, size).radius(size * 0.5).center().no_shrink().bg(Color::WHITE.with_alpha(0.1 + 0.1 * lit)).scale(press).child(glyph)
}

impl Shell {
    pub(crate) fn voice_level(&self) -> f32 {
        pref_f32(&self.settings, &["karaoke", "voice"], VOICE).clamp(0.0, 1.0)
    }

    pub(crate) fn sing(&mut self) {
        let cut = if self.karaoke.open { 1.0 - self.voice_level() } else { 0.0 };
        self.player.cut_voice(cut);
        let mut fx = super::effects::build_fx(&self.settings);
        fx.semitones = (fx.semitones + if self.karaoke.open { self.karaoke.tone } else { 0.0 }).clamp(-12.0, 12.0);
        self.player.set_fx(fx);
    }

    pub(crate) fn open_karaoke(&mut self) {
        if self.karaoke.open || self.current.is_none() {
            return;
        }
        self.prepare_floating();
        self.karaoke.open = true;
        self.karaoke.tone = 0.0;
        self.karaoke.moved_at = self.karaoke.clock;
        self.sing();
        if !self.fullscreen && !crate::system::MOBILE {
            self.karaoke.grew = true;
            self.window_request = Some(WindowRequest::ToggleFullscreen);
        }
    }

    pub(crate) fn preview_karaoke(&mut self) {
        self.prepare_floating();
        self.karaoke.open = true;
        self.karaoke.pinned = true;
        self.sing();
    }

    pub(crate) fn close_karaoke(&mut self) {
        self.karaoke.open = false;
        self.sing();
        if std::mem::take(&mut self.karaoke.grew) && self.fullscreen {
            self.window_request = Some(WindowRequest::ExitFullscreen);
        }
    }

    pub(crate) fn karaoke_key(&mut self, key: &str) -> bool {
        match key {
            "escape" | "k" => self.close_karaoke(),
            "right" => self.seek(self.position() + 5.0),
            "left" => self.seek((self.position() - 5.0).max(0.0)),
            "f" => self.window_request = Some(WindowRequest::ToggleFullscreen),
            _ => return false,
        }
        true
    }

    fn karaoke_clock(&self) -> f64 {
        let late = f64::from(self.player.voice_delay());
        (self.position() - late + self.lyrics_offset_ms() as f64 / 1000.0).max(0.0)
    }
}

pub(super) fn words(scene: &mut Scene, text_system: &mut TextSystem, line: &str, place: Rect, size: f32, head: Option<f32>, tint: Color, alpha: f32) {
    let style = bold(size, Color::WHITE).line_height(1.16).tracking(-0.025).wrap(place.w).lines(3).align(Align::Center);
    scene.text_glyphs(text_system, line, place.x, place.y, &style, |g| {
        let lit = head.map_or(0.0, |head| ((head - g.start as f32) / 1.2).clamp(0.0, 1.0));
        GlyphLook::plain(Color::WHITE.lerp(tint, lit).with_alpha(alpha))
    });
}

fn bright(c: Color) -> Color {
    let top = c.r.max(c.g).max(c.b).max(0.01);
    let even = Color::rgba(c.r / top, c.g / top, c.b / top, 1.0);
    let gap = even.r.min(even.g).min(even.b);
    if gap > 0.72 {
        Color::hex(0xffd45c)
    } else {
        even.lerp(Color::WHITE, 0.16)
    }
}

pub(super) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, h: f32) {
    let anim = animations_enabled(&shell.settings);
    let shown = ui.flag(id("karaoke-open"), shell.karaoke.open, if anim { 0.45 } else { 0.0 });
    shell.karaoke.shown = shown;
    if shown <= 0.001 {
        return;
    }
    if shell.current.is_none() && shell.karaoke.open {
        shell.close_karaoke();
    }
    let [close, grow, back, play, on, again, lower, higher, seek] =
        ["kar-close", "kar-grow", "kar-prev", "kar-play", "kar-next", "kar-again", "kar-lower", "kar-higher", "kar-seek"].map(id);
    if ui.clicked(close) {
        shell.close_karaoke();
    }
    if ui.clicked(grow) {
        shell.window_request = Some(WindowRequest::ToggleFullscreen);
    }
    if ui.clicked(play) {
        shell.toggle_play();
    }
    if ui.clicked(back) {
        shell.previous();
    }
    if ui.clicked(on) {
        shell.next();
    }
    if ui.clicked(again) {
        shell.seek(0.0);
    }
    for (me, step) in [(lower, -1.0), (higher, 1.0)] {
        if ui.clicked(me) {
            shell.karaoke.tone = (shell.karaoke.tone + step).clamp(-REACH, REACH);
            shell.sing();
        }
    }
    let duration = shell.duration();
    if let Some(share) = ui.scrub_fraction(seek).filter(|_| ui.released_from(seek) || ui.clicked(seek)) {
        shell.seek(f64::from(share) * duration);
    }

    let dt = ui.dt().min(0.05);
    let pointer = ui.input.pointer;
    let state = &mut shell.karaoke;
    state.clock += dt;
    if pointer != state.pointer || ui.input.down {
        state.pointer = pointer;
        state.moved_at = state.clock;
    }
    if shell.playing() || shell.karaoke.awake() {
        ui.keep_moving();
    }
    let song = shell.current.clone();
    let url = song.as_ref().map(|s| shell.backend.downloads.song_cover(s)).unwrap_or_default();
    let fresh = song.as_ref().map(|s| s.id.clone()).unwrap_or_default();
    if shell.karaoke.song != fresh {
        shell.karaoke.song = fresh;
        shell.karaoke.spot = Spring::at(0.0);
        if shell.karaoke.open {
            shell.prepare_floating();
        }
    }

    let full = Rect::new(0.0, 0.0, w, h);
    scene.push_opacity(shown);
    wash(shell, ui, scene, w, h, ui.time(), &url, anim);
    scene.fill(full, 0.0, Color::BLACK.with_alpha(0.5));
    scene.fill(full, 0.0, Fill::Radial { center: (w * 0.5, h * 0.46), radius: (w * 0.62, h * 0.6), inner: Color::BLACK.with_alpha(0.22), outer: Color::BLACK.with_alpha(0.0), eased: true });
    ui.render(scene, text_system, div().id(id("kar-stage")).w_full().h_full(), full);

    let tint = bright(shell.images.grid(&url).map_or(Color::WHITE, |g| tones_of(g)[0]));
    let now = shell.karaoke_clock();
    let awake = shell.karaoke.awake() || !shell.playing();
    let size = (w * 0.05).clamp(30.0, 88.0).min(h * 0.095);
    let lane = Rect::new(w * 0.08, 0.0, w * 0.84, h);
    let state = &mut shell.karaoke;
    let found = match shell.lyrics {
        LyricsState::Found(ref found) if !found.lines.is_empty() => Some(found),
        _ => None,
    };
    match found {
        Some(found) if found.is_synced => {
            let lines: Vec<&LyricLine> = found.lines.iter().filter(|l| !l.text.trim().is_empty()).collect();
            if let Some(verse) = verse(&lines, now) {
                let target = verse.at as f32;
                if !anim || (state.spot.x - target).abs() > 2.5 {
                    state.spot = Spring::at(target);
                } else if !state.spot.settled(target) {
                    state.spot.step(target, 95.0, 0.95, dt);
                    ui.keep_moving();
                }
                let spot = state.spot.x;
                let mut tall = |i: usize| {
                    let style = bold(size, Color::WHITE).line_height(1.16).tracking(-0.025).wrap(lane.w).lines(3).align(Align::Center);
                    text_system.layout(&tidy(&lines[i].text), &style, scene.scale()).height
                };
                let from = verse.at.saturating_sub(2);
                let to = (verse.at + 3).min(lines.len() - 1);
                let heights: Vec<f32> = (from..=to).map(&mut tall).collect();
                let gap = size * 0.62;
                let share = |i: usize| (1.0 - (i as f32 - spot).abs()).clamp(0.0, 1.0);
                let scale = |i: usize| 0.56 + 0.44 * Curve::Ease.at(share(i));
                let mut tops = vec![0.0f32; heights.len()];
                for k in 1..heights.len() {
                    tops[k] = tops[k - 1] + heights[k - 1] * scale(from + k - 1) + gap;
                }
                let middle = |k: usize| tops[k] + heights[k] * scale(from + k) * 0.5;
                let at = (spot - from as f32).clamp(0.0, (heights.len() - 1) as f32);
                let k = (at as usize).min(heights.len().saturating_sub(2));
                let rest = if heights.len() > 1 { middle(k) + (middle(k + 1) - middle(k)) * (at - k as f32) } else { middle(0) };
                for (k, tall) in heights.iter().enumerate() {
                    let i = from + k;
                    let away = (i as f32 - spot).abs();
                    let past = i as f32 <= spot - 0.5;
                    let alpha = (1.0 - away * if past { 0.72 } else { 0.42 }).clamp(0.0, 1.0);
                    let y = h * 0.45 - rest + tops[k];
                    let s = scale(i);
                    let floor = if awake { h - 140.0 } else { h - 16.0 };
                    let alpha = alpha * ((floor - y - tall * s) / 40.0 + 0.4).clamp(0.0, 1.0);
                    if alpha <= 0.01 {
                        continue;
                    }
                    let head = if i == verse.at { verse.head } else if i < verse.at { Some(f32::MAX) } else { None };
                    scene.push_transform(s, (w * 0.5, y), (0.0, 0.0));
                    words(scene, text_system, &tidy(&lines[i].text), Rect::new(lane.x, y, lane.w, *tall), size, head, tint, alpha);
                    scene.pop_transform();
                }
                if let Some(wait) = verse.wait.filter(|w| *w > 0.0) {
                    let y = h * 0.45 - heights[verse.at - from] * 0.5 - size * 0.62;
                    for k in 0..4 {
                        let due = wait - k as f64;
                        let lit = (1.0 - due).clamp(0.0, 1.0) as f32;
                        let still = if wait > 4.0 { 0.32 + 0.12 * (ui.time() * 2.4 - k as f32 * 0.7).sin() } else { 0.36 };
                        let x = w * 0.5 + (1.5 - k as f32) * size * 0.42;
                        dot(scene, (x, y), size * (0.1 + 0.05 * (1.0 - lit)), tint.with_alpha(still * (1.0 - lit) + (1.0 - still) * (1.0 - lit) * if wait < 4.0 { 1.0 } else { 0.0 }));
                    }
                }
            }
        }
        _ => {
            let (title, under) = match (&shell.lyrics, found) {
                (_, Some(_)) => ("These lyrics have no timing", "They can't follow the music, but the voice is turned down."),
                (LyricsState::Finding | LyricsState::Nothing, _) => ("Looking for the lyrics…", "The voice is already turned down."),
                _ => ("No lyrics for this song", "The voice is turned down, sing it from memory."),
            };
            let note = col().w_full().align_center().gap(10.0).child(text(title, bold(size * 0.62, TEXT).lines(2).align(Align::Center))).child(text(under, font(16.0, Color::WHITE.with_alpha(0.7)).lines(2).align(Align::Center)));
            ui.render(scene, text_system, note, Rect::new(lane.x, h * 0.38, lane.w, 160.0));
        }
    }

    let awake = ui.anim(id("kar-awake"), if shell.karaoke.awake() || !shell.playing() { 1.0 } else { 0.0 }, 0.4, Curve::Ios);
    let progress = if duration > 0.0 { (shell.position() / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let line = Rect::new(0.0, h - 4.0, w, 4.0);
    scene.fill(line, 0.0, Color::WHITE.with_alpha(0.14 * (1.0 - awake)));
    scene.fill(Rect::new(0.0, line.y, w * progress, 4.0), 0.0, tint.with_alpha(0.9 * (1.0 - awake)));
    if awake > 0.004 {
        scene.push_opacity(awake);
        let discs = row().gap(10.0).child(round(ui, close, 38.0, icon("close", 14.0, TEXT))).child(round(ui, grow, 38.0, icon("expand", 14.0, TEXT)));
        ui.render(scene, text_system, discs, Rect::new(20.0, 20.0, 90.0, 38.0));
        if let Some(song) = &song {
            let names = col()
                .w_full()
                .align_center()
                .gap(2.0)
                .child(text_raw(song.title.clone(), bold(16.0, TEXT).lines(1)).max_w(w * 0.5))
                .child(text_raw(song.artist_names(), font(13.5, Color::WHITE.with_alpha(0.68)).lines(1)).max_w(w * 0.5));
            ui.render(scene, text_system, names, Rect::new(0.0, 20.0, w, 44.0));
        }
        let level = shell.voice_level();
        let (bar, moved) = slider(ui, id("kar-voice"), level, 0.0, 1.0, 0.01);
        if let Some(level) = moved {
            set_pref(&mut shell.settings, &["karaoke", "voice"], serde_json::json!(level));
            shell.sing();
        }
        if ui.released_from(id("kar-voice")) || ui.clicked(id("kar-voice")) {
            shell.backend.update_settings(shell.settings.clone());
        }
        let quiet = Color::WHITE.with_alpha(0.7);
        let voice = row()
            .grow(1.0)
            .w(0.0)
            .gap(12.0)
            .align_center()
            .child(icon("mic", 17.0, TEXT))
            .child(text("Voice", bold(13.5, TEXT).lines(1)).no_shrink())
            .child(div().grow(1.0).max_w(170.0).child(bar))
            .child(text_raw(format!("{}%", (level * 100.0).round() as i32), font(13.0, quiet).lines(1)).no_shrink());
        let (went_back, went_on) = (ui.clicked(back), ui.clicked(on));
        let skip_back = skip_glyph(ui, back, true, went_back, (17.0, 12.0), TEXT);
        let skip_on = skip_glyph(ui, on, false, went_on, (17.0, 12.0), TEXT);
        let playing = play_glyph(ui, play, shell.playing(), (16.0, 19.0), Color::BLACK);
        let press = bounce(ui, play, 1.05, 0.92);
        let keys = row()
            .gap(10.0)
            .align_center()
            .no_shrink()
            .child(round(ui, again, 38.0, icon("repeat", 15.0, TEXT)))
            .child(round(ui, back, 42.0, skip_back))
            .child(row().id(play).size(54.0, 54.0).radius(27.0).center().no_shrink().bg(Color::WHITE).scale(press).child(playing))
            .child(round(ui, on, 42.0, skip_on));
        let tone = shell.karaoke.tone;
        let told = if tone == 0.0 { "0".to_string() } else { format!("{tone:+}") };
        let pitch = row()
            .grow(1.0)
            .w(0.0)
            .gap(10.0)
            .align_center()
            .justify_end()
            .child(text("Key", bold(13.5, TEXT).lines(1)).no_shrink())
            .child(round(ui, lower, 34.0, text_raw("−", bold(18.0, TEXT))))
            .child(row().w(34.0).center().no_shrink().child(text_raw(told, bold(15.0, TEXT).lines(1))))
            .child(round(ui, higher, 34.0, text_raw("+", bold(18.0, TEXT))));
        let shared = ui.scrub_fraction(seek).filter(|_| ui.dragging(seek)).unwrap_or(progress);
        let lit = hover(ui, seek).max(if ui.dragging(seek) { 1.0 } else { 0.0 });
        let rail = paint(move |p, r| {
            let (thick, y) = (4.0 + 2.0 * lit, r.y + r.h * 0.5);
            p.scene.fill(Rect::new(r.x, y - thick * 0.5, r.w, thick), thick * 0.5, Color::WHITE.with_alpha(0.2));
            p.scene.fill(Rect::new(r.x, y - thick * 0.5, (r.w * shared).max(thick), thick), thick * 0.5, tint);
            dot(p.scene, (r.x + r.w * shared, y), 6.0 * lit, Color::WHITE);
        })
        .absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
        let times = font(12.0, quiet).lines(1);
        let time = row()
            .w_full()
            .gap(12.0)
            .align_center()
            .child(text_raw(clock(f64::from(shared) * duration), times.clone()).no_shrink())
            .child(div().id(seek).grow(1.0).h(18.0).child(rail))
            .child(text_raw(clock(duration), times).no_shrink());
        let panel = col()
            .w_full()
            .h_full()
            .pad(10.0, 22.0, 12.0, 22.0)
            .gap(6.0)
            .radius(26.0)
            .bg(Color::BLACK.with_alpha(0.36))
            .stroke(1.0, Color::WHITE.with_alpha(0.08))
            .child(time)
            .child(row().w_full().gap(20.0).align_center().child(voice).child(keys).child(pitch));
        let wide = (w - 48.0).min(860.0);
        ui.render(scene, text_system, panel, Rect::new((w - wide) * 0.5, h - 126.0, wide, 104.0));
        scene.pop_opacity();
    }
    scene.pop_opacity();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(time: f64, end: f64, words: &str) -> LyricLine {
        LyricLine::new(0, time, words.into(), Vec::new(), None, None, Some(end), None)
    }

    #[test]
    fn a_long_break_brings_the_next_line_up_early() {
        let all = [line(10.0, 13.0, "first line"), line(30.0, 33.0, "second line")];
        let lines: Vec<&LyricLine> = all.iter().collect();
        let before = verse(&lines, 7.5).unwrap();
        assert_eq!((before.at, before.wait), (0, Some(2.5)));
        let singing = verse(&lines, 11.5).unwrap();
        assert!(singing.at == 0 && singing.wait.is_none() && (singing.head.unwrap() - 5.0).abs() < 0.01);
        let rest = verse(&lines, 20.0).unwrap();
        assert_eq!((rest.at, rest.wait), (1, Some(10.0)));
        assert!(verse(&[], 1.0).is_none());
    }

    #[test]
    fn dark_and_grey_covers_still_give_a_readable_tint() {
        for hex in [0x101010, 0xeeeeee, 0x201040, 0x052a05] {
            let c = bright(Color::hex(hex));
            assert!(c.r.max(c.g).max(c.b) > 0.95);
        }
    }
}
