use super::effect_pictures::{Beat, STAGE, STAGE_LINE};
use super::effects::{card, chip, chips, fold, knob, link, note, options, panel, percent, segments, slide, switch_row, FAINT, SOFT};
use super::settings::back_button;
use super::settings_prefs::set_pref;
use super::stage_view::{draw, Look, View, COLORS, PITCH, YAW};
use super::Shell;
use crate::audio::stage::{StageSound, Thing as Heard, COPIES};
use crate::gfx::{Color, Rect};
use crate::i18n::tr_str;
use crate::theme::{bold, font};
use crate::ui::{col, div, icon, id, id_at, paint, row, sub, text, text_raw, Curve, El, Id, Painter, Ui};
use crate::widgets::hover;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use vinyl_core::library::AppSettings;

pub(super) const AMBIENCE: usize = 4;
pub(super) const SUB: usize = 5;
pub(super) const YOU: i32 = -1;
const NAMES: [&str; 6] = ["Vocal", "Center", "Left", "Right", "Ambience", "Sub"];
const WALLS: [(&str, f32, f32); 3] = [("Soft", 0.45, 0.7), ("Wood", 0.22, 0.45), ("Concrete", 0.08, 0.15)];
const SPEAKERS: [&str; 3] = ["Off", "Plain stereo", "Keep 3D"];
const ROOM_H: f32 = 420.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Thing {
    pub id: i32,
    pub kind: usize,
    pub at: [f32; 3],
    pub level: f32,
    pub muted: bool,
    pub solo: bool,
    pub width: f32,
}

