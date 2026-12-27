use super::effect_pictures::dot;
use super::floating::tidy;
use super::karaoke::{ends, round, verse, words};
use super::lyrics;
use super::player::{clock, wash};
use super::settings_prefs::{animations_enabled, canvas_high_quality, element_blur_enabled, high_bloom_enabled, pref_bool, pref_f32, pref_str, romanize_enabled, set_pref, yt_video_enabled};
use super::{LyricsState, Shell, WindowRequest};
use crate::gfx::{Align, Color, Fill, Rect, Scene, TextSystem};
use crate::pages::artwork::{artwork, Art, Shape};
use crate::pages::Covers;
use crate::theme::{bold, font, TEXT};
use crate::transport::{play_glyph, skip_glyph};
use crate::ui::{col, div, icon, id, paint, row, text, text_raw, Curve, El, Id, Ui};
use crate::widgets::{bounce, hover};
use vinyl_core::lyrics::models::LyricLine;
use vinyl_core::youtube::models::{SongItem, VideoStreamInfo};

const REST: f32 = 2.6;
const BESIDE: f32 = 0.64;
pub(super) const QUALITIES: [u32; 3] = [1080, 720, 480];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Words {
    #[default]
    Over,
    Beside,
    Off,
}

impl Words {
    fn from_key(key: &str) -> Self {
        match key {
            "beside" => Self::Beside,
            "off" => Self::Off,
            _ => Self::Over,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Over => "over",
            Self::Beside => "beside",
            Self::Off => "off",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Over => Self::Beside,
            Self::Beside => Self::Off,
            Self::Off => Self::Over,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Over => "Lyrics on the video",
            Self::Beside => "Lyrics beside it",
            Self::Off => "No lyrics",
        }
    }
}

#[derive(Default)]
pub(crate) struct FilmUi {
    pub open: bool,
    pub shown: f32,
    pub pinned: bool,
    pub stream: Option<(String, VideoStreamInfo)>,
    pub shift: f64,
    pub version: u32,
    limit: u32,
    asked_limit: u32,
    asked: String,
    missing: String,
    timed: String,
    grew: bool,
    clock: f32,
    moved_at: f32,
    pointer: Option<(f32, f32)>,
}

impl FilmUi {
    pub fn awake(&self) -> bool {
        self.pinned || self.clock - self.moved_at < REST
    }

    pub fn covers(&self) -> bool {
        self.open && self.shown > 0.999
    }

    pub fn hides_pointer(&self) -> bool {
        self.open && self.shown > 0.9 && !self.awake()
    }

    pub fn arrived(&mut self, song_id: String, stream: Option<VideoStreamInfo>, limit: u32) {
        self.limit = limit;
        let now = self.stream_of(&song_id).map(|s| s.video_id.clone());
        if now.is_some() && stream.is_none() {
            return;
        }
        self.version = self.version.wrapping_add(1);
        if now.is_none() || now != stream.as_ref().map(|s| s.video_id.clone()) {
            self.shift = 0.0;
            self.timed.clear();
        }
        self.missing = if stream.is_none() { song_id.clone() } else { String::new() };
        self.stream = stream.map(|s| (song_id, s));
    }

    pub fn stream_of(&self, song_id: &str) -> Option<&VideoStreamInfo> {
        self.stream.as_ref().filter(|(id, _)| id == song_id).map(|(_, s)| s)
    }
}

fn class_of(width: u32, height: u32) -> u32 {
    let side = width.min(height).max((width.max(height) as f32 * 0.5625).round() as u32);
    [240, 360, 480, 720].into_iter().find(|class| side <= *class).unwrap_or(1080)
}

pub(super) fn fitted(aspect: f32, area: Rect, fill: bool) -> (Rect, [f32; 4]) {
    let want = area.w / area.h.max(1.0);
    if fill {
        let uv = if want > aspect {
            let v = aspect / want;
            [0.0, 0.5 - v * 0.5, 1.0, 0.5 + v * 0.5]
        } else {
            let u = want / aspect;
            [0.5 - u * 0.5, 0.0, 0.5 + u * 0.5, 1.0]
        };
        return (area, uv);
    }
    let (w, h) = if want > aspect { (area.h * aspect, area.h) } else { (area.w, area.w / aspect) };
    (Rect::new(area.x + (area.w - w) * 0.5, area.y + (area.h - h) * 0.5, w, h), [0.0, 0.0, 1.0, 1.0])
}

