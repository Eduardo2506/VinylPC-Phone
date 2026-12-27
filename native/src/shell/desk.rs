use super::desk_words;
use super::film::{fitted, over, QUALITIES};
use super::floating::steady;
use super::player::wash;
use super::settings_prefs::{animated_covers_enabled, animations_enabled, canvas_high_quality, pref_bool, pref_f32, set_pref, yt_video_enabled};
use super::{Shell, WindowRequest};
use crate::gfx::{Align, Backdrop, Color, Fill, ImageId, Layer, Rect, RuntimeShader, Scene, TextStyle, TextSystem};
use crate::i18n::tr_str;
use crate::theme::{bold, font};
use crate::transport::{play_glyph, scrubbed, skip_glyph};
use crate::ui::{div, icon, id, id_at, row, sub, Curve, El, Id, Ui};
use crate::widgets::{bounce, hover};
use serde_json::json;
use std::ops::Range;
use std::rc::Rc;
use vinyl_core::youtube::models::SongItem;

pub(super) const DESK: &[&str] = &["ambience", "desk"];
pub(super) const DESK_FILM: &[&str] = &["ambience", "deskVideo"];
pub(super) const DESK_PLAYER: &[&str] = &["ambience", "deskPlayer"];
pub(super) const DESK_WORDS: &[&str] = &["ambience", "deskWords"];
pub(super) const DESK_STYLE: &[&str] = &["ambience", "deskStyle"];
pub(super) const DESK_STYLES: [&str; 2] = ["poster", "classic"];
const DESK_SMALL: &[&str] = &["ambience", "deskSmall"];
const DESK_BARE: &[&str] = &["ambience", "deskBare"];
pub(super) const DESK_QUALITY: &[&str] = &["ambience", "deskQuality"];
pub(super) const DESK_DIM: &[&str] = &["ambience", "deskDim"];

const CARD: (f32, f32) = (251.0, 314.0);
const ART: f32 = 231.0;
const LIST_AT: f32 = 262.0;
const LIST_TURN: f32 = 0.783;
const LIST_DEEP: f32 = 1465.0;
const LIST_EYE: f32 = 574.0;
const LIST_WIDE: f32 = 453.0;
const CARD_DEEP: f32 = 1100.0;
const ROWS: usize = 8;
const SEEN: usize = 7;
const NOTCH: f32 = 2.0;
const PLACES: [(f32, f32, f32, f32); 5] = [(0.0, 1.0, 0.0, 1.0), (200.0, 0.84, 0.7, 1.0), (305.0, 0.72, 0.73, 1.0), (366.0, 0.63, 0.75, 0.0), (420.0, 0.6, 0.75, 0.0)];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Queue,
    Liked,
    Recent,
    Forgotten,
}

impl Page {
    const ALL: [Page; 4] = [Page::Queue, Page::Liked, Page::Recent, Page::Forgotten];

    fn names(self) -> (&'static str, &'static str) {
        match self {
            Page::Queue => ("Continue playing", "Up next in Vinyl"),
            Page::Liked => ("Liked songs", "The ones you love"),
            Page::Recent => ("Recently played", "Pick up where you left off"),
            Page::Forgotten => ("Worth another listen", "You haven't played them in a while"),
        }
    }
}

#[derive(Default)]
pub(crate) struct DeskUi {
    pub visible: bool,
    asked: String,
    page: Page,
    roll: f32,
    rolled: f32,
    shown: f32,
    rows: Range<usize>,
    browse: Option<usize>,
    song: String,
    tilt: Option<Rc<RuntimeShader>>,
    clock: Option<Rc<RuntimeShader>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    x: f32,
    size: f32,
    turn: f32,
    alpha: f32,
}

fn pose(away: f32) -> Pose {
    let far = away.abs().min(3.999);
    let (a, b) = (PLACES[far as usize], PLACES[far as usize + 1]);
    let t = far.fract();
    let mix = |a: f32, b: f32| a + (b - a) * t;
    let side = if away < 0.0 { -1.0 } else { 1.0 };
    Pose { x: side * mix(a.0, b.0), size: mix(a.1, b.1), turn: -side * mix(a.2, b.2), alpha: mix(a.3, b.3) }
}

#[derive(Clone, Copy)]
struct Plan {
    unit: f32,
    left: f32,
}

impl Plan {
    fn of(w: f32, h: f32, bar: f32) -> Self {
        let unit = (h / 1080.0).min((h - bar) / 960.0).min(w / 1560.0);
        Self { unit, left: (w - 1920.0 * unit) * 0.5 }
    }

    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.left + x * self.unit, y * self.unit)
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let (x, y) = self.at(x, y);
        Rect::new(x, y, w * self.unit, h * self.unit)
    }

    fn around(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        self.rect(x - w * 0.5, y - h * 0.5, w, h)
    }
}

fn seen_from(u: f32, y: f32) -> (f32, f32) {
    let (sin, cos) = LIST_TURN.sin_cos();
    let near = LIST_DEEP / (LIST_DEEP + u * sin);
    (LIST_AT + u * cos * near, LIST_EYE + (y - LIST_EYE) * near)
}

fn row_middle(slot: f32) -> f32 {
    if slot < 0.0 {
        416.0 + 46.0 * slot
    } else {
        416.0 + 73.0 * slot.min(1.0) + 62.0 * (slot - 1.0).max(0.0)
    }
}

fn row_fade(slot: f32) -> f32 {
    (1.0 + slot.min(0.0) * 2.2).max(0.0) * (1.0 - ((slot - 5.6) / 2.6).clamp(0.0, 1.0))
}

fn rolled(base: usize, count: usize, roll: f32) -> f32 {
    let last = count.saturating_sub(SEEN).max(base) as f32;
    roll.clamp(-(base as f32), last - base as f32)
}

struct Pen<'a> {
    scene: &'a mut Scene,
    text: &'a mut TextSystem,
}

impl Pen<'_> {
    fn words(&mut self, words: &str, place: Rect, style: TextStyle, align: Align) {
        self.scene.text(self.text, words, place.x, place.y, &style.wrap(place.w).lines(1).align(align));
    }
}