impl Default for Thing {
    fn default() -> Self {
        Self { id: 0, kind: 0, at: [0.0, 0.4, 0.5], level: 0.0, muted: false, solo: false, width: 0.6 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct You {
    pub at: [f32; 3],
    pub yaw: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Room {
    pub on: bool,
    pub preset: Option<String>,
    pub things: Vec<Thing>,
    pub you: You,
    pub size: f32,
    pub walls: usize,
    pub amount: f32,
    pub level: f32,
    pub speakers: usize,
}

struct Preset {
    id: &'static str,
    name: &'static str,
    spots: [[f32; 3]; 5],
    width: f32,
    subs: &'static [[f32; 3]],
    you: [f32; 3],
    size: f32,
    walls: usize,
    amount: f32,
}

const PRESETS: [Preset; 6] = [
    Preset {
        id: "studio",
        name: "Studio",
        spots: [[0.0, 0.42, 0.45], [0.0, 0.4, 0.52], [-0.62, 0.4, 0.42], [0.62, 0.4, 0.42], [0.0, 0.75, -0.7]],
        width: 0.6,
        subs: &[[0.0, 0.06, 0.55]],
        you: [0.0, 0.39, -0.2],
        size: 0.18,
        walls: 1,
        amount: 0.35,
    },
    Preset {
        id: "living",
        name: "Living room",
        spots: [[0.0, 0.38, 0.6], [0.0, 0.3, 0.7], [-0.8, 0.36, 0.6], [0.8, 0.36, 0.6], [0.0, 0.6, -0.85]],
        width: 0.9,
        subs: &[[-0.85, 0.05, 0.85]],
        you: [0.0, 0.35, -0.15],
        size: 0.3,
        walls: 0,
        amount: 0.45,
    },
    Preset {
        id: "front",
        name: "Front row",
        spots: [[0.0, 0.3, 0.55], [0.0, 0.25, 0.75], [-0.45, 0.28, 0.6], [0.45, 0.28, 0.6], [0.0, 0.6, -0.8]],
        width: 1.0,
        subs: &[[-0.6, 0.04, 0.7], [0.6, 0.04, 0.7]],
        you: [0.0, 0.21, -0.3],
        size: 0.6,
        walls: 1,
        amount: 0.55,
    },
    Preset {
        id: "onstage",
        name: "On stage",
        spots: [[0.0, 0.3, 0.25], [0.0, 0.25, -0.45], [-0.7, 0.28, 0.05], [0.7, 0.28, 0.05], [0.0, 0.5, 0.9]],
        width: 1.0,
        subs: &[[0.0, 0.04, -0.5]],
        you: [0.0, 0.27, 0.0],
        size: 0.45,
        walls: 1,
        amount: 0.4,
    },
    Preset {
        id: "around",
        name: "All around",
        spots: [[0.0, 0.38, 0.5], [0.0, 0.9, 0.1], [-0.75, 0.38, -0.35], [0.75, 0.38, -0.35], [0.0, 0.85, -0.6]],
        width: 0.8,
        subs: &[[0.0, 0.05, 0.6]],
        you: [0.0, 0.35, 0.0],
        size: 0.3,
        walls: 0,
        amount: 0.4,
    },
    Preset {
        id: "hall",
        name: "Concert hall",
        spots: [[0.0, 0.2, 0.55], [0.0, 0.18, 0.7], [-0.4, 0.2, 0.6], [0.4, 0.2, 0.6], [0.0, 0.6, -0.2]],
        width: 1.0,
        subs: &[[0.0, 0.02, 0.6]],
        you: [0.0, 0.15, -0.35],
        size: 0.9,
        walls: 2,
        amount: 0.7,
    },
];

impl Default for Room {
    fn default() -> Self {
        let empty = Self { on: false, preset: None, things: Vec::new(), you: You::default(), size: 0.0, walls: 1, amount: 0.0, level: 0.0, speakers: 1 };
        empty.with(&PRESETS[0])
    }
}

fn times(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

impl Room {
    fn with(self, preset: &Preset) -> Self {
        let main = preset.spots.iter().enumerate().map(|(kind, at)| (kind, *at));
        let all = main.chain(preset.subs.iter().map(|at| (SUB, *at)));
        let things = all.enumerate().map(|(i, (kind, at))| Thing { id: i as i32, kind, at, width: preset.width, ..Thing::default() }).collect();
        Self {
            preset: Some(preset.id.into()),
            things,
            you: You { at: preset.you, yaw: 0.0 },
            size: preset.size,
            walls: preset.walls,
            amount: preset.amount,
            ..self
        }
    }

    pub fn metres(&self) -> [f32; 3] {
        let size = self.size.clamp(0.0, 1.0);
        let wide = 3.5 * (22.0f32 / 3.5).powf(size);
        [wide, wide * 1.3, 2.6 + 6.4 * size.powf(1.5)]
    }

    pub fn thing(&self, key: i32) -> Option<&Thing> {
        self.things.iter().find(|t| t.id == key)
    }

    pub fn spot(&self, key: i32) -> Option<[f32; 3]> {
        if key == YOU { Some(self.you.at) } else { self.thing(key).map(|t| t.at) }
    }

    fn move_to(&mut self, key: i32, at: [f32; 3]) {
        let at = [at[0].clamp(-1.0, 1.0), at[1].clamp(0.0, 1.0), at[2].clamp(-1.0, 1.0)];
        if key == YOU {
            self.you.at = at;
        } else if let Some(it) = self.things.iter_mut().find(|t| t.id == key) {
            it.at = at;
        }
        self.preset = None;
    }

    pub fn silent(&self, it: &Thing) -> bool {
        it.muted || (!it.solo && self.things.iter().any(|t| t.solo && !t.muted))
    }

    fn copies(&self, kind: usize) -> usize {
        self.things.iter().filter(|t| t.kind == kind).count()
    }

    fn add(&mut self, kind: usize) -> Option<i32> {
        if self.copies(kind) >= COPIES {
            return None;
        }
        let id = self.things.iter().map(|t| t.id).max().unwrap_or(-1) + 1;
        let last = self.things.iter().rfind(|t| t.kind == kind).cloned().unwrap_or(Thing { kind, ..Thing::default() });
        let x = if last.at[0] > 0.5 { last.at[0] - 0.4 } else { last.at[0] + 0.4 };
        self.things.push(Thing { id, at: [x, last.at[1], last.at[2]], solo: false, ..last });
        self.preset = None;
        Some(id)
    }

    fn remove(&mut self, key: i32) {
        if self.thing(key).is_some_and(|t| self.copies(t.kind) > 1) {
            self.things.retain(|t| t.id != key);
            self.preset = None;
        }
    }

    fn names(&self) -> Vec<String> {
        let mut seen = [0usize; 6];
        let mut name = |t: &Thing| {
            seen[t.kind] += 1;
            if seen[t.kind] == 1 { tr_str(NAMES[t.kind]).to_string() } else { format!("{} {}", tr_str(NAMES[t.kind]), seen[t.kind]) }
        };
        self.things.iter().map(&mut name).collect()
    }

    fn sound(&self, speaker: bool) -> StageSound {
        let [w, d, h] = self.metres();
        let real = |at: [f32; 3]| [at[0] * w / 2.0, at[1] * h, at[2] * d / 2.0];
        let (_, absorb, damp) = WALLS[self.walls.min(2)];
        let mut sound = StageSound {
            on: self.on && !(speaker && self.speakers == 0),
            speakers: speaker && self.speakers == 1,
            room: [w, d, h],
            absorb,
            damp,
            amount: self.amount,
            listener: real(self.you.at),
            yaw: self.you.yaw,
            master: times(self.level),
            ..StageSound::default()
        };
        for (kind, slots) in sound.things.iter_mut().enumerate() {
            let copies = self.copies(kind).clamp(1, COPIES) as f32;
            for (slot, it) in slots.iter_mut().zip(self.things.iter().filter(|t| t.kind == kind)) {
                let gain = if self.silent(it) { 0.0 } else { times(it.level) / copies };
                *slot = Heard { at: real(it.at), gain, width: it.width };
            }
        }
        sound
    }
}

pub(super) fn room_of(settings: &AppSettings) -> Room {
    let saved = settings.prefs.pointer("/audioLab/stage").filter(|v| v.is_object());
    let mut room: Room = saved.and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    room.things.retain(|t| t.kind < NAMES.len());
    room
}

fn chosen_output(settings: &AppSettings, name: &str) -> Option<bool> {
    settings.prefs["audioLab"]["stageOutputs"].get(name).and_then(Value::as_bool)
}

pub(crate) fn build_stage(settings: &AppSettings, heard: Option<(&str, bool)>) -> StageSound {
    let speaker = heard.is_some_and(|(name, guess)| chosen_output(settings, name).unwrap_or(guess));
    room_of(settings).sound(speaker)
}

pub(crate) struct StageUi {
    picked: i32,
    yaw: f32,
    pitch: f32,
    adding: bool,
    heard: Option<(String, bool)>,
}

impl Default for StageUi {
    fn default() -> Self {
        Self { picked: 0, yaw: YAW, pitch: PITCH, adding: false, heard: None }
    }
}

#[derive(Clone, Copy, Default)]
struct Grab {
    held: bool,
    moving: bool,
    lifting: bool,
    hit: Option<i32>,
    away: (f32, f32),
    last: (f32, f32),
}

impl Shell {
    pub(super) fn follow_stage_output(&mut self) {
        let now = self.player.heard_on();
        let known = self.settings_ui.stage.heard.as_ref().map(|(name, speaker)| (name.as_str(), *speaker));
        if now != known {
            self.settings_ui.stage.heard = now.map(|(name, speaker)| (name.to_string(), speaker));
            self.apply_stage();
        }
    }

    pub(super) fn apply_stage(&mut self) {
        let sound = build_stage(&self.settings, self.player.heard_on());
        self.player.set_stage(sound);
    }
}

fn pulses(ui: &mut Ui, levels: [f32; 6], live: bool) -> [f32; 6] {
    let shown = ui.memory::<[f32; 6]>(id("stage-pulses"));
    for (shown, level) in shown.iter_mut().zip(levels) {
        let target = if live { level.clamp(0.0, 1.0).sqrt() } else { 0.0 };
        *shown += (target - *shown) * if target > *shown { 0.45 } else { 0.12 };
    }
    *shown
}

pub(super) fn small_picture<'a>(ui: &mut Ui, room: Room, beat: Beat) -> El<'a> {
    let on = ui.anim(id("pic-stage"), if room.on { 1.0 } else { 0.0 }, 0.4, Curve::FastOutSlowIn);
    let yaw = YAW + (beat.time * 0.35).sin() * 22.0 * (0.4 + 0.6 * on);
    let levels = [(beat.level * 2.2).min(1.0); 6];
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let view = View::new(r, room.metres(), yaw, PITCH + 6.0);
        draw(p, &view, &room, &Look { picked: None, on, small: true, levels, names: &[] });
    })
}

fn nearest(view: &View, room: &Room, at: (f32, f32)) -> Option<i32> {
    let all = room.things.iter().map(|t| (t.id, t.at)).chain([(YOU, room.you.at)]);
    all.map(|(key, spot)| (key, view.see(spot).at))
        .map(|(key, seen)| (key, (seen.0 - at.0).hypot(seen.1 - at.1)))
        .filter(|(_, far)| *far < 24.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(key, _)| key)
}

fn touch(ui: &mut Ui, me: Id, state: &mut StageUi, room: &mut Room) {
    let (dragging, origin, pointer, lift) = (ui.dragging(me), ui.gesture_origin(me), ui.input.pointer, ui.input.shift);
    let rect = ui.rect(me);
    let grab = ui.memory::<Grab>(sub(me, 1));
    let (true, Some(r), Some(start), Some(now)) = (dragging, rect, origin, pointer) else {
        *grab = Grab::default();
        return;
    };
    pull(grab, state, room, r, start, now, lift);
}

fn window(r: Rect) -> Rect {
    Rect::new(r.x, r.y, r.w, r.h - 34.0)
}

fn pull(grab: &mut Grab, state: &mut StageUi, room: &mut Room, r: Rect, start: (f32, f32), now: (f32, f32), lift: bool) {
    let view = View::new(window(r), room.metres(), state.yaw, state.pitch);
    let apart = |room: &Room, key: i32, at: (f32, f32)| {
        let spot = room.spot(key)?;
        let floor = view.on_level(at, spot[1])?;
        Some((spot[0] - floor.0, spot[2] - floor.1))
    };
    if !grab.held {
        let hit = nearest(&view, room, start);
        let away = hit.and_then(|key| apart(room, key, start)).unwrap_or_default();
        *grab = Grab { held: true, hit, away, last: start, ..Grab::default() };
        if let Some(key) = hit {
            state.picked = key;
        }
    }
    grab.moving |= (now.0 - start.0).hypot(now.1 - start.1) > 3.0;
    if !grab.moving {
        return;
    }
    let moved = (now.0 - grab.last.0, now.1 - grab.last.1);
    match grab.hit.and_then(|key| Some((key, room.spot(key)?))) {
        Some((key, spot)) if lift => {
            grab.lifting = true;
            room.move_to(key, [spot[0], spot[1] - moved.1 / view.tall(spot), spot[2]]);
        }
        Some((key, spot)) => {
            if std::mem::take(&mut grab.lifting) {
                grab.away = apart(room, key, now).unwrap_or_default();
            }
            if let Some((x, z)) = view.on_level(now, spot[1]) {
                room.move_to(key, [x + grab.away.0, spot[1], z + grab.away.1]);
            }
        }
        None => {
            state.yaw = (state.yaw - moved.0 * 0.35 + 180.0).rem_euclid(360.0) - 180.0;
            state.pitch = (state.pitch + moved.1 * 0.3).clamp(4.0, 88.0);
        }
    }
    grab.last = now;
}

fn round_button<'a>(ui: &mut Ui, me: Id, glyph: &'static str) -> El<'a> {
    let lit = hover(ui, me);
    row().id(me).size(36.0, 36.0).radius(18.0).center().bg(Color::WHITE.with_alpha(0.08 + 0.1 * lit)).child(icon(glyph, 17.0, Color::WHITE))
}

fn big_room<'a>(ui: &mut Ui, state: &mut StageUi, room: &mut Room, levels: [f32; 6]) -> El<'a> {
    let me = id("stage-room");
    touch(ui, me, state, room);
    if ui.clicked(id("stage-view")) {
        (state.yaw, state.pitch) = (YAW, PITCH);
    }
    if ui.clicked(id("stage-add")) {
        state.adding = !state.adding;
    }
    let on = ui.anim(sub(me, 2), if room.on { 1.0 } else { 0.0 }, 0.4, Curve::FastOutSlowIn);
    let (yaw, pitch, picked, shown, names) = (state.yaw, state.pitch, state.picked, room.clone(), room.names());
    let picture = paint(move |p: &mut Painter<'_>, r: Rect| {
        let view = View::new(window(r), shown.metres(), yaw, pitch);
        draw(p, &view, &shown, &Look { picked: Some(picked), on, small: false, levels, names: &names });
    });
    let buttons = col().gap(8.0).child(round_button(ui, id("stage-view"), "update")).child(round_button(ui, id("stage-add"), "plus"));
    let hint = text("Drag a dot to move it, with Shift to lift it. Drag the room to turn it.", font(11.5, FAINT));
    div()
        .w_full()
        .h(ROOM_H)
        .no_shrink()
        .radius(26.0)
        .bg(STAGE)
        .stroke(1.0, STAGE_LINE)
        .clip()
        .child(picture.id(me).w_full().h_full())
        .child(div().absolute(Some(12.0), Some(12.0), None, None).child(buttons))
        .child(row().absolute(None, Some(18.0), Some(12.0), Some(18.0)).justify_center().child(hint))
}