impl Shell {
    fn film_words(&self) -> Words {
        Words::from_key(pref_str(&self.settings, &["film", "words"], ""))
    }

    fn film_fills(&self) -> bool {
        pref_bool(&self.settings, &["film", "fill"], false)
    }

    pub(crate) fn wants_film(&self) -> bool {
        self.film.open || self.desk_film() || yt_video_enabled(&self.settings)
    }

    pub(crate) fn ask_film(&mut self, song: SongItem) {
        let limit = self.film_limit();
        self.film.asked = song.id.clone();
        self.film.asked_limit = limit;
        self.film.missing.clear();
        let known = self.film.stream_of(&song.id).map(|s| s.video_id.clone());
        if known.is_none() {
            self.film.stream = None;
            self.film.shift = 0.0;
            self.film.timed.clear();
        }
        self.backend.video_stream(song, known, limit);
    }

    fn film_quality(&self) -> Option<u32> {
        pref_str(&self.settings, &["film", "quality"], "").parse().ok().filter(|q| QUALITIES.contains(q))
    }

    fn film_limit(&self) -> u32 {
        if !self.film_whole() {
            return if canvas_high_quality(&self.settings) { 720 } else { 480 };
        }
        if !self.film.open {
            return self.desk_quality();
        }
        let saving = pref_bool(&self.settings, &["behavior", "dataSaver"], false);
        let best = if saving { 480 } else { pref_f32(&self.settings, &["film", "ceiling"], 1080.0) as u32 };
        self.film_quality().unwrap_or(best)
    }

    pub(crate) fn tune_film(&mut self, whole: bool) {
        let heavy = self.yt_video.as_ref().is_some_and(|v| v.is_whole() && v.version() == self.film.version && v.strained());
        if self.film.open && whole && heavy && self.film_quality().is_none() && self.film.limit > 720 {
            set_pref(&mut self.settings, &["film", "ceiling"], serde_json::json!(720));
            self.backend.update_settings(self.settings.clone());
        }
        let Some(song) = self.current.clone().filter(|s| self.wants_film() && self.film.stream_of(&s.id).is_some()) else { return };
        let limit = self.film_limit();
        if self.film.limit != limit && self.film.asked_limit != limit {
            self.ask_film(song);
        }
    }

    fn turn_film_quality(&mut self) {
        let next = match self.film_quality() {
            None => QUALITIES[0].to_string(),
            Some(now) => QUALITIES.iter().skip_while(|q| **q != now).nth(1).map_or(String::new(), |q| q.to_string()),
        };
        set_pref(&mut self.settings, &["film", "quality"], serde_json::json!(next));
        self.backend.update_settings(self.settings.clone());
    }

    fn film_sharpness(&self) -> String {
        let shown = self.current.as_ref().and_then(|s| self.film.stream_of(&s.id)).map(|s| class_of(s.width, s.height));
        match (self.film_quality(), shown) {
            (Some(asked), _) => format!("{asked}p"),
            (None, Some(shown)) => format!("Auto · {shown}p"),
            (None, None) => "Auto".into(),
        }
    }

    pub(crate) fn time_film(&mut self) {
        let Some(song) = self.current.as_ref().map(|s| s.id.clone()) else { return };
        if self.film.timed == song {
            return;
        }
        let Some(video) = self.film.stream_of(&song).map(|s| s.video_id.clone()) else { return };
        let LyricsState::Found(found) = &self.lyrics else { return };
        if video == song || !found.is_synced {
            self.film.timed = song;
            return;
        }
        let lines = found.lines.iter().map(|l| (l.time, l.text.clone())).collect();
        self.film.timed = song.clone();
        self.backend.film_timing(song, video, lines);
    }

    pub(crate) fn film_timed(&mut self, song_id: &str, shift: Option<f64>) {
        if self.film.stream_of(song_id).is_some() {
            self.film.shift = shift.unwrap_or(0.0);
        }
    }