fn accent_of(shell: &Shell, url: &str) -> Color {
    let base = shell.ambience_tone().or_else(|| shell.images.theme(url)).unwrap_or(Color::hex(0xd8d8dc));
    let top = base.r.max(base.g).max(base.b).max(0.01);
    let k = top.max(0.82) / top;
    Color::rgba(base.r * k, base.g * k, base.b * k, 1.0)
}

impl Shell {
    pub(crate) fn desk_on(&self) -> bool {
        cfg!(windows) && pref_bool(&self.settings, DESK, false)
    }

    pub(crate) fn desk_film(&self) -> bool {
        self.desk_on() && pref_bool(&self.settings, DESK_FILM, true)
    }

    pub(super) fn desk_quality(&self) -> u32 {
        let usual = if pref_bool(&self.settings, &["behavior", "dataSaver"], false) { 480 } else { 720 };
        Some(pref_f32(&self.settings, DESK_QUALITY, 0.0) as u32).filter(|q| QUALITIES.contains(q)).unwrap_or(usual)
    }

    pub(crate) fn desk_shows(&self) -> bool {
        self.desk.visible && self.desk_on()
    }

    pub(crate) fn film_whole(&self) -> bool {
        let square = yt_video_enabled(&self.settings) && (self.full_open || self.full_progress.is_some()) && !self.hidden;
        self.film.open || (self.desk_film() && !square)
    }

    pub(crate) fn has_desk_song(&self) -> bool {
        self.current.is_some()
    }

    pub(crate) fn load_desk(&mut self, mut load: impl FnMut(&str) -> Option<Rc<RuntimeShader>>) {
        if self.desk.tilt.is_none() {
            self.desk.tilt = load(include_str!("../shaders/tilt.agsl"));
            self.desk.clock = load(include_str!("../shaders/clock.agsl"));
        }
    }

    fn flip_desk(&mut self, path: &[&str]) {
        let on = pref_bool(&self.settings, path, false);
        set_pref(&mut self.settings, path, json!(!on));
        self.backend.update_settings(self.settings.clone());
    }

    pub(crate) fn prepare_desk(&mut self, visible: bool) {
        self.desk.visible = visible;
        let Some(song) = self.current.clone().filter(|_| visible) else { return };
        self.prepare_floating();
        self.ask_tones(&song);
        if self.desk.song != song.id {
            self.desk.song = song.id.clone();
            self.desk.browse = None;
            if self.desk.page == Page::Queue {
                self.desk.roll = 0.0;
            }
        }
        if self.desk.asked == song.id {
            return;
        }
        self.desk.asked = song.id.clone();
        if animated_covers_enabled(&self.settings) && self.canvas.as_ref().is_none_or(|c| c.song_id() != song.id) {
            self.backend.canvas(song.clone(), canvas_high_quality(&self.settings));
        }
        if self.wants_film() && self.film.stream_of(&song.id).is_none() {
            self.ask_film(song);
        }
    }

    fn desk_songs(&self, page: Page) -> &[SongItem] {
        let library = self.library.snapshot();
        match page {
            Page::Queue => &self.queue,
            Page::Liked => library.map_or(&[], |s| &s.liked_songs),
            Page::Recent => library.map_or(&[], |s| &s.recent_songs),
            Page::Forgotten => library.map_or(&[], |s| &s.forgotten_favorites),
        }
    }

    fn desk_base(&self) -> usize {
        if self.desk.page == Page::Queue { self.index } else { 0 }
    }

    fn roll_desk(&mut self, ui: &mut Ui) {
        let (base, count, time) = (self.desk_base(), self.desk_songs(self.desk.page).len(), ui.time());
        let turn = ui.input.raw_scroll_y();
        if turn != 0.0 && ui.pointer_in(id("desk-list")) {
            self.desk.roll += turn / 48.0 * NOTCH;
            self.desk.rolled = time;
        }
        if self.desk.roll.fract() != 0.0 {
            if time - self.desk.rolled > 0.22 {
                self.desk.roll = self.desk.roll.round();
            }
            ui.keep_moving();
        }
        self.desk.roll = rolled(base, count, self.desk.roll);
    }

    fn desk_centre(&self) -> usize {
        let usual = if self.desk.page == Page::Queue { self.index } else { 0 };
        self.desk.browse.unwrap_or(usual).min(self.desk_songs(self.desk.page).len().saturating_sub(1))
    }

    fn play_from_desk(&mut self, index: usize) {
        if self.desk.page == Page::Queue {
            self.play_index(index);
        } else {
            self.play_list(self.desk_songs(self.desk.page).to_vec(), index);
        }
    }

    fn turn_desk_page(&mut self, page: Page) {
        self.desk.page = page;
        self.desk.roll = 0.0;
        self.desk.browse = None;
    }