fn add_list<'a>(ui: &mut Ui, state: &mut StageUi, room: &mut Room) -> El<'a> {
    let mut line = row().w_full().no_shrink().wrap().gap(8.0);
    for (kind, name) in NAMES.iter().enumerate() {
        let me = id_at("stage-new", kind);
        let left = room.copies(kind) < COPIES;
        let words = format!("{} {}/{}", tr_str(name), room.copies(kind), COPIES);
        let inside = row().gap(8.0).align_center().child(mark(kind)).child(text_raw(words, font(14.0, if left { Color::WHITE } else { FAINT })));
        line = line.child(chip(ui, me, inside, false));
        if ui.clicked(me) {
            if let Some(key) = room.add(kind) {
                (state.picked, state.adding) = (key, false);
            }
        }
    }
    col().w_full().gap(10.0).pad(14.0, 0.0, 0.0, 0.0).child(card().gap(12.0).child(text("Add to the room", bold(15.0, Color::WHITE))).child(line))
}

fn mark<'a>(kind: usize) -> El<'a> {
    div().size(9.0, 9.0).radius(if kind == SUB { 2.5 } else { 4.5 }).no_shrink().bg(COLORS[kind])
}

fn decibels(db: f32) -> String {
    let sign = if db > 0.0 { "+" } else if db < 0.0 { "−" } else { "" };
    format!("{sign}{:.1} dB", db.abs())
}