    pub(crate) fn open_film(&mut self) {
        if self.film.open || self.current.is_none() {
            return;
        }
        self.prepare_floating();
        self.film.open = true;
        self.film.moved_at = self.film.clock;
        if !self.fullscreen && !crate::system::MOBILE {
            self.film.grew = true;
            self.window_request = Some(WindowRequest::ToggleFullscreen);
        }
    }

    pub(crate) fn preview_film(&mut self, look: &str) {
        self.prepare_floating();
        self.film.open = true;
        self.film.pinned = look != "rest";
        set_pref(&mut self.settings, &["film", "words"], serde_json::json!(if look == "rest" { "over" } else { look }));
    }

    pub(crate) fn close_film(&mut self) {
        self.film.open = false;
        if std::mem::take(&mut self.film.grew) && self.fullscreen {
            self.window_request = Some(WindowRequest::ExitFullscreen);
        }
    }

    pub(crate) fn film_key(&mut self, key: &str) -> bool {
        match key {
            "escape" | "c" => self.close_film(),
            "right" => self.seek(self.position() + 5.0),
            "left" => self.seek((self.position() - 5.0).max(0.0)),
            "f" => self.window_request = Some(WindowRequest::ToggleFullscreen),
            "l" => self.turn_film_words(),
            "q" => self.turn_film_quality(),
            _ => return false,
        }
        true
    }

    fn turn_film_words(&mut self) {
        let next = self.film_words().next();
        set_pref(&mut self.settings, &["film", "words"], serde_json::json!(next.key()));
        self.backend.update_settings(self.settings.clone());
    }

    fn clicks_film(&mut self, ui: &Ui) {
        let hit = |name: &'static str| ui.clicked(id(name));
        if hit("film-close") {
            self.close_film();
        }
        if hit("film-grow") {
            self.window_request = Some(WindowRequest::ToggleFullscreen);
        }
        if hit("film-play") || hit("film-stage") {
            self.toggle_play();
        }
        if hit("film-prev") {
            self.previous();
        }
        if hit("film-next") {
            self.next();
        }
        if hit("film-words") {
            self.turn_film_words();
        }
        if hit("film-quality") {
            self.turn_film_quality();
        }
        if hit("film-fill") {
            let fill = !self.film_fills();
            set_pref(&mut self.settings, &["film", "fill"], serde_json::json!(fill));
            self.backend.update_settings(self.settings.clone());
        }
        let seek = id("film-seek");
        if let Some(share) = ui.scrub_fraction(seek).filter(|_| ui.released_from(seek) || ui.clicked(seek)) {
            self.seek(f64::from(share) * self.duration());
        }
    }
}

fn choice<'a>(ui: &mut Ui, me: Id, glyph: &'static str, label: &'static str) -> El<'a> {
    pill(ui, me).child(icon(glyph, 16.0, TEXT)).child(text(label, bold(13.0, TEXT).lines(1)))
}

fn pill<'a>(ui: &mut Ui, me: Id) -> El<'a> {
    let (lit, press) = (hover(ui, me), bounce(ui, me, 1.02, 0.96));
    row()
        .id(me)
        .h(38.0)
        .px(15.0)
        .gap(9.0)
        .radius(19.0)
        .align_center()
        .no_shrink()
        .bg(Color::WHITE.with_alpha(0.1 + 0.1 * lit))
        .scale(press)
}