    fn desk_actions(&mut self, ui: &mut Ui) {
        let hit = |name: &'static str| ui.clicked(id(name));
        if hit("desk-shuffle") {
            self.set_shuffle(!self.shuffle);
        }
        if hit("desk-prev") {
            self.previous();
        }
        if hit("desk-play") {
            self.toggle_play();
        }
        if hit("desk-next") {
            self.next();
        }
        if hit("desk-repeat") {
            self.toggle_repeat();
        }
        if hit("desk-like") {
            self.toggle_like();
        }
        if hit("desk-open") || hit("desk-more") {
            self.window_request = Some(WindowRequest::Show);
        }
        if hit("desk-words") {
            self.flip_desk(DESK_WORDS);
        }
        if hit("desk-tune") {
            self.open_settings(Some("audio"), Some("eq"));
            self.window_request = Some(WindowRequest::Show);
        }
        if hit("desk-light") {
            self.set_light(!self.light_on());
        }
        if hit("desk-mute") {
            self.flip_mute(ui.time());
        }
        if hit("desk-search") {
            self.tab = super::Tab::Search;
            self.window_request = Some(WindowRequest::Show);
        }
        if hit("desk-film") {
            let on = pref_bool(&self.settings, DESK_FILM, true);
            set_pref(&mut self.settings, DESK_FILM, json!(!on));
            self.backend.update_settings(self.settings.clone());
            self.desk.asked.clear();
        }
        if hit("desk-small") {
            self.flip_desk(DESK_SMALL);
        }
        if hit("desk-bare") {
            self.flip_desk(DESK_BARE);
        }
        if hit("desk-lyrics") {
            self.full_open = true;
            self.lyrics_open = true;
            self.window_request = Some(WindowRequest::Show);
        }
        let pages = self.desk_pages();
        if hit("desk-page") {
            let now = pages.iter().position(|p| *p == self.desk.page).unwrap_or(0);
            self.turn_desk_page(pages[(now + 1) % pages.len()]);
        }
        if let Some(page) = pages.iter().enumerate().find(|(i, _)| ui.clicked(id_at("desk-dot", *i))).map(|(_, p)| *p) {
            self.turn_desk_page(page);
        }
        if hit("desk-roll") {
            let to = self.desk.roll + (SEEN - 1) as f32;
            let end = rolled(self.desk_base(), self.desk_songs(self.desk.page).len(), to);
            self.desk.roll = if end > self.desk.roll { end } else { 0.0 };
        }
        if let Some(index) = self.desk.rows.clone().find(|i| ui.clicked(id_at("desk-row", *i))) {
            if index < self.desk_songs(self.desk.page).len() {
                self.play_from_desk(index);
            }
        }
        if let Some(slot) = (0..5).find(|i| ui.clicked(id_at("desk-card", *i))) {
            let centre = self.desk_centre();
            let songs = self.desk_songs(self.desk.page);
            let playing = songs.get(centre).zip(self.current.as_ref()).is_some_and(|(a, b)| a.id == b.id);
            match (centre + slot).checked_sub(2).filter(|i| *i < songs.len()) {
                Some(index) if slot == 2 && !playing => self.play_from_desk(index),
                Some(_) if slot == 2 => self.toggle_play(),
                Some(index) => self.desk.browse = Some(index),
                None => {}
            }
        }
        let seek = id("desk-seek");
        if let Some(share) = ui.scrub_fraction(seek).filter(|_| ui.released_from(seek) || ui.clicked(seek)) {
            self.seek(f64::from(share) * self.duration());
        }
    }

    pub(crate) fn desk_state(&self) -> String {
        let on = |path: &[&str], usual: bool| pref_bool(&self.settings, path, usual);
        format!(
            "{} | {} | page {:?} roll {} browse {:?} | words {} small {} bare {} film {} | light {} shuffle {} repeat {} liked {} volume {:.2} at {:.0}s",
            self.current.as_ref().map_or("-", |s| s.title.as_str()), if self.playing() { "playing" } else { "paused" }, self.desk.page, self.desk.roll, self.desk.browse,
            on(DESK_WORDS, false), on(DESK_SMALL, false), on(DESK_BARE, false), on(DESK_FILM, true), self.light_on(), self.shuffle, self.repeat, self.current_liked(), self.shown_volume(), self.position()
        )
    }

    fn desk_pages(&self) -> Vec<Page> {
        Page::ALL.into_iter().filter(|p| *p == Page::Queue || !self.desk_songs(*p).is_empty()).collect()
    }

    pub(crate) fn draw_desk(&mut self, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, (w, h): (f32, f32), bar: f32) {
        self.desk_actions(ui);
        self.roll_desk(ui);
        let Some(song) = self.current.clone() else { return };
        let anim = animations_enabled(&self.settings);
        let playing = self.playing();
        if playing {
            ui.keep_moving();
        }
        let full = Rect::new(0.0, 0.0, w, h);
        let url = self.backend.downloads.song_cover(&song);
        let picture = self.yt_video_image.filter(|_| self.desk_film() && self.yt_video.as_ref().is_some_and(|v| v.song_id() == song.id));
        let rolling = ui.flag(id("desk-rolling"), picture.is_some(), if anim { 0.9 } else { 0.0 });
        if rolling < 0.999 || picture.is_none() {
            wash(self, ui, scene, w, h, ui.time(), &url, anim);
        }
        if let Some(picture) = picture {
            let aspect = self.yt_video.as_ref().map_or(16.0 / 9.0, |v| v.aspect());
            let (place, uv) = fitted(aspect, full, true);
            scene.image_uv(picture, place, uv, 0.0, rolling);
        }
        let dim = pref_f32(&self.settings, DESK_DIM, 0.25).clamp(0.0, 0.8);
        scene.fill(full, 0.0, Color::BLACK.with_alpha(dim));

        let position = steady(ui, self.position(), playing);
        let now = self.on_lyrics(position);
        let wordy = pref_bool(&self.settings, DESK_WORDS, false);
        if !pref_bool(&self.settings, DESK_PLAYER, true) {
            if wordy {
                over(self, scene, text_system, full, bar + h * 0.07, now);
            }
            return;
        }
        let ease = |ui: &mut Ui, name: &'static str, on: bool, long: f32| ui.flag(id(name), on, if anim { long } else { 0.0 });
        let small = ease(ui, "desk-calm", pref_bool(&self.settings, DESK_SMALL, false), 0.4);
        let words = ease(ui, "desk-mode", wordy, 0.46);
        let bare = ease(ui, "desk-hidden-card", wordy && pref_bool(&self.settings, DESK_BARE, false), 0.4);
        let plan = Plan::of(w, h, bar);
        let accent = accent_of(self, &url);

        let shade = |from: (f32, f32), to: (f32, f32), alpha: f32| Fill::Linear { from, to, start: Color::BLACK.with_alpha(alpha), end: Color::BLACK.with_alpha(0.0) };
        scene.fill(full, 0.0, shade((0.0, 0.0), (w * 0.62, 0.0), 0.62 * (1.0 - small * 0.7)));
        scene.fill(full, 0.0, shade((0.0, h), (0.0, h * 0.55), 0.5));

        self.desk_clock(scene, text_system, &plan, accent);
        let whole = 1.0 - small;
        if whole > 0.01 {
            self.desk_list(ui, scene, text_system, &plan, accent, whole, anim);
            self.desk_cards(ui, scene, text_system, &plan, (words, bare, whole), anim);
            if words > 0.01 {
                let middle = plan.at(1035.0 - 95.0 * bare, 560.0);
                desk_words::draw(self, scene, text_system, middle, plan.unit, now, accent, words * whole);
            }
        }
        self.desk_tools(ui, scene, text_system, &plan, (words, whole));
        self.desk_bar(ui, scene, text_system, &plan, &song, &url, position);
    }