fn metres(value: f32, less: &'static str, more: &'static str) -> String {
    if value.abs() < 0.05 {
        return tr_str("Middle").to_string();
    }
    format!("{:.1} m {}", value.abs(), tr_str(if value < 0.0 { less } else { more }))
}

fn spot_knobs<'a>(ui: &mut Ui, room: &mut Room, key: i32) -> [El<'a>; 3] {
    let at = room.spot(key).unwrap_or_default();
    let [w, d, h] = room.metres();
    let (side, x) = slide(ui, knob("stage-x", "Left to right", metres(at[0] * w / 2.0, "to the left", "to the right"), at[0], (-1.0, 1.0), 0.01));
    let (up, y) = slide(ui, knob("stage-y", "Height", format!("{:.1} m", at[1] * h), at[1], (0.0, 1.0), 0.01));
    let (ahead, z) = slide(ui, knob("stage-z", "Back to front", metres(at[2] * d / 2.0, "behind", "ahead"), at[2], (-1.0, 1.0), 0.01));
    if x.or(y).or(z).is_some() {
        room.move_to(key, [x.unwrap_or(at[0]), y.unwrap_or(at[1]), z.unwrap_or(at[2])]);
    }
    [side, up, ahead]
}

fn controls<'a>(ui: &mut Ui, state: &mut StageUi, room: &mut Room) -> El<'a> {
    let (switch, flip) = switch_row(ui, id("stage-on"), "3D simulation", room.on, false);
    if flip {
        room.on = !room.on;
    }
    let mut line = row().w_full().no_shrink().wrap().gap(8.0);
    let names = room.names();
    let all: Vec<(i32, Option<usize>, String)> =
        room.things.iter().zip(names).map(|(t, name)| (t.id, Some(t.kind), name)).chain([(YOU, None, tr_str("You").to_string())]).collect();
    for (i, (key, kind, name)) in all.into_iter().enumerate() {
        let me = id_at("stage-pick", i);
        if ui.clicked(me) {
            state.picked = key;
        }
        let on = state.picked == key;
        let ink = if on { Color::BLACK } else { Color::WHITE };
        let inside = row().gap(8.0).align_center().child(kind.map_or_else(|| icon("profile", 14.0, ink), mark)).child(text_raw(name, font(14.0, ink)));
        line = line.child(chip(ui, me, inside, on));
    }
    let key = state.picked;
    let mut sliders = panel().children(spot_knobs(ui, room, key));
    let mut below = None;
    if key == YOU {
        let yaw = room.you.yaw;
        let way = tr_str(if yaw < 0.0 { "to the left" } else { "to the right" });
        let words = if yaw == 0.0 { tr_str("Straight ahead").to_string() } else { format!("{:.0}° {way}", yaw.abs()) };
        let (facing, moved) = slide(ui, knob("stage-yaw", "Facing", words, yaw, (-180.0, 180.0), 1.0));
        sliders = sliders.child(facing);
        if let Some(v) = moved {
            (room.you.yaw, room.preset) = (v, None);
        }
    } else if let Some(i) = room.things.iter().position(|t| t.id == key) {
        let now = room.things[i].clone();
        let (level, a) = slide(ui, knob("stage-level", "Level", decibels(now.level), now.level, (-24.0, 6.0), 0.5));
        sliders = sliders.child(level);
        if now.kind == AMBIENCE {
            let (width, b) = slide(ui, knob("stage-width", "Width", percent(now.width), now.width, (0.0, 1.0), 0.01));
            sliders = sliders.child(width);
            if let Some(v) = b {
                (room.things[i].width, room.preset) = (v, None);
            }
        }
        if let Some(v) = a {
            (room.things[i].level, room.preset) = (v, None);
        }
        let mut buttons = row().w_full().no_shrink().gap(8.0).align_center();
        for (name, words, on) in [("stage-mute", "Mute", now.muted), ("stage-solo", "Solo", now.solo)] {
            let me = id(name);
            buttons = buttons.child(chip(ui, me, text(words, font(13.0, if on { Color::BLACK } else { Color::WHITE })), on));
            if ui.clicked(me) {
                let it = &mut room.things[i];
                if name == "stage-mute" { it.muted = !on } else { it.solo = !on }
                room.preset = None;
            }
        }
        buttons = buttons.child(div().grow(1.0));
        if room.copies(now.kind) > 1 {
            let (remove, gone) = link(ui, id("stage-remove"), "close", "Remove", true);
            buttons = buttons.child(remove);
            if gone {
                room.remove(key);
            }
        }
        below = Some(buttons);
    }
    card().gap(10.0).child(switch).child(line).child(sliders).child_opt(below)
}