pub(super) fn over(shell: &Shell, scene: &mut Scene, text_system: &mut TextSystem, area: Rect, foot: f32, now: f64) {
    let LyricsState::Found(found) = &shell.lyrics else { return };
    if !found.is_synced {
        return;
    }
    let lines: Vec<&LyricLine> = found.lines.iter().filter(|l| !l.text.trim().is_empty()).collect();
    let Some(verse) = verse(&lines, now).filter(|v| v.wait.is_none_or(|w| w <= 0.0)) else { return };
    let line = lines[verse.at];
    let next = lines.get(verse.at + 1).copied();
    let gone = (now - ends(line, next)).max(0.0);
    let alpha = ((now - line.time + 0.1) / 0.18).clamp(0.0, 1.0).min(1.0 - ((gone - 1.2) / 0.4).clamp(0.0, 1.0)) as f32;
    if alpha <= 0.01 {
        return;
    }
    let size = (area.w * 0.03).clamp(22.0, 50.0);
    let lane = area.w * 0.8;
    let said = tidy(&line.text);
    let style = bold(size, Color::WHITE).line_height(1.16).tracking(-0.025).wrap(lane).lines(3).align(Align::Center);
    let tall = text_system.layout(&said, &style, scene.scale()).height;
    let top = area.bottom() - foot - tall;
    let shade = Rect::new(area.x, top - size * 2.2, area.w, area.bottom() - top + size * 2.2);
    scene.fill(shade, 0.0, Fill::Linear { from: (0.0, shade.y), to: (0.0, shade.bottom()), start: Color::BLACK.with_alpha(0.0), end: Color::BLACK.with_alpha(0.62 * alpha) });
    words(scene, text_system, &said, Rect::new(area.x + (area.w - lane) * 0.5, top, lane, tall), size, verse.head, Color::WHITE, alpha);
}

fn beside(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, column: Rect, show: f32, anim: bool) {
    let size = (column.w * 0.074).clamp(22.0, 44.0);
    let look = lyrics::LyricsLook {
        view: id("film-lyrics"),
        size,
        gap: size * 0.72,
        pad: (column.h * 0.24, size * 1.3, column.h * 0.5, 14.0),
        follow_at: 0.38,
        blur_step: size * 0.05,
        blur_enabled: shell.settings.lyrics_blur && element_blur_enabled(&shell.settings),
        high_bloom: high_bloom_enabled(&shell.settings),
        romanize: romanize_enabled(&shell.settings),
        animations: anim,
        bloom_shader: shell.lyrics_bloom.clone(),
        edge_fade: true,
    };
    if let Some(t) = lyrics::clicked_time(ui, &look, shell.shown_lyrics()) {
        shell.seek_to_lyric(t);
    }
    let now = shell.lyrics_clock();
    let sung = lyrics::sung_line(shell.shown_lyrics(), now);
    lyrics::follow(ui, &look, shell.shown_lyrics(), sung);
    let words = col().w_full().h_full().opacity(show).child(lyrics::view(ui, shell.shown_lyrics(), sung, &look, now));
    ui.render(scene, text_system, words, column);
}