    fn desk_clock(&self, scene: &mut Scene, text_system: &mut TextSystem, plan: &Plan, accent: Color) {
        let time = crate::i18n::wall_clock();
        let mut pen = Pen { scene, text: text_system };
        let date = crate::i18n::long_date(&time);
        pen.words(&date, plan.rect(708.0, 69.0, 400.0, 22.0), bold(15.0 * plan.unit, accent), Align::Center);
        let Some(shader) = &self.desk.clock else { return };
        let place = plan.around(908.0, 232.0, 310.0, 292.0);
        let s = pen.scene.scale();
        let (hour, minute) = (time.shown_hour, time.minute);
        let first = if hour > 9 { (hour / 10) as f32 } else { -1.0 };
        let effect = shader
            .effect()
            .float2("resolution", place.w * s, place.h * s)
            .float4("digits", first, (hour % 10) as f32, (minute / 10) as f32, (minute % 10) as f32)
            .float4("ink", accent.r * 0.72, accent.g * 0.72, accent.b * 0.72, 0.84)
            .float("unit", plan.unit * s);
        pen.scene.shader(place, effect);
    }

    fn tilted(&self, scene: &mut Scene, bounds: Rect, pivot: (f32, f32), (turn, deep): (f32, f32), opacity: f32, draw: impl FnOnce(&mut Scene)) {
        let layer = Layer::new(bounds).opacity(opacity);
        let layer = match self.desk.tilt.as_ref().filter(|_| turn.abs() > 0.004) {
            Some(shader) => {
                let s = scene.scale();
                let (sin, cos) = turn.sin_cos();
                let effect = shader
                    .effect()
                    .float2("size", bounds.w * s, bounds.h * s)
                    .float2("pivot", (pivot.0 - bounds.x) * s, (pivot.1 - bounds.y) * s)
                    .float("sine", sin)
                    .float("cosine", cos)
                    .float("deep", deep * s);
                layer.shader(effect)
            }
            None => layer,
        };
        scene.push_layer(layer);
        draw(scene);
        scene.pop_layer();
    }