fn title<'a>(words: &'static str) -> El<'a> {
    text(words, bold(15.0, Color::WHITE)).margin(2.0, 0.0, 2.0, 6.0)
}

fn rooms_card<'a>(ui: &mut Ui, room: &mut Room) -> El<'a> {
    let picked = PRESETS.iter().position(|p| room.preset.as_deref() == Some(p.id));
    let (line, chosen) = chips(ui, "stage-set", &PRESETS.each_ref().map(|p| p.name), picked);
    if let Some(i) = chosen {
        *room = std::mem::take(room).with(&PRESETS[i]);
    }
    card().gap(10.0).child(title("Rooms")).child(line)
}

fn room_card<'a>(ui: &mut Ui, room: &mut Room) -> El<'a> {
    let (walls, chosen) = segments(ui, "stage-walls", &WALLS.map(|w| w.0), room.walls);
    let [w, d, _] = room.metres();
    let (size, a) = slide(ui, knob("stage-size", "Size", format!("{w:.0} × {d:.0} m"), room.size, (0.0, 1.0), 0.01));
    let (amount, b) = slide(ui, knob("stage-amount", "Room sound", percent(room.amount), room.amount, (0.0, 1.0), 0.01));
    let (level, c) = slide(ui, knob("stage-out", "Output level", decibels(room.level), room.level, (-12.0, 6.0), 0.5));
    if chosen.is_some() || a.is_some() || b.is_some() {
        room.preset = None;
    }
    room.walls = chosen.unwrap_or(room.walls);
    room.size = a.unwrap_or(room.size);
    room.amount = b.unwrap_or(room.amount);
    room.level = c.unwrap_or(room.level);
    card().gap(10.0).child(title("The room")).child(walls).child(panel().child(size).child(amount).child(level))
}

