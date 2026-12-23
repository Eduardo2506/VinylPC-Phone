use super::cover_fade;
use super::effect_pictures::{dot, ring, Point};
use super::player::{clock, Stage, LYRICS_FROM};
use super::settings_prefs::{pref_f32, set_pref};
use super::Shell;
use crate::gfx::{Color, Fill, ImageId, Rect, Scene, TextSystem};
use crate::i18n::tr_str;
use crate::theme::bold;
use crate::ui::{div, id, id_at, row, Curve, Icons, Ui};
use std::f32::consts::{PI, TAU};
use vinyl_core::youtube::models::SongItem;

const TALL: f32 = 1.64;
const HUB: f32 = 0.467;
const NOTCH: f32 = TAU / 24.0;
const SHOWN: usize = 7;
const SLIDE: f32 = 0.3;
const VOLUME_STAYS: f32 = 1.6;
const SCRUB_STAYS: f32 = 4.0;
const THEME: &[&str] = &["nowPlaying", "ipodTheme"];

struct Look {
    body: [u32; 2],
    face: u32,
    edge: u32,
    ink: u32,
    hub: u32,
    dark: bool,
}

const LOOKS: [Look; 4] = [
    Look { body: [0xe9e9e9, 0xd9d9d9], face: 0xffffff, edge: 0xb9b9b9, ink: 0xa4a4a4, hub: 0xe6e6e6, dark: false },
    Look { body: [0x7d7c7d, 0x1e1e1e], face: 0x2a2a2a, edge: 0x1a1a1a, ink: 0xffffff, hub: 0x7d7c7d, dark: false },
    Look { body: [0x7d7c7d, 0x1e1e1e], face: 0xde2029, edge: 0x1a1a1a, ink: 0xffffff, hub: 0x5d5c5d, dark: false },
    Look { body: [0x060606, 0x000000], face: 0x121212, edge: 0x242424, ink: 0x8a8a8a, hub: 0x050505, dark: true },
];

struct Glass {
    back: Color,
    ink: Color,
    soft: Color,
    head: [u32; 2],
    line: Color,
    blank: Color,
}