    #[allow(clippy::too_many_arguments)]
    fn desk_list(&mut self, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, plan: &Plan, accent: Color, alpha: f32, anim: bool) {
        let u = plan.unit;
        let page = self.desk.page;
        let base = self.desk_base();
        let count = self.desk_songs(page).len();
        let to = base as f32 + self.desk.roll;
        let glide = if anim && (to - self.desk.shown).abs() < 14.0 { 0.32 } else { 0.0 };
        let start = ui.anim(sub(id("desk-list-at"), page as u64), to, glide, Curve::Ios);
        self.desk.shown = start;
        let first = start.floor().max(0.0) as usize;
        let slot = |index: usize| index as f32 - start;
        let songs: Vec<SongItem> = self.desk_songs(page).iter().skip(first).take(ROWS + 1).cloned().collect();
        self.desk.rows = first..first + songs.len();
        let fronts: Vec<SongItem> = self.desk_songs(page).iter().skip(base).take(4).cloned().collect();
        let playing = self.current.as_ref().map(|s| s.id.clone()).unwrap_or_default();
        let scale = scene.scale();
        let mut arts: Vec<Option<ImageId>> = Vec::new();
        for song in &songs {
            let url = self.backend.downloads.song_cover(song);
            arts.push(self.images.get(&self.backend, &url, 52.0 * u, 52.0 * u, scale));
        }
        let mut front: Vec<Option<ImageId>> = Vec::new();
        for song in &fronts {
            let url = self.backend.downloads.song_cover(song);
            front.push(self.images.get(&self.backend, &url, 52.0 * u, 52.0 * u, scale));
        }
        let lit: Vec<f32> = (0..songs.len()).map(|i| hover(ui, id_at("desk-row", first + i))).collect();
        let roll_lit = hover(ui, id("desk-roll"));
        let (title, note) = page.names();
        let time = ui.time();
        let moving = self.playing() && anim;
        let turned = ui.anim(sub(id("desk-list-in"), page as u64), 1.0, if anim { 0.35 } else { 0.0 }, Curve::Ios);

        let bounds = plan.rect(LIST_AT - 34.0, 296.0, LIST_WIDE + 60.0, 610.0);
        let left = |x: f32| plan.left + (LIST_AT + x) * u;
        let flat = |x: f32, y: f32, w: f32, h: f32| Rect::new(left(x), y * u, w * u, h * u);
        self.tilted(scene, bounds, plan.at(LIST_AT, LIST_EYE), (LIST_TURN, LIST_DEEP * u), alpha, |scene| {
            let mut pen = Pen { scene, text: text_system };
            let half = 32.0;
            pen.scene.push_clip(flat(1.0, 309.0, 64.0, 66.0), 11.0 * u);
            for (i, art) in front.iter().enumerate() {
                let place = flat(1.0 + half * (i % 2) as f32, 309.0 + 33.0 * (i / 2) as f32, half, 33.0);
                match art {
                    Some(art) => pen.scene.image(*art, place, 0.0, 1.0),
                    None => pen.scene.fill(place, 0.0, Color::WHITE.with_alpha(0.1)),
                }
            }
            pen.scene.pop_clip();
            let style = bold(20.5 * u, Color::WHITE);
            let long = pen.text.measure(tr_str(title), &style).0.min(250.0 * u);
            pen.words(tr_str(title), flat(80.0, 316.0, 250.0, 26.0), style, Align::Left);
            let (cx, cy) = (left(80.0) + long + 14.0 * u, 331.0 * u);
            pen.scene.line((cx - 5.0 * u, cy - 2.5 * u), (cx, cy + 2.5 * u), 1.9 * u, Color::WHITE.with_alpha(0.8));
            pen.scene.line((cx, cy + 2.5 * u), (cx + 5.0 * u, cy - 2.5 * u), 1.9 * u, Color::WHITE.with_alpha(0.8));
            pen.words(tr_str(note), flat(80.0, 343.0, 262.0, 22.0), font(16.0 * u, Color::WHITE.with_alpha(0.74)), Align::Left);

            pen.scene.fill(flat(398.0, 498.0, 1.4, 360.0), 0.0, Color::WHITE.with_alpha(0.12));
            if count > SEEN {
                let tall = (360.0 * SEEN as f32 / count as f32).max(26.0);
                let at = (360.0 - tall) * (start / (count - SEEN) as f32).clamp(0.0, 1.0);
                pen.scene.fill(flat(397.4, 498.0 + at, 2.6, tall), 1.3 * u, Color::WHITE.with_alpha(0.42));
            }
            let order = (0..songs.len()).filter(|i| songs[*i].id != playing).chain((0..songs.len()).filter(|i| songs[*i].id == playing));
            for i in order {
                let song = &songs[i];
                let slot = slot(first + i);
                let middle = row_middle(slot);
                let fade = row_fade(slot) * turned;
                if fade < 0.004 {
                    continue;
                }
                if song.id == playing {
                    let solid = (fade * 1.6).min(1.0);
                    if solid < 1.0 {
                        pen.scene.push_layer(Layer::new(flat(-20.0, middle - 74.0, 480.0, 160.0)).opacity(solid));
                    }
                    slab(&mut pen, &flat, (middle, 88.0 - 12.0 * slot.abs().min(1.0)), song, arts[i], accent, u, (time, moving));
                    if solid < 1.0 {
                        pen.scene.pop_layer();
                    }
                    continue;
                }
                if lit[i] > 0.01 {
                    pen.scene.fill(flat(-8.0, middle - 31.0, 400.0, 62.0), 14.0 * u, Color::WHITE.with_alpha(0.1 * lit[i]));
                }
                let slide = 14.0 * (1.0 - turned);
                let art = flat(1.0 + slide, middle - 25.0, 50.0, 50.0);
                match arts[i] {
                    Some(image) => pen.scene.image(image, art, 8.0 * u, fade),
                    None => pen.scene.fill(art, 8.0 * u, Color::WHITE.with_alpha(0.08 * fade)),
                }
                pen.words(&song.title, flat(66.0 + slide, middle - 22.0, 318.0, 24.0), bold(18.5 * u, Color::WHITE.with_alpha((0.82 + 0.18 * lit[i]) * fade)), Align::Left);
                pen.words(&song.artist_names(), flat(66.0 + slide, middle + 4.0, 318.0, 22.0), font(16.5 * u, Color::WHITE.with_alpha(0.52 * fade)), Align::Left);
            }
            let disc = flat(342.0, 324.0, 40.0, 40.0);
            pen.scene.fill(disc, 20.0 * u, Color::WHITE.with_alpha(0.14 + 0.12 * roll_lit));
        });
        let (x, y) = seen_from(362.0, 344.0);
        let mark = plan.around(x, y, 13.0, 17.0);
        ui.render(scene, text_system, row().w_full().h_full().center().opacity(alpha).child(icon("update", 15.0 * u, Color::WHITE)), mark.outset(4.0 * u));

        let spot = |from: f32, to: f32, top: f32, low: f32| {
            let ((x0, a), (x1, b)) = (seen_from(from, top), seen_from(to, top));
            let ((_, c), (_, d)) = (seen_from(from, low), seen_from(to, low));
            let (y0, y1) = ((a + b) * 0.5, (c + d) * 0.5);
            plan.rect(x0, y0, x1 - x0, y1 - y0)
        };
        let touch = |ui: &mut Ui, scene: &mut Scene, text: &mut TextSystem, me: Id, place: Rect| ui.render(scene, text, div().id(me).w_full().h_full(), place);
        touch(ui, scene, text_system, id("desk-list"), spot(-10.0, 420.0, 296.0, 900.0));
        touch(ui, scene, text_system, id("desk-page"), spot(0.0, 330.0, 305.0, 368.0));
        touch(ui, scene, text_system, id("desk-roll"), plan.around(x, y, 34.0, 42.0));
        for i in 0..songs.len() {
            let slot = slot(first + i);
            if row_fade(slot) > 0.12 {
                let (middle, tall) = (row_middle(slot), 30.0 + 12.0 * (1.0 - slot.abs()).max(0.0));
                touch(ui, scene, text_system, id_at("desk-row", first + i), spot(-6.0, 392.0, middle - tall, middle + tall));
            }
        }
    }

    fn desk_cards(&mut self, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, plan: &Plan, (words, bare, whole): (f32, f32, f32), anim: bool) {
        let u = plan.unit;
        let page = self.desk.page;
        let centre = self.desk_centre();
        let count = self.desk_songs(page).len();
        let at = ui.anim(sub(id("desk-at"), page as u64), centre as f32, if anim { 0.36 } else { 0.0 }, Curve::Ios);
        let scale = scene.scale();
        let from = (at.floor() as usize).saturating_sub(3);
        let mut near: Vec<(usize, f32)> = (from..count.min(from + 8)).map(|i| (i, i as f32 - at)).filter(|(_, away)| away.abs() < 3.0).collect();
        near.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        let playing = self.current.clone();
        let live = self.canvas_image.filter(|_| playing.as_ref().is_some_and(|s| self.canvas.as_ref().is_some_and(|c| c.song_id() == s.id)));
        for (index, away) in near {
            let mut song = self.desk_songs(page)[index].clone();
            let main = index == centre;
            if main && words > 0.5 {
                song = playing.clone().unwrap_or(song);
            }
            let slot = (index + 2).checked_sub(centre).filter(|s| *s < 5);
            let lit = slot.map_or(0.0, |s| hover(ui, id_at("desk-card", s)));
            let mut pose = pose(away);
            let mut alpha = pose.alpha * whole;
            let (mut x, mut y) = (915.0 + pose.x, 571.0);
            if main {
                x += (698.0 - x) * words;
                y -= 3.0 * words;
                pose.size *= 1.0 + 0.04 * words;
                pose.turn += (0.3 - pose.turn) * words;
                alpha *= 1.0 - bare;
                if let Some((px, py)) = ui.input.pointer.filter(|_| lit > 0.0) {
                    let (cx, cy) = plan.at(x, y);
                    pose.turn += (px - cx) / (CARD.0 * u) * 0.24 * lit;
                    y += (py - cy) / (CARD.1 * u) * 4.0 * lit;
                }
                pose.size *= 1.0 + 0.025 * lit;
            } else {
                alpha *= (1.0 - words * 1.5).max(0.0);
                x -= 90.0 * words;
                pose.size *= 1.0 + 0.03 * lit;
            }
            if alpha <= 0.01 {
                continue;
            }
            let url = self.backend.downloads.song_cover(&song);
            let art = self.images.get(&self.backend, &url, ART * u, ART * u, scale);
            let tint = self.images.theme(&url).unwrap_or(Color::hex(0x3a4a50));
            let moving = live.filter(|_| playing.as_ref().is_some_and(|s| s.id == song.id));
            let (wide, tall) = (CARD.0 * pose.size, CARD.1 * pose.size);
            let place = plan.around(x, y, wide, tall);
            scene.soft(place.outset(-6.0 * u), 20.0 * u, 26.0 * u, Color::BLACK.with_alpha(0.4 * alpha));
            let bounds = place.outset(26.0 * u);
            self.tilted(scene, bounds, plan.at(x, y), (pose.turn, CARD_DEEP * u), alpha, |scene| {
                face(&mut Pen { scene, text: text_system }, place, u * pose.size, &song, (moving, art), tint);
            });
            if let Some(slot) = slot.filter(|_| whole > 0.5 && (main || words < 0.5)) {
                let (sin, cos) = pose.turn.sin_cos();
                let edge = |side: f32| x + side * wide * 0.5 * cos * CARD_DEEP / (CARD_DEEP + side * wide * 0.5 * sin);
                let place = plan.rect(edge(-1.0), y - tall * 0.5, edge(1.0) - edge(-1.0), tall);
                ui.render(scene, text_system, div().id(id_at("desk-card", slot)).w_full().h_full(), place);
            }
        }
        if anim && whole > 0.5 {
            self.desk_dust(ui, scene, plan, (915.0 - 217.0 * words, 571.0), (1.0 - bare) * whole);
        }
    }