fn output_card<'a>(ui: &mut Ui, settings: &mut AppSettings, heard: Option<(String, bool)>, room: &mut Room, dirty: &mut bool) -> El<'a> {
    let mut body = card().gap(10.0);
    if let Some((name, guess)) = heard {
        let chosen = chosen_output(settings, &name);
        let speaker = chosen.unwrap_or(guess);
        let (kinds, pick) = segments(ui, "stage-kind", &["Headphones", "Speaker"], usize::from(speaker));
        let playing = col().gap(3.0).px(6.0).child(text("Playing on", font(12.0, SOFT))).child(text_raw(name.clone(), font(17.0, Color::WHITE).lines(1)));
        let line = if chosen.is_none() { "Vinyl guessed this. If it's wrong, pick the right one." } else { "You picked this for this device." };
        body = body.child(playing).child(kinds).child(note(line).margin(0.0, 0.0, 0.0, 6.0));
        if let Some(i) = pick {
            set_pref(settings, &["audioLab", "stageOutputs", &name], json!(i == 1));
            *dirty = true;
        }
    }
    let (modes, pick) = segments(ui, "stage-speakers", &SPEAKERS, room.speakers);
    room.speakers = pick.unwrap_or(room.speakers);
    body.child(title("On speakers")).child(modes).child(note("3D sound is made for two ears. On speakers, plain stereo keeps your layout as left and right.").margin(0.0, 0.0, 0.0, 6.0))
}