impl Glass {
    fn of(dark: bool) -> Self {
        if dark {
            Self { back: Color::hex(0x0b0b0b), ink: Color::hex(0xf2f2f2), soft: Color::hex(0x9c9c9c), head: [0x3a3a3a, 0x151515], line: Color::hex(0x2e2e2e), blank: Color::hex(0x222222) }
        } else {
            Self { back: Color::WHITE, ink: Color::BLACK, soft: Color::hex(0x6f6f6f), head: [0xfdfdfd, 0xb4b9be], line: Color::hex(0x8c8c8c), blank: Color::hex(0xd9d9d9) }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Page {
    Main,
    Music,
    Playing,
    Lists,
    Liked,
    Recent,
    List { id: String, name: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    Menu,
    Next,
    Play,
    Previous,
    Hub,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Bar {
    #[default]
    Time,
    Volume,
    Scrub,
}

#[derive(Clone, Debug)]
struct Entry {
    page: Page,
    at: usize,
    first: usize,
}

impl Entry {
    fn new(page: Page) -> Self {
        Self { page, at: 0, first: 0 }
    }

    fn step(&mut self, by: i32, count: usize) {
        self.at = (self.at as i32 + by).clamp(0, count.max(1) as i32 - 1) as usize;
        self.first = self.first.clamp((self.at + 1).saturating_sub(SHOWN), self.at);
    }
}

#[derive(Default)]
struct Spin {
    last: Option<f32>,
    travelled: f32,
    turned: bool,
    way: i32,
    streak: f32,
    seen: f32,
}

impl Spin {
    fn follow(&mut self, angle: f32) -> i32 {
        let Some(last) = self.last.replace(angle) else { return 0 };
        let away = (angle - last + PI).rem_euclid(TAU) - PI;
        self.travelled += away;
        self.notches()
    }

    fn notches(&mut self) -> i32 {
        let steps = (self.travelled / NOTCH) as i32;
        self.travelled -= steps as f32 * NOTCH;
        self.turned |= steps != 0;
        steps
    }

    fn quicker(&mut self, steps: i32, now: f32) -> i32 {
        let way = steps.signum();
        if way != self.way || now - self.seen > 0.18 {
            self.streak = now;
        }
        (self.way, self.seen) = (way, now);
        steps << ((now - self.streak) as i32).clamp(0, 4)
    }
}

pub(crate) struct Ipod {
    stack: Vec<Entry>,
    leaving: Option<(Entry, bool, f32)>,
    bar: Bar,
    touched: f32,
    target: Option<f64>,
    spin: Spin,
    wheel: f32,
    glow: (Option<Zone>, f32),
    songs: Option<(String, Vec<SongItem>)>,
}

impl Default for Ipod {
    fn default() -> Self {
        Self {
            stack: vec![Entry::new(Page::Main), Entry::new(Page::Playing)],
            leaving: None,
            bar: Bar::Time,
            touched: 0.0,
            target: None,
            spin: Spin::default(),
            wheel: 0.0,
            glow: (None, 0.0),
            songs: None,
        }
    }
}

impl Ipod {
    fn top(&self) -> &Entry {
        self.stack.last().unwrap_or(&HOME)
    }

    fn push(&mut self, page: Page, now: f32) {
        self.leaving = Some((self.top().clone(), true, now));
        self.stack.push(Entry::new(page));
        self.bar = Bar::Time;
    }

    fn back(&mut self, now: f32) {
        if self.stack.len() > 1 {
            self.leaving = self.stack.pop().map(|e| (e, false, now));
        }
    }

    pub fn accept(&mut self, id: String, songs: Vec<SongItem>) {
        self.songs = Some((id, songs));
    }
}

static HOME: Entry = Entry { page: Page::Main, at: 0, first: 0 };

struct Line {
    title: String,
    under: String,
    opens: bool,
}

pub(super) struct Body {
    x: f32,
    y: f32,
    w: f32,
}

impl Body {
    pub fn new(w: f32, h: f32) -> Self {
        let room = w * LYRICS_FROM;
        let wide = ((h - 100.0) / TALL).min(room * 0.76);
        Self { x: (room - wide) * 0.5 + 10.0, y: 72.0 + (h - 100.0 - wide * TALL) * 0.5, w: wide }
    }

    fn rect(&self) -> Rect {
        Rect::new(self.x, self.y, self.w, self.w * TALL)
    }

    fn screen(&self) -> Rect {
        Rect::new(self.x + self.w * 0.075, self.y + self.w * 0.082, self.w * 0.85, self.w * 0.642)
    }

    fn hub(&self) -> Point {
        (self.x + self.w * 0.5, self.y + self.w * 1.172)
    }

    fn wheel(&self) -> f32 {
        self.w * 0.335
    }

    pub fn near(&self, x: f32, y: f32) -> bool {
        self.rect().outset(50.0).contains(x, y)
    }

    fn angle(&self, p: Point) -> Option<f32> {
        let c = self.hub();
        let (x, y) = (p.0 - c.0, p.1 - c.1);
        (x.hypot(y) > self.wheel() * 0.22).then(|| y.atan2(x))
    }

    fn zone(&self, p: Point) -> Option<Zone> {
        let c = self.hub();
        let (x, y) = (p.0 - c.0, p.1 - c.1);
        let away = x.hypot(y);
        if away > self.wheel() * 1.04 {
            return None;
        }
        if away < self.wheel() * HUB {
            return Some(Zone::Hub);
        }
        let degrees = (y.atan2(x).to_degrees() + 90.0).rem_euclid(360.0);
        Some(match degrees {
            d if !(45.0..315.0).contains(&d) => Zone::Menu,
            d if d < 135.0 => Zone::Next,
            d if d < 225.0 => Zone::Play,
            _ => Zone::Previous,
        })
    }
}

impl Shell {
    fn ipod_songs(&self, page: &Page) -> Vec<SongItem> {
        let Some(library) = self.library.snapshot() else { return Vec::new() };
        match page {
            Page::Liked => library.liked_songs.clone(),
            Page::Recent => library.recent_songs.clone(),
            Page::List { id, .. } => self.ipod.songs.as_ref().filter(|s| s.0 == *id).map(|s| s.1.clone()).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    fn ipod_lines(&self, page: &Page) -> Vec<Line> {
        let open = |title: &'static str| Line { title: tr_str(title).to_string(), under: String::new(), opens: true };
        let songs = |songs: &[SongItem]| songs.iter().map(|s| Line { title: s.title.clone(), under: s.artist_names(), opens: false }).collect::<Vec<_>>();
        let library = self.library.snapshot();
        match page {
            Page::Main => vec![open("Music"), open("Now Playing"), Line { opens: false, ..open("Shuffle songs") }],
            Page::Music => vec![open("Playlists"), open("Liked Songs"), open("Recently played")],
            Page::Playing => Vec::new(),
            Page::Lists => library.map(|l| l.playlists.iter().map(|p| Line { title: p.name.clone(), under: String::new(), opens: true }).collect()).unwrap_or_default(),
            Page::Liked => library.map(|l| songs(&l.liked_songs)).unwrap_or_default(),
            Page::Recent => library.map(|l| songs(&l.recent_songs)).unwrap_or_default(),
            Page::List { id, .. } => self.ipod.songs.as_ref().filter(|s| s.0 == *id).map(|s| songs(&s.1)).unwrap_or_default(),
        }
    }

    fn ipod_count(&self) -> usize {
        let library = self.library.snapshot();
        match &self.ipod.top().page {
            Page::Main | Page::Music => 3,
            Page::Playing => 0,
            Page::Lists => library.map_or(0, |l| l.playlists.len()),
            Page::Liked => library.map_or(0, |l| l.liked_songs.len()),
            Page::Recent => library.map_or(0, |l| l.recent_songs.len()),
            Page::List { id, .. } => self.ipod.songs.as_ref().filter(|s| s.0 == *id).map_or(0, |s| s.1.len()),
        }
    }

    fn ipod_pick(&mut self, at: usize, now: f32) {
        let page = self.ipod.top().page.clone();
        let next = match (&page, at) {
            (Page::Main, 0) => Page::Music,
            (Page::Main, 1) => Page::Playing,
            (Page::Main, _) => {
                let mut songs = self.ipod_songs(&Page::Liked);
                if songs.is_empty() {
                    songs = self.ipod_songs(&Page::Recent);
                }
                if songs.is_empty() {
                    return;
                }
                let start = (now * 1000.0) as usize % songs.len();
                self.play_list(songs, start);
                if !self.shuffle {
                    self.set_shuffle(true);
                }
                Page::Playing
            }
            (Page::Music, 0) => Page::Lists,
            (Page::Music, 1) => Page::Liked,
            (Page::Music, _) => Page::Recent,
            (Page::Lists, at) => {
                let Some(list) = self.library.snapshot().and_then(|l| l.playlists.get(at)) else { return };
                let (id, name) = (list.id.clone(), list.name.clone());
                self.backend.ipod_list(id.clone());
                Page::List { id, name }
            }
            (page, at) => {
                let songs = self.ipod_songs(page);
                if at >= songs.len() {
                    return;
                }
                self.play_list(songs, at);
                Page::Playing
            }
        };
        self.ipod.push(next, now);
    }

    fn ipod_turn(&mut self, steps: i32, now: f32) {
        if self.ipod.top().page != Page::Playing {
            let steps = self.ipod.spin.quicker(steps, now);
            let count = self.ipod_count();
            if let Some(top) = self.ipod.stack.last_mut() {
                top.step(steps, count);
            }
            return;
        }
        self.ipod.touched = now;
        if self.ipod.bar == Bar::Scrub {
            let long = self.duration();
            let from = self.ipod.target.unwrap_or_else(|| self.position());
            self.ipod.target = Some((from + f64::from(steps) * (long / 90.0).max(1.0)).clamp(0.0, long));
        } else {
            self.ipod.bar = Bar::Volume;
            let level = (self.player.volume() + steps as f32 / 40.0).clamp(0.0, 1.0);
            self.player.set_volume(level);
        }
    }

    fn ipod_press(&mut self, zone: Zone, now: f32) {
        self.ipod.glow = (Some(zone), now);
        let playing = self.ipod.top().page == Page::Playing;
        match zone {
            Zone::Menu if playing && self.ipod.bar != Bar::Time => self.ipod_settle(),
            Zone::Menu => self.ipod.back(now),
            Zone::Next => self.next(),
            Zone::Previous => self.previous(),
            Zone::Play => self.toggle_play(),
            Zone::Hub if playing && self.ipod.bar == Bar::Scrub => self.ipod_settle(),
            Zone::Hub if playing => (self.ipod.bar, self.ipod.touched) = (Bar::Scrub, now),
            Zone::Hub => self.ipod_pick(self.ipod.top().at, now),
        }
    }

    fn ipod_settle(&mut self) {
        if let Some(target) = self.ipod.target.take() {
            self.seek(target);
        }
        if self.ipod.bar == Bar::Volume {
            self.save_volume();
        }
        self.ipod.bar = Bar::Time;
    }
}

fn hands(shell: &mut Shell, ui: &mut Ui, body: &Body) {
    let (wheel, now) = (id("fp-ipod-wheel"), ui.time());
    let pointer = ui.input.pointer;
    if ui.dragging(wheel) {
        let steps = match pointer.and_then(|p| body.angle(p)) {
            Some(angle) => shell.ipod.spin.follow(angle),
            None => {
                shell.ipod.spin.last = None;
                0
            }
        };
        if steps != 0 {
            shell.ipod_turn(steps, now);
        }
    } else {
        if ui.clicked(wheel) && !shell.ipod.spin.turned {
            if let Some(zone) = ui.gesture_origin(wheel).or(pointer).and_then(|p| body.zone(p)) {
                shell.ipod_press(zone, now);
            }
        }
        (shell.ipod.spin.last, shell.ipod.spin.travelled, shell.ipod.spin.turned) = (None, 0.0, false);
    }
    if pointer.is_some_and(|(x, y)| body.rect().contains(x, y)) {
        shell.ipod.wheel += ui.input.wheel + ui.input.scroll_direct;
        let steps = (shell.ipod.wheel / 42.0) as i32;
        if steps != 0 {
            shell.ipod.wheel -= steps as f32 * 42.0;
            let volume = shell.ipod.top().page == Page::Playing && shell.ipod.bar != Bar::Scrub;
            shell.ipod_turn(if volume { -steps } else { steps }, now);
        }
    }
    if shell.ipod.top().page != Page::Playing {
        let first = shell.ipod.top().first;
        if let Some(k) = (0..SHOWN).find(|k| ui.clicked(id_at("fp-ipod-line", *k))) {
            let at = first + k;
            if at < shell.ipod_count() {
                if let Some(top) = shell.ipod.stack.last_mut() {
                    top.at = at;
                }
                shell.ipod_pick(at, now);
            }
        }
    }
    let stays = if shell.ipod.bar == Bar::Volume { VOLUME_STAYS } else { SCRUB_STAYS };
    if shell.ipod.bar != Bar::Time {
        if now - shell.ipod.touched > stays {
            shell.ipod_settle();
        } else {
            ui.keep_moving();
        }
    }
    for i in 0..LOOKS.len() {
        if ui.clicked(id_at("fp-ipod-look", i)) {
            set_pref(&mut shell.settings, THEME, serde_json::json!(i));
            shell.backend.update_settings(shell.settings.clone());
        }
    }
}

fn arrow(scene: &mut Scene, (x, y): Point, s: f32, ink: Color) {
    let width = s * 0.24;
    scene.line((x - s * 0.3, y - s * 0.55), (x + s * 0.3, y), width, ink);
    scene.line((x + s * 0.3, y), (x - s * 0.3, y + s * 0.55), width, ink);
}

fn slab(scene: &mut Scene, body: &Body, look: &Look) {
    let r = body.rect();
    let corner = body.w * 0.075;
    scene.soft(r.translate(0.0, 22.0), corner, 60.0, Color::BLACK.with_alpha(0.45));
    scene.fill(r, corner, Fill::Linear { from: (0.0, r.y), to: (0.0, r.bottom()), start: Color::hex(look.body[0]), end: Color::hex(look.body[1]) });
    for (from, to) in [(r.x, r.x + body.w * 0.045), (r.right(), r.right() - body.w * 0.045)] {
        scene.fill(r, corner, Fill::Linear { from: (from, 0.0), to: (to, 0.0), start: Color::BLACK.with_alpha(0.11), end: Color::BLACK.with_alpha(0.0) });
    }
    scene.fill(r, corner, Fill::Linear { from: (0.0, r.bottom() - body.w * 0.2), to: (0.0, r.bottom()), start: Color::BLACK.with_alpha(0.0), end: Color::BLACK.with_alpha(0.2) });
    scene.stroke(r, corner, 1.0, Color::WHITE.with_alpha(0.22));
}

fn wheel(scene: &mut Scene, text: &mut TextSystem, body: &Body, look: &Look, glow: Option<(Zone, f32)>, playing: bool) {
    let (c, r) = (body.hub(), body.wheel());
    let ink = Color::hex(look.ink);
    dot(scene, c, r, Color::hex(look.face));
    ring(scene, c, r - 1.2, 1.2, Color::hex(look.edge));
    let lit = if look.ink == 0xa4a4a4 { Color::BLACK } else { Color::WHITE };
    if let Some((zone, alpha)) = glow.filter(|g| g.0 != Zone::Hub) {
        let turn = match zone {
            Zone::Menu => -PI * 0.5,
            Zone::Next | Zone::Hub => 0.0,
            Zone::Play => PI * 0.5,
            Zone::Previous => PI,
        };
        let spot = (c.0 + turn.cos() * r * 0.76, c.1 + turn.sin() * r * 0.76);
        let size = r * 0.24;
        scene.soft(Rect::new(spot.0 - size * 0.4, spot.1 - size * 0.4, size * 0.8, size * 0.8), size * 0.4, size * 0.6, lit.with_alpha(0.22 * alpha));
    }
    let style = bold(r * 0.115, ink).tracking(0.05).lines(1);
    let long = text.layout("MENU", &style, scene.scale()).width;
    scene.text(text, "MENU", c.0 - long * 0.5, c.1 - r * 0.83, &style);
    let s = r * 0.085;
    for way in [-1.0f32, 1.0] {
        let x = c.0 + way * r * 0.77;
        for k in [-0.5f32, 0.35] {
            arrow_solid(scene, (x + way * k * s * 1.05, c.1), s * way, ink);
        }
        scene.fill(Rect::new(x + way * s * 1.02 - s * 0.12, c.1 - s * 0.62, s * 0.24, s * 1.24), 0.0, ink);
    }
    let y = c.1 + r * 0.77;
    if playing {
        for k in [-0.34f32, 0.34] {
            scene.fill(Rect::new(c.0 + k * s * 1.5 - s * 0.2, y - s * 0.62, s * 0.4, s * 1.24), 1.0, ink);
        }
    } else {
        arrow_solid(scene, (c.0, y), s * 1.15, ink);
    }
    let pressed = glow.filter(|g| g.0 == Zone::Hub).map_or(0.0, |g| g.1);
    dot(scene, c, r * HUB, Color::hex(look.hub).lerp(Color::BLACK, 0.1 * pressed));
    ring(scene, c, r * HUB - 1.2, 1.2, Color::hex(look.edge));
}

fn arrow_solid(scene: &mut Scene, (x, y): Point, s: f32, ink: Color) {
    let steps = (s.abs() * 2.0).ceil().max(6.0) as usize;
    let wide = s.abs() / steps as f32;
    for k in 0..steps {
        let t = (k as f32 + 0.5) / steps as f32;
        let tall = s.abs() * 1.24 * (1.0 - t);
        let at = x - s * 0.5 + s * t;
        scene.fill(Rect::new(at - wide * 0.5, y - tall * 0.5, wide + 0.4, tall), 0.0, ink);
    }
}

fn header(scene: &mut Scene, text: &mut TextSystem, r: Rect, k: f32, title: &str, glass: &Glass, playing: bool) {
    scene.fill(r, 0.0, Fill::Linear { from: (0.0, r.y), to: (0.0, r.bottom()), start: Color::hex(glass.head[0]), end: Color::hex(glass.head[1]) });
    scene.fill(Rect::new(r.x, r.bottom() - 1.0, r.w, 1.0), 0.0, glass.line);
    scene.text(text, title, r.x + 10.0 * k, r.y + 6.5 * k, &bold(18.0 * k, glass.ink).line_height(1.2).wrap(r.w - 100.0 * k).lines(1));
    let blue = Color::hex(0x2a8bdd);
    let (x, y, tall) = (r.right() - 66.0 * k, r.y + r.h * 0.5, 13.0 * k);
    if playing {
        arrow_solid(scene, (x, y), tall * 0.86, blue);
    } else {
        for at in [-4.5f32, 1.0] {
            scene.fill(Rect::new(x + at * k, y - tall * 0.5, 4.0 * k, tall), 0.0, blue);
        }
    }
    let cell = Rect::new(r.right() - 46.0 * k, y - 7.5 * k, 33.0 * k, 15.0 * k);
    scene.fill(cell, 2.0 * k, Color::hex(0x6e6e6e));
    scene.fill(Rect::new(cell.right(), y - 3.0 * k, 2.5 * k, 6.0 * k), 0.0, Color::hex(0x6e6e6e));
    scene.fill(cell.outset(-1.5 * k), 1.0, Fill::Linear { from: (0.0, cell.y), to: (0.0, cell.bottom()), start: Color::hex(0xd9f5b6), end: Color::hex(0x6dae34) });
}

fn list(scene: &mut Scene, text: &mut TextSystem, r: Rect, k: f32, entry: &Entry, lines: &[Line], empty: &str, glass: &Glass) {
    let tall = r.h / SHOWN as f32;
    if lines.is_empty() {
        scene.text(text, empty, r.x + 12.0 * k, r.y + 10.0 * k, &bold(17.0 * k, glass.soft).wrap(r.w - 24.0 * k).lines(2));
        return;
    }
    let bar = lines.len() > SHOWN;
    let wide = r.w - if bar { 16.0 * k } else { 0.0 };
    for (slot, line) in lines.iter().skip(entry.first).take(SHOWN).enumerate() {
        let y = r.y + slot as f32 * tall;
        let picked = entry.first + slot == entry.at;
        let (ink, soft) = if picked { (Color::WHITE, Color::WHITE.with_alpha(0.78)) } else { (glass.ink, glass.soft) };
        if picked {
            scene.fill(Rect::new(r.x, y, wide, tall), 0.0, Fill::Linear { from: (0.0, y), to: (0.0, y + tall), start: Color::hex(0x5db5ee), end: Color::hex(0x1f74c4) });
        }
        let room = wide - 22.0 * k - if line.opens { 18.0 * k } else { 0.0 };
        let share = if line.under.is_empty() { 1.0 } else { 0.62 };
        let style = bold(17.0 * k, ink).line_height(1.2).lines(1);
        let high = y + (tall - 20.4 * k) * 0.5;
        scene.text(text, &line.title, r.x + 11.0 * k, high, &style.wrap(room * share));
        if !line.under.is_empty() {
            let small = bold(14.0 * k, soft).line_height(1.2).lines(1);
            let long = text.layout(&line.under, &small, scene.scale()).width.min(room * 0.34);
            scene.text(text, &line.under, r.x + 11.0 * k + room - long, high + 2.0 * k, &small.wrap(room * 0.35));
        }
        if line.opens {
            arrow(scene, (r.x + wide - 14.0 * k, y + tall * 0.5), 9.0 * k, ink);
        }
    }
    if bar {
        let rail = Rect::new(r.right() - 14.0 * k, r.y, 14.0 * k, r.h);
        scene.fill(rail, 0.0, glass.blank.with_alpha(0.6));
        let size = (r.h * SHOWN as f32 / lines.len() as f32).max(26.0 * k);
        let at = entry.first as f32 / (lines.len() - SHOWN) as f32;
        scene.fill(Rect::new(rail.x + 2.0 * k, r.y + (r.h - size) * at, rail.w - 4.0 * k, size), 5.0 * k, Color::hex(0x3f93d6));
    }
}

fn leaning(scene: &mut Scene, cover: ImageId, r: Rect, back: Color) {
    let slices = (r.w / 3.0).ceil() as usize;
    let wide = r.w / slices as f32;
    for i in 0..slices {
        let t = i as f32 / slices as f32;
        let drop = r.h * 0.055 * t;
        let tall = r.h - drop * 2.0;
        let x = r.x + i as f32 * wide;
        let to = (i + 1) as f32 / slices as f32;
        scene.image_uv(cover, Rect::new(x, r.y + drop, wide + 0.6, tall), [t, 0.0, to, 1.0], 0.0, 1.0);
        let foot = r.bottom() - drop;
        scene.image_uv(cover, Rect::new(x, foot + 1.0, wide, tall * 0.18), [t, 1.0, to, 0.82], 0.0, 0.32);
    }
    let foot = r.bottom() - r.h * 0.055;
    scene.fill(Rect::new(r.x, foot, r.w + 1.0, r.h * 0.26), 0.0, Fill::Linear { from: (0.0, foot), to: (0.0, foot + r.h * 0.22), start: back.with_alpha(0.0), end: back });
}

fn playing_page(shell: &Shell, icons: &Icons, scene: &mut Scene, text: &mut TextSystem, r: Rect, k: f32, cover: Option<ImageId>, glass: &Glass) {
    let art = Rect::new(r.x + 24.0 * k, r.y + 24.0 * k, 186.0 * k, 206.0 * k);
    match cover {
        Some(cover) => leaning(scene, cover, art, glass.back),
        None => scene.fill(art, 0.0, glass.blank),
    }
    let song = shell.current.as_ref();
    let x = art.right() + 24.0 * k;
    let wide = r.right() - x - 12.0 * k;
    let title = song.map(|s| s.title.clone()).unwrap_or_else(|| tr_str("Nothing playing").to_string());
    let style = bold(21.0 * k, glass.ink).line_height(1.15).wrap(wide).lines(2);
    let tall = text.layout(&title, &style, scene.scale()).height;
    let y = art.y + art.h * 0.5 - (tall + 44.0 * k) * 0.5;
    scene.text(text, &title, x, y, &style);
    if let Some(song) = song {
        let soft = bold(16.5 * k, glass.soft).line_height(1.2).wrap(wide).lines(1);
        scene.text(text, &song.artist_names(), x, y + tall + 4.0 * k, &soft);
        let album = song.album.as_ref().map(|a| a.name.clone()).unwrap_or_default();
        scene.text(text, &album, x, y + tall + 25.0 * k, &soft);
    }
    let long = shell.duration();
    let at = shell.ipod.target.unwrap_or_else(|| shell.position());
    let volume = shell.ipod.bar == Bar::Volume;
    let share = if volume { shell.player.volume() } else if long > 0.0 { (at / long).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let track = Rect::new(r.x + 82.0 * k, r.bottom() - 41.0 * k, r.w - 164.0 * k, 21.0 * k);
    scene.fill(track, 0.0, Fill::Linear { from: (0.0, track.y), to: (0.0, track.bottom()), start: glass.back, end: glass.blank });
    let full = Rect::new(track.x, track.y, track.w * share, track.h);
    scene.fill(full, 0.0, Fill::Linear { from: (0.0, track.y), to: (0.0, track.bottom()), start: Color::hex(0x9ad6ff), end: Color::hex(0x2a8bdd) });
    scene.stroke(track, 0.0, 1.0, glass.line.with_alpha(0.5));
    if shell.ipod.bar == Bar::Scrub {
        let (x, y) = (full.right(), track.y + track.h * 0.5);
        scene.push_turn(PI * 0.25, (x, y));
        scene.fill(Rect::new(x - 8.0 * k, y - 8.0 * k, 16.0 * k, 16.0 * k), 1.0, glass.ink);
        scene.pop_turn();
    }
    if volume {
        for (name, x) in [("mute", track.x - 34.0 * k), ("volume", track.right() + 14.0 * k)] {
            icons.draw(scene, text, name, Rect::new(x, track.y, 21.0 * k, 21.0 * k), glass.ink);
        }
    } else {
        let style = bold(16.5 * k, glass.ink).line_height(1.2).lines(1);
        let (now, left) = (clock(at), format!("-{}", clock(long - at)));
        let wide = text.layout(&now, &style, scene.scale()).width;
        scene.text(text, &now, track.x - wide - 12.0 * k, track.y, &style);
        scene.text(text, &left, track.right() + 12.0 * k, track.y, &style);
    }
}

fn name_of(page: &Page) -> String {
    match page {
        Page::Main => "Vinyl".into(),
        Page::Music => tr_str("Music").into(),
        Page::Playing => tr_str("Now Playing").into(),
        Page::Lists => tr_str("Playlists").into(),
        Page::Liked => tr_str("Liked Songs").into(),
        Page::Recent => tr_str("Recently played").into(),
        Page::List { name, .. } => name.clone(),
    }
}

fn page(shell: &Shell, icons: &Icons, scene: &mut Scene, text: &mut TextSystem, r: Rect, k: f32, entry: &Entry, cover: Option<ImageId>, glass: &Glass) {
    scene.fill(r, 0.0, glass.back);
    if entry.page == Page::Playing {
        return playing_page(shell, icons, scene, text, r, k, cover, glass);
    }
    let lines = shell.ipod_lines(&entry.page);
    let half = matches!(entry.page, Page::Main | Page::Music);
    let empty = if matches!(&entry.page, Page::List { id, .. } if shell.ipod.songs.as_ref().is_none_or(|s| s.0 != *id)) { "Loading…" } else { "Nothing here yet" };
    if half {
        let art = Rect::new(r.x + r.w * 0.5, r.y, r.w * 0.5, r.h);
        let share = art.w / art.h;
        match cover {
            Some(cover) => scene.image_uv(cover, art, [0.5 - share * 0.5, 0.0, 0.5 + share * 0.5, 1.0], 0.0, 1.0),
            None => scene.fill(art, 0.0, glass.blank),
        }
        scene.fill(Rect::new(art.x, r.y, 14.0 * k, r.h), 0.0, Fill::Linear { from: (art.x, 0.0), to: (art.x + 14.0 * k, 0.0), start: Color::BLACK.with_alpha(0.4), end: Color::BLACK.with_alpha(0.0) });
    }
    let room = if half { Rect::new(r.x, r.y, r.w * 0.5, r.h) } else { r };
    list(scene, text, room, k, entry, &lines, tr_str(empty), glass);
}

pub(super) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, stage: &Stage, body: &Body) {
    let Stage { w, h, url, anim, controls_vis, .. } = *stage;
    hands(shell, ui, body);
    let now = ui.time();
    let picked = pref_f32(&shell.settings, THEME, 0.0) as usize % LOOKS.len();
    let look = &LOOKS[picked];
    let glass = Glass::of(look.dark);
    scene.fill(Rect::new(0.0, 0.0, w, h), 0.0, Color::BLACK.with_alpha(0.24));
    slab(scene, body, look);
    let outer = body.screen();
    let corner = outer.w * 0.03;
    scene.fill(outer, corner, Color::hex(if look.dark { 0x1c1c1c } else { 0x0e0e0e }));
    let inner = outer.outset(-outer.w * 0.0125);
    let k = inner.w / 474.0;
    let side = inner.w * 0.5;
    let art = cover_fade::cover(ui, id("fp-cover"), url, anim, |u| shell.images.get(&shell.backend, u, side, side, scene.scale()));
    let cover = art.over.or(art.under).map(|c| c.0);
    let bar = Rect::new(inner.x, inner.y, inner.w, 36.0 * k);
    let rest = Rect::new(inner.x, bar.bottom(), inner.w, inner.h - bar.h);
    scene.push_clip(inner, corner * 0.6);
    let top = shell.ipod.top().clone();
    let slide = shell.ipod.leaving.as_ref().map(|(_, _, since)| ((now - since) / SLIDE).clamp(0.0, 1.0)).filter(|t| *t < 1.0 && anim);
    if let (Some(t), Some((old, forward, _))) = (slide, shell.ipod.leaving.clone()) {
        ui.keep_moving();
        let e = Curve::Ios.at(t);
        let way = if forward { 1.0 } else { -1.0 };
        page(shell, &ui.icons, scene, text_system, rest.translate(-way * rest.w * e, 0.0), k, &old, cover, &glass);
        page(shell, &ui.icons, scene, text_system, rest.translate(way * rest.w * (1.0 - e), 0.0), k, &top, cover, &glass);
    } else {
        shell.ipod.leaving = None;
        page(shell, &ui.icons, scene, text_system, rest, k, &top, cover, &glass);
    }
    header(scene, text_system, bar, k, &name_of(&top.page), &glass, shell.playing());
    scene.pop_clip();
    scene.fill(outer, corner, Fill::Linear { from: (outer.x, outer.y), to: (outer.x + outer.w * 0.7, outer.bottom()), start: Color::WHITE.with_alpha(0.07), end: Color::WHITE.with_alpha(0.0) });

    let glow = shell.ipod.glow.0.map(|zone| (zone, 1.0 - ((now - shell.ipod.glow.1) / 0.32).clamp(0.0, 1.0))).filter(|g| g.1 > 0.0);
    if glow.is_some() {
        ui.keep_moving();
    }
    wheel(scene, text_system, body, look, glow, shell.playing());
    let (c, r) = (body.hub(), body.wheel());
    ui.render(scene, text_system, div().id(id("fp-ipod-wheel")).w_full().h_full(), Rect::new(c.0 - r, c.1 - r, r * 2.0, r * 2.0));
    if top.page != Page::Playing {
        let tall = rest.h / SHOWN as f32;
        for slot in 0..SHOWN {
            let line = Rect::new(rest.x, rest.y + slot as f32 * tall, rest.w, tall);
            ui.render(scene, text_system, div().id(id_at("fp-ipod-line", slot)).w_full().h_full(), line);
        }
    }
    if controls_vis > 0.01 {
        for (i, look) in LOOKS.iter().enumerate() {
            let me = id_at("fp-ipod-look", i);
            let at = Rect::new(body.x - 48.0, body.y + body.w * 0.2 + i as f32 * 34.0, 24.0, 24.0);
            let swatch = Color::hex(if i == 0 { look.body[0] } else if i == 2 { look.face } else { look.body[1] });
            let line = Color::WHITE.with_alpha(if i == picked { 1.0 } else { 0.32 });
            let dot = row().id(me).w_full().h_full().radius(12.0).center().bg(swatch).stroke(if i == picked { 2.5 } else { 1.0 }, line).opacity(controls_vis);
            ui.render(scene, text_system, dot, at);
        }
    }
}

pub(super) fn small_picture(scene: &mut Scene, r: Rect, cover: Option<ImageId>) {
    let tall = r.h - 8.0;
    let wide = tall / TALL;
    let body = Rect::new(r.x + r.w * 0.25 - wide * 0.5, r.y + 4.0, wide, tall);
    scene.fill(body, 6.0, Fill::Linear { from: (0.0, body.y), to: (0.0, body.bottom()), start: Color::hex(0xe9e9e9), end: Color::hex(0xcfcfcf) });
    let glass = Rect::new(body.x + wide * 0.1, body.y + wide * 0.1, wide * 0.8, wide * 0.6);
    scene.fill(glass, 2.0, Color::WHITE);
    if let Some(cover) = cover {
        scene.image(cover, Rect::new(glass.x + 2.0, glass.y + 4.0, glass.h * 0.66, glass.h * 0.66), 0.0, 1.0);
    }
    let c = (body.x + wide * 0.5, body.y + wide * 1.17);
    dot(scene, c, wide * 0.33, Color::WHITE);
    dot(scene, c, wide * 0.15, Color::hex(0xdcdcdc));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ipod_fits_beside_the_lyrics() {
        for (w, h) in [(1000.0, 640.0), (1280.0, 800.0), (1920.0, 1080.0)] {
            let body = Body::new(w, h);
            let r = body.rect();
            assert!(r.x > 50.0 && r.right() < w * LYRICS_FROM && r.y > 20.0 && r.bottom() < h - 10.0, "{w}x{h}");
            assert!(body.hub().1 + body.wheel() < r.bottom() - 4.0 && body.hub().1 - body.wheel() > body.screen().bottom());
        }
    }

    #[test]
    fn each_side_of_the_wheel_is_its_own_button() {
        let body = Body::new(1280.0, 800.0);
        let (c, r) = (body.hub(), body.wheel() * 0.8);
        let at = |x: f32, y: f32| body.zone((c.0 + x * r, c.1 + y * r));
        assert_eq!([at(0.0, -1.0), at(1.0, 0.0), at(0.0, 1.0), at(-1.0, 0.0), at(0.0, 0.0)].map(Option::unwrap), [Zone::Menu, Zone::Next, Zone::Play, Zone::Previous, Zone::Hub]);
        assert_eq!(at(2.0, 0.0), None);
    }

    #[test]
    fn a_full_turn_is_twenty_four_notches_either_way() {
        for way in [1.0f32, -1.0] {
            let mut spin = Spin::default();
            let steps: i32 = (0..=200).map(|i| spin.follow(((way * i as f32 / 200.0 * TAU * 1.001) + PI).rem_euclid(TAU) - PI)).sum();
            assert_eq!(steps, 24 * way as i32);
        }
    }

    #[test]
    fn the_picked_line_stays_on_the_glass() {
        let mut entry = Entry::new(Page::Liked);
        for by in [1, 5, 20, -3, -40, 400] {
            entry.step(by, 60);
            assert!(entry.first <= entry.at && entry.at < entry.first + SHOWN && entry.at < 60);
        }
        entry.step(1, 0);
        assert_eq!(entry.at, 0);
    }

    #[test]
    fn menu_goes_back_but_never_past_the_first_page() {
        let mut ipod = Ipod::default();
        ipod.push(Page::Music, 0.0);
        (0..5).for_each(|_| ipod.back(0.0));
        assert_eq!((ipod.stack.len(), &ipod.top().page), (1, &Page::Main));
    }
}