pub(super) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, h: f32) {
    let anim = animations_enabled(&shell.settings);
    let shown = ui.flag(id("film-open"), shell.film.open, if anim { 0.45 } else { 0.0 });
    shell.film.shown = shown;
    if shown <= 0.001 {
        return;
    }
    shell.clicks_film(ui);
    let Some(song) = shell.current.clone() else {
        shell.close_film();
        return;
    };
    if shell.film.open && shell.film.asked != song.id && shell.film.stream_of(&song.id).is_none() {
        shell.prepare_floating();
        shell.ask_film(song.clone());
    }
    let state = &mut shell.film;
    state.clock += ui.dt().min(0.05);
    let pointer = ui.input.pointer;
    if pointer != state.pointer || ui.input.down {
        state.pointer = pointer;
        state.moved_at = state.clock;
    }
    if shell.playing() || shell.film.awake() {
        ui.keep_moving();
    }

    let mode = shell.film_words();
    let side = ui.flag(id("film-side"), mode == Words::Beside, if anim { 0.42 } else { 0.0 });
    let fill = shell.film_fills();
    let picture = shell.yt_video_image.filter(|_| shell.yt_video.as_ref().is_some_and(|v| v.is_whole() && v.song_id() == song.id));
    let aspect = shell.yt_video.as_ref().map_or(16.0 / 9.0, |v| v.aspect());
    let rolling = ui.flag(id("film-rolling"), picture.is_some(), if anim { 0.5 } else { 0.0 });
    let awake = ui.anim(id("film-awake"), if shell.film.awake() || !shell.playing() { 1.0 } else { 0.0 }, 0.4, Curve::Ios);
    let url = shell.backend.downloads.song_cover(&song);

    let full = Rect::new(0.0, 0.0, w, h);
    scene.push_opacity(shown);
    scene.fill(full, 0.0, Color::BLACK);
    let dressed = side.max(1.0 - rolling);
    if dressed > 0.001 {
        scene.push_opacity(dressed);
        wash(shell, ui, scene, w, h, ui.time(), &url, anim);
        scene.fill(full, 0.0, Color::BLACK.with_alpha(0.46));
        scene.pop_opacity();
    }
    let inset = 28.0 * side;
    let area = Rect::new(inset, inset, w * (1.0 - (1.0 - BESIDE) * side) - inset * 2.0, h - inset * 2.0);
    let (place, uv) = fitted(aspect, area, fill && side < 0.5);
    if let Some(picture) = picture {
        scene.image_uv(picture, place, uv, 20.0 * side, rolling);
    }
    if rolling < 0.999 {
        let size = (area.w.min(area.h) * 0.42).clamp(140.0, 420.0);
        let missing = shell.film.missing == song.id;
        let note = if missing { "There's no video for this song." } else { "Looking for the video…" };
        let mut covers = Covers::new(&mut shell.images, &shell.backend, scene.scale());
        let art = if url.is_empty() { Art::Placeholder } else { Art::Picture(&url) };
        let card = col()
            .w_full()
            .align_center()
            .gap(20.0)
            .opacity(1.0 - rolling)
            .child(artwork(&mut covers, art, Shape::Rounded(18.0), size, size))
            .child(text(note, font(16.0, Color::WHITE.with_alpha(0.76)).lines(1)));
        ui.render(scene, text_system, card, Rect::new(area.x, area.y + (area.h - size - 44.0) * 0.5, area.w, size + 44.0));
    }
    ui.render(scene, text_system, div().id(id("film-stage")).w_full().h_full(), area);
    if side > 0.001 {
        let from = w * BESIDE + 6.0;
        beside(shell, ui, scene, text_system, Rect::new(from + 40.0 * (1.0 - side), 0.0, w - from - 16.0, h), side, anim);
    }
    if mode == Words::Over && rolling > 0.5 {
        over(shell, scene, text_system, area, (h * 0.075) + (148.0 - h * 0.075).max(0.0) * awake, shell.lyrics_clock());
    }

    let duration = shell.duration();
    let progress = if duration > 0.0 { (shell.position() / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    scene.fill(Rect::new(0.0, h - 3.0, w * progress, 3.0), 0.0, Color::WHITE.with_alpha(0.55 * (1.0 - awake)));
    if awake > 0.004 {
        controls(shell, ui, scene, text_system, &song, (w, h), (awake, progress, side));
    }
    scene.pop_opacity();
}

fn controls(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, song: &SongItem, (w, h): (f32, f32), (awake, progress, side): (f32, f32, f32)) {
    let [close, grow, back, play, on, seek] = ["film-close", "film-grow", "film-prev", "film-play", "film-next", "film-seek"].map(id);
    let duration = shell.duration();
    scene.push_opacity(awake);
    let top = Rect::new(0.0, 0.0, w, 130.0);
    scene.fill(top, 0.0, Fill::Linear { from: (0.0, 0.0), to: (0.0, top.h), start: Color::BLACK.with_alpha(0.5 * (1.0 - side)), end: Color::BLACK.with_alpha(0.0) });
    let discs = row().gap(10.0).child(round(ui, close, 38.0, icon("close", 14.0, TEXT))).child(round(ui, grow, 38.0, icon("expand", 14.0, TEXT)));
    ui.render(scene, text_system, discs, Rect::new(20.0, 20.0, 90.0, 38.0));
    let names = col()
        .w_full()
        .align_center()
        .gap(2.0)
        .child(text_raw(song.title.clone(), bold(16.0, TEXT).lines(1)).max_w(w * 0.5))
        .child(text_raw(song.artist_names(), font(13.5, Color::WHITE.with_alpha(0.72)).lines(1)).max_w(w * 0.5));
    ui.render(scene, text_system, names, Rect::new(0.0, 20.0, w, 44.0));

    let (went_back, went_on) = (ui.clicked(back), ui.clicked(on));
    let skip_back = skip_glyph(ui, back, true, went_back, (17.0, 12.0), TEXT);
    let skip_on = skip_glyph(ui, on, false, went_on, (17.0, 12.0), TEXT);
    let playing = play_glyph(ui, play, shell.playing(), (16.0, 19.0), Color::BLACK);
    let press = bounce(ui, play, 1.05, 0.92);
    let keys = row()
        .gap(10.0)
        .align_center()
        .no_shrink()
        .child(round(ui, back, 42.0, skip_back))
        .child(row().id(play).size(54.0, 54.0).radius(27.0).center().no_shrink().bg(Color::WHITE).scale(press).child(playing))
        .child(round(ui, on, 42.0, skip_on));
    let mode = shell.film_words();
    let lyric = choice(ui, id("film-words"), "lyrics", mode.label());
    let shape = (mode != Words::Beside).then(|| choice(ui, id("film-fill"), "fit", if shell.film_fills() { "Show it whole" } else { "Fill the screen" }));

    let sharp = pill(ui, id("film-quality")).child(text_raw(shell.film_sharpness(), bold(13.0, TEXT).lines(1)));

    let shared = ui.scrub_fraction(seek).filter(|_| ui.dragging(seek)).unwrap_or(progress);
    let lit = hover(ui, seek).max(if ui.dragging(seek) { 1.0 } else { 0.0 });
    let rail = paint(move |p, r| {
        let (thick, y) = (4.0 + 2.0 * lit, r.y + r.h * 0.5);
        p.scene.fill(Rect::new(r.x, y - thick * 0.5, r.w, thick), thick * 0.5, Color::WHITE.with_alpha(0.24));
        p.scene.fill(Rect::new(r.x, y - thick * 0.5, (r.w * shared).max(thick), thick), thick * 0.5, Color::WHITE);
        dot(p.scene, (r.x + r.w * shared, y), 6.0 * lit, Color::WHITE);
    })
    .absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let times = font(12.0, Color::WHITE.with_alpha(0.76)).lines(1);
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
        .bg(Color::BLACK.with_alpha(0.46))
        .stroke(1.0, Color::WHITE.with_alpha(0.08))
        .child(time)
        .child(
            row()
                .w_full()
                .gap(16.0)
                .align_center()
                .child(row().grow(1.0).w(0.0).child(lyric))
                .child(keys)
                .child(row().grow(1.0).w(0.0).gap(8.0).justify_end().child_opt(shape).child(sharp)),
        );
    let room = w * (1.0 - (1.0 - BESIDE) * side);
    let wide = (room - 40.0).min(920.0);
    ui.render(scene, text_system, panel, Rect::new((room - wide) * 0.5, h - 126.0, wide, 104.0));
    scene.pop_opacity();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_is_shown_whole_or_fills_the_screen() {
        let screen = Rect::new(0.0, 0.0, 1600.0, 1000.0);
        let (place, uv) = fitted(16.0 / 9.0, screen, false);
        assert_eq!((place.x, place.y, place.w, place.h), (0.0, 50.0, 1600.0, 900.0));
        assert_eq!(uv, [0.0, 0.0, 1.0, 1.0]);
        let (place, uv) = fitted(16.0 / 9.0, screen, true);
        assert_eq!((place.w, place.h), (1600.0, 1000.0));
        assert!((uv[0] - 0.05).abs() < 0.001 && (uv[2] - 0.95).abs() < 0.001 && uv[1] == 0.0);
        let (place, _) = fitted(0.5625, screen, false);
        assert!((place.h - 1000.0).abs() < 0.01 && (place.w - 562.5).abs() < 0.01);
    }

    #[test]
    fn a_wide_film_keeps_its_usual_name() {
        assert_eq!(class_of(1920, 1080), 1080);
        assert_eq!(class_of(1920, 1012), 1080);
        assert_eq!(class_of(1280, 676), 720);
        assert_eq!(class_of(1440, 1080), 1080);
        assert_eq!(class_of(854, 480), 480);
        assert_eq!(class_of(640, 356), 360);
    }

    #[test]
    fn the_lyrics_go_round_through_every_way() {
        let mut mode = Words::from_key("");
        for _ in 0..3 {
            assert_eq!(Words::from_key(mode.key()), mode);
            mode = mode.next();
        }
        assert_eq!(mode, Words::Over);
    }
}