pub(super) fn render_stage<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    let live = shell.playing() && shell.steer.is_none();
    let before = room_of(&shell.settings);
    let levels = pulses(ui, shell.player.stage_levels(), live && before.on);
    if live && before.on {
        ui.keep_moving();
    }
    let mut state = std::mem::take(&mut shell.settings_ui.stage);
    let mut room = before.clone();
    if room.spot(state.picked).is_none() {
        state.picked = room.things.first().map_or(YOU, |t| t.id);
    }
    let words = col()
        .margin(0.0, 0.0, 22.0, 4.0)
        .child(text("Simulation", bold(40.0, Color::hex(0x8a8a92)).line_height(1.1)))
        .child(text_raw("3D", bold(84.0, Color::WHITE).line_height(1.05)));
    let back = back_button(ui, id("stage-back"), "Audio FX");
    let picture = big_room(ui, &mut state, &mut room, levels);
    let open = state.adding;
    let adding = add_list(ui, &mut state, &mut room);
    let adding = fold(ui, id("stage-adding"), open, 150.0, adding);
    let cards = [
        controls(ui, &mut state, &mut room),
        rooms_card(ui, &mut room),
        room_card(ui, &mut room),
        output_card(ui, &mut shell.settings, state.heard.clone(), &mut room, dirty),
    ];
    if room != before {
        set_pref(&mut shell.settings, &["audioLab", "stage"], json!(room));
        super::effects::follow_changes(&mut shell.settings);
        *dirty = true;
    }
    shell.settings_ui.stage = state;
    let credit = note("Ear measurements by Bill Gardner and Keith Martin, MIT Media Lab.");
    let top = col().w_full().no_shrink().child(picture).child_opt(adding);
    col().w_full().child(back).child(words).child(options().gap(14.0).child(top).children(cards).child(credit.margin(0.0, 0.0, 0.0, 6.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_room_comes_back_the_same() {
        let mut s = AppSettings::default();
        assert_eq!(room_of(&s), Room::default());
        let mut room = Room { on: true, ..Room::default() }.with(&PRESETS[2]);
        room.move_to(0, [0.25, 0.5, -3.0]);
        set_pref(&mut s, &["audioLab", "stage"], json!(room));
        let back = room_of(&s);
        assert!(back.preset.is_none() && back.on && back.things.len() == 7 && (back.things[0].at[2] + 1.0).abs() < 1e-6);
        assert!((back.things[0].at[0] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn dragging_moves_a_dot_lifts_it_or_turns_the_room() {
        let r = Rect::new(0.0, 0.0, 600.0, 420.0);
        let (mut state, mut room, mut grab) = (StageUi::default(), Room::default(), Grab::default());
        let was = room.things[2].at;
        let start = View::new(window(r), room.metres(), YAW, PITCH).see(was).at;
        for step in 0..=10 {
            pull(&mut grab, &mut state, &mut room, r, start, (start.0 + step as f32 * 4.0, start.1), false);
        }
        let now = room.things[2].at;
        let seen = View::new(window(r), room.metres(), YAW, PITCH).see(now).at;
        assert!(state.picked == 2 && now[1] == was[1] && now != was && room.preset.is_none());
        assert!((seen.0 - start.0 - 40.0).abs() < 1.0 && (seen.1 - start.1).abs() < 1.0, "{seen:?} {start:?}");
        for step in 0..=10 {
            pull(&mut grab, &mut state, &mut room, r, start, (start.0 + 40.0, start.1 - step as f32 * 3.0), true);
        }
        let up = room.things[2].at;
        assert!(up[1] > now[1] && (up[0], up[2]) == (now[0], now[2]));

        let (mut empty, before) = (Grab::default(), room.clone());
        for step in 0..=10 {
            pull(&mut empty, &mut state, &mut room, r, (5.0, 5.0), (5.0 + step as f32 * 10.0, 5.0), false);
        }
        assert!(room == before && state.yaw < YAW - 20.0);
    }

    #[test]
    fn copies_share_the_level_and_the_last_one_stays() {
        let mut room = Room::default();
        let added = room.add(0).unwrap();
        assert!((room.sound(false).things[0][0].gain - 0.5).abs() < 1e-6);
        room.remove(added);
        room.remove(0);
        assert_eq!(room.copies(0), 1);
        (0..5).for_each(|_| {
            room.add(SUB);
        });
        assert_eq!(room.copies(SUB), COPIES);
    }

    #[test]
    fn solo_silences_the_rest_and_speakers_follow_the_choice() {
        let mut s = AppSettings::default();
        let mut room = Room { on: true, ..Room::default() };
        room.things[0].solo = true;
        let sound = room.sound(false);
        assert!(sound.things[0][0].gain == 1.0 && sound.things[2][0].gain == 0.0 && !sound.speakers);
        set_pref(&mut s, &["audioLab", "stage"], json!(room));
        assert!(build_stage(&s, Some(("Parlante", true))).speakers);
        set_pref(&mut s, &["audioLab", "stageOutputs", "Parlante"], json!(false));
        assert!(!build_stage(&s, Some(("Parlante", true))).speakers);
    }
}