    fn desk_dust(&self, ui: &Ui, scene: &mut Scene, plan: &Plan, (x, y): (f32, f32), alpha: f32) {
        let time = ui.time();
        let ink = self.ambience_tone().unwrap_or(Color::WHITE).lerp(Color::WHITE, 0.45);
        for i in 0..16 {
            let k = i as f32;
            let turn = k * 2.399 + time * 0.05;
            let far = 1.0 + 0.09 * (k * 1.7 + time * 0.4).sin();
            let shine = (0.5 + 0.5 * (time * (1.1 + 0.13 * k) + k * 2.1).sin()).powi(3);
            let (px, py) = plan.at(x + 158.0 * far * turn.cos(), y + 182.0 * far * turn.sin());
            let r = (1.1 + 0.8 * (k * 0.7).sin().abs()) * plan.unit;
            scene.soft(Rect::new(px - r, py - r, r * 2.0, r * 2.0), r, 2.4 * plan.unit, ink.with_alpha(0.75 * shine * alpha));
        }
    }

    fn desk_tools(&mut self, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, plan: &Plan, (words, whole): (f32, f32)) {
        let u = plan.unit;
        let pages = self.desk_pages();
        let film = pref_bool(&self.settings, DESK_FILM, true);
        let small = pref_bool(&self.settings, DESK_SMALL, false);
        let tools = [("desk-search", 1155.0, "search", false), ("desk-film", 1212.0, "vinyl", film), ("desk-small", 1269.0, if small { "expand" } else { "shrink" }, false)];
        for (name, x, glyph, on) in tools {
            let button = disc(ui, id(name), glyph, 38.0 * u, 16.0 * u, on);
            ui.render(scene, text_system, button, plan.around(x, 787.0, 38.0, 38.0));
        }
        if whole > 0.5 && words < 0.5 && pages.len() > 1 {
            for (i, page) in pages.iter().enumerate() {
                let me = id_at("desk-dot", i);
                let on = *page == self.desk.page;
                let lit = hover(ui, me);
                let r = if on { 6.0 } else { 4.6 + lit };
                let x = 552.0 + 22.0 * i as f32;
                scene.fill(plan.around(x, 787.0, r * 2.0, r * 2.0), r * u, Color::WHITE.with_alpha(if on { 1.0 } else { 0.4 + 0.3 * lit }));
                ui.render(scene, text_system, div().id(me).w_full().h_full(), plan.around(x, 787.0, 22.0, 26.0));
            }
        }
        if whole > 0.5 && words > 0.5 {
            let bare = pref_bool(&self.settings, DESK_BARE, false);
            let eye = disc(ui, id("desk-bare"), "eye", 34.0 * u, 15.0 * u, bare);
            ui.render(scene, text_system, eye, plan.around(556.0, 787.0, 34.0, 34.0));
            if !bare {
                let me = id("desk-lyrics");
                let lit = hover(ui, me);
                let words = crate::ui::text("Other lyrics", bold(12.5 * u, Color::WHITE.with_alpha(0.75)).lines(1));
                let pill = row().id(me).w_full().h_full().center().gap(7.0 * u).radius(14.0 * u).bg(Color::rgba(0.1, 0.12, 0.13, 0.62 + 0.2 * lit));
                let pill = pill.child(icon("search", 12.0 * u, Color::WHITE.with_alpha(0.75))).child(words);
                ui.render(scene, text_system, pill, plan.around(705.0, 768.0, 124.0, 28.0));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn desk_bar(&mut self, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, plan: &Plan, song: &SongItem, url: &str, position: f64) {
        let u = plan.unit;
        let place = plan.rect(538.0, 819.0, 754.0, 69.0);
        scene.soft(place, 34.0 * u, 18.0 * u, Color::BLACK.with_alpha(0.3));
        scene.backdrop(Backdrop::blur(place, 30.0 * u).radius(34.5 * u).saturation(1.3));
        scene.fill(place, 34.5 * u, Color::rgba(0.24, 0.25, 0.26, 0.6));
        scene.stroke(place, 34.5 * u, 1.0, Color::WHITE.with_alpha(0.09));

        let words = pref_bool(&self.settings, DESK_WORDS, false);
        let silent = self.shown_volume() <= 0.001;
        let looped = if self.repeat == 1 { "repeatOne" } else { "repeat" };
        let plain: [(&'static str, f32, &'static str, f32, bool, f32); 8] = [
            ("desk-shuffle", 569.0, "shuffle", 18.0, self.shuffle, 0.55),
            ("desk-repeat", 751.0, looped, 17.0, self.repeat != 0, 0.55),
            ("desk-like", 1068.0, if self.current_liked() { "heartFilled" } else { "heart" }, 17.0, true, 0.9),
            ("desk-more", 1102.0, "more", 16.0, true, 0.9),
            ("desk-words", 1142.0, "lyrics", 19.0, true, 0.95),
            ("desk-tune", 1181.0, "tune", 18.0, true, 0.95),
            ("desk-light", 1220.0, "glow", 19.0, self.light_on(), 0.6),
            ("desk-mute", 1259.0, if silent { "mute" } else { "volume" }, 19.0, true, 0.95),
        ];
        for (name, x, glyph, size, on, rest) in plain {
            let me = id(name);
            let (lit, press) = (hover(ui, me), bounce(ui, me, 1.06, 0.88));
            let back = if name == "desk-words" && words { 0.24 } else { 0.13 * lit };
            let ink = Color::WHITE.with_alpha(if on { 0.95 } else { rest + 0.3 * lit });
            let y = if matches!(name, "desk-like" | "desk-more") { 848.0 } else { 854.0 };
            let side = 34.0;
            let button = row().id(me).w_full().h_full().radius(side * 0.5 * u).center().bg(Color::WHITE.with_alpha(back)).scale(press).child(icon(glyph, size * u, ink));
            ui.render(scene, text_system, button, plan.around(x, y, side, side));
        }
        let [back, play, on] = ["desk-prev", "desk-play", "desk-next"].map(id);
        let (went_back, went_on) = (ui.clicked(back), ui.clicked(on));
        let skip = (25.0 * u, 17.0 * u);
        let glyph = skip_glyph(ui, back, true, went_back, skip, Color::WHITE);
        let button = pad(ui, back, 40.0 * u, glyph);
        ui.render(scene, text_system, button, plan.around(614.0, 854.0, 40.0, 40.0));
        let glyph = play_glyph(ui, play, self.playing(), (18.0 * u, 22.0 * u), Color::WHITE);
        let button = pad(ui, play, 44.0 * u, glyph);
        ui.render(scene, text_system, button, plan.around(663.0, 854.0, 44.0, 44.0));
        let glyph = skip_glyph(ui, on, false, went_on, skip, Color::WHITE);
        let button = pad(ui, on, 40.0 * u, glyph);
        ui.render(scene, text_system, button, plan.around(712.0, 854.0, 40.0, 40.0));

        let scale = scene.scale();
        let thumb = plan.rect(779.0, 829.0, 40.0, 40.0);
        if let Some(art) = self.images.get(&self.backend, url, 40.0 * u, 40.0 * u, scale) {
            scene.image(art, thumb, 7.0 * u, 1.0);
        }
        let by = match song.album.as_ref().map(|a| a.name.as_str()).filter(|n| !n.is_empty()) {
            Some(album) => format!("{} — {album}", song.artist_names()),
            None => song.artist_names(),
        };
        let mut pen = Pen { scene, text: text_system };
        pen.words(&song.title, plan.rect(830.0, 829.0, 218.0, 20.0), bold(15.0 * u, Color::WHITE), Align::Left);
        pen.words(&by, plan.rect(830.0, 850.0, 218.0, 18.0), font(13.5 * u, Color::WHITE.with_alpha(0.68)), Align::Left);
        ui.render(scene, text_system, div().id(id("desk-open")).w_full().h_full(), plan.rect(776.0, 826.0, 272.0, 44.0));

        let seek = id("desk-seek");
        let duration = self.duration();
        let position = scrubbed(ui, seek, position, duration);
        let share = if duration > 0.0 { (position / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let grab = hover(ui, seek);
        ui.render(scene, text_system, div().id(seek).w_full().h_full(), plan.rect(779.0, 871.0, 333.0, 14.0));
        let thick = 2.4 + 2.0 * grab;
        let track = plan.rect(779.0, 878.0 - thick * 0.5, 333.0, thick);
        scene.fill(track, thick * 0.5 * u, Color::WHITE.with_alpha(0.24));
        scene.fill(Rect::new(track.x, track.y, (track.w * share).max(track.h), track.h), thick * 0.5 * u, Color::WHITE.with_alpha(0.95));
    }
}

fn pad<'a>(ui: &mut Ui, me: Id, size: f32, glyph: El<'a>) -> El<'a> {
    let (lit, press) = (hover(ui, me), bounce(ui, me, 1.05, 0.88));
    row().id(me).w_full().h_full().radius(size * 0.5).center().bg(Color::WHITE.with_alpha(0.13 * lit)).scale(press).child(glyph)
}

fn disc<'a>(ui: &mut Ui, me: Id, glyph: &'static str, size: f32, inner: f32, on: bool) -> El<'a> {
    let (lit, press) = (hover(ui, me), bounce(ui, me, 1.05, 0.9));
    let back = if on { Color::rgba(0.16, 0.24, 0.25, 0.7) } else { Color::rgba(0.03, 0.04, 0.05, 0.5) };
    let back = back.lerp(Color::rgba(1.0, 1.0, 1.0, 0.3), 0.3 * lit);
    row().id(me).w_full().h_full().radius(size * 0.5).center().bg(back).scale(press).child(icon(glyph, inner, Color::WHITE.with_alpha(0.9)))
}

#[allow(clippy::too_many_arguments)]
fn slab(pen: &mut Pen<'_>, flat: &impl Fn(f32, f32, f32, f32) -> Rect, (middle, tall): (f32, f32), song: &SongItem, art: Option<ImageId>, accent: Color, u: f32, (time, moving): (f32, bool)) {
    let top = middle - tall * 0.5;
    let wide = LIST_WIDE - 9.0;
    let round = 15.0 * u;
    let body = flat(9.0, top, wide, tall);
    let side = |k: f32, y: f32| flat(9.0 - 17.0 * k, top + y, wide, tall);
    pen.scene.soft(flat(4.0, top + 12.0, wide, tall), round, 20.0 * u, Color::BLACK.with_alpha(0.5));
    let steps = 9;
    for i in (1..=steps).rev() {
        let k = i as f32 / steps as f32;
        let tone = Color::hex(0x8d8b88).lerp(Color::hex(0x3b3d3d), 1.0 - k * 0.8);
        pen.scene.fill(side(k, 1.0 + 3.0 * k), round, tone);
    }
    let glass = Fill::Linear { from: (body.x, body.y), to: (body.right(), body.bottom()), start: Color::hex(0x6b6c69), end: Color::hex(0x3a3e3e) };
    pen.scene.fill(body, round, glass);
    let sheen = Fill::Linear { from: (body.x, body.y), to: (body.x, body.y + body.h * 0.55), start: Color::WHITE.with_alpha(0.13), end: Color::WHITE.with_alpha(0.0) };
    pen.scene.fill(body, round, sheen);
    pen.scene.stroke(body, round, 1.2 * u, Color::WHITE.with_alpha(0.3));
    let cover = flat(29.0, middle - 26.0, 52.0, 52.0);
    match art {
        Some(image) => pen.scene.image(image, cover, 8.0 * u, 1.0),
        None => pen.scene.fill(cover, 8.0 * u, Color::BLACK.with_alpha(0.3)),
    }
    let ink = accent.lerp(Color::WHITE, 0.12);
    pen.words(&song.title, flat(98.0, middle - 26.0, 290.0, 27.0), bold(20.0 * u, ink), Align::Left);
    pen.words(&song.artist_names(), flat(98.0, middle + 2.0, 290.0, 24.0), font(17.0 * u, Color::WHITE.with_alpha(0.8)), Align::Left);
    for i in 0..4 {
        let k = i as f32;
        let beat = if moving { 0.5 + 0.5 * (time * (6.2 + 1.7 * k) + k * 1.9).sin() * (time * 2.3 + k).cos().abs().max(0.35) } else { 0.15 };
        let high = 5.0 + 13.0 * beat;
        pen.scene.fill(flat(408.0 + 7.0 * k, middle + 22.0 - high, 4.0, high), 1.6 * u, ink);
    }
}

fn face(pen: &mut Pen<'_>, place: Rect, u: f32, song: &SongItem, (live, art): (Option<ImageId>, Option<ImageId>), tint: Color) {
    let round = 19.0 * u;
    let low = tint.lerp(Color::hex(0x17282c), 0.62);
    let body = Fill::Linear { from: (place.x, place.y), to: (place.x, place.bottom()), start: Color::hex(0x23292b).with_alpha(0.93), end: low.with_alpha(0.93) };
    pen.scene.fill(place, round, body);
    let glow = Fill::Linear { from: (place.x, place.bottom()), to: (place.x, place.bottom() - 80.0 * u), start: tint.lerp(Color::WHITE, 0.15).with_alpha(0.26), end: tint.with_alpha(0.0) };
    pen.scene.fill(place, round, glow);
    pen.scene.stroke(place, round, (1.3 * u).max(1.0), Color::WHITE.with_alpha(0.24));
    let picture = Rect::new(place.x + 10.0 * u, place.y + 10.0 * u, ART * u, ART * u);
    match live.or(art) {
        Some(image) => pen.scene.image(image, picture, 13.0 * u, 1.0),
        None => pen.scene.fill(picture, 13.0 * u, Color::WHITE.with_alpha(0.07)),
    }
    let line = |y: f32, tall: f32| Rect::new(place.x + 12.0 * u, place.y + y * u, place.w - 24.0 * u, tall * u);
    pen.words(&song.title, line(253.0, 22.0), bold(16.5 * u, Color::WHITE), Align::Center);
    pen.words(&song.artist_names(), line(276.0, 20.0), font(14.5 * u, Color::WHITE.with_alpha(0.66)), Align::Center);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_stand_where_the_reference_has_them() {
        let half = |p: Pose, side: f32| {
            let (sin, cos) = p.turn.sin_cos();
            let u = side * CARD.0 * 0.5 * p.size;
            let near = CARD_DEEP / (CARD_DEEP + u * sin);
            (p.x + u * cos * near, CARD.1 * p.size * near)
        };
        for (away, edge, tall) in [(1.0, 286.0, 285.0), (2.0, 379.0, 245.0)] {
            let (x, h) = half(pose(away), 1.0);
            assert!((x - edge).abs() < 8.0 && (h - tall).abs() < 8.0, "{away}: {x} {h}");
            let (left, same) = half(pose(-away), -1.0);
            assert!((left + x).abs() < 0.1 && (same - h).abs() < 0.1);
        }
        assert_eq!(pose(0.0), Pose { x: 0.0, size: 1.0, turn: 0.0, alpha: 1.0 });
        assert_eq!(pose(3.0).alpha, 0.0);
    }

    #[test]
    fn the_list_rolls_smoothly_and_stops_at_both_ends() {
        assert_eq!([row_middle(0.0), row_middle(1.0), row_middle(2.0), row_middle(7.0)], [416.0, 489.0, 551.0, 861.0]);
        for i in -10..80 {
            let (a, b) = (row_middle(i as f32 * 0.1), row_middle(i as f32 * 0.1 + 0.1));
            assert!(b > a && b - a < 8.0, "{i}: {a} {b}");
        }
        assert!(row_fade(0.0) == 1.0 && row_fade(-0.5) == 0.0 && row_fade(8.3) == 0.0);
        assert_eq!([rolled(0, 40, -3.0), rolled(0, 40, 90.0), rolled(5, 40, -9.0), rolled(38, 40, 4.0), rolled(0, 3, 2.0)], [0.0, 33.0, -5.0, 0.0, 0.0]);
    }

    #[test]
    fn the_list_leans_like_the_reference() {
        let (left, top) = seen_from(0.0, 372.0);
        let (right, far_top) = seen_from(LIST_WIDE, 372.0);
        let (_, far_low) = seen_from(LIST_WIDE, 460.0);
        assert!((left - 262.0).abs() < 0.1 && (top - 372.0).abs() < 0.1);
        assert!((right - 526.0).abs() < 6.0 && (far_top - 407.0).abs() < 5.0 && (far_low - 481.0).abs() < 5.0, "{right} {far_top} {far_low}");
    }
}
