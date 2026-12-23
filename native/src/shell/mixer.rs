use super::effect_pictures::{dot, trace, Point, STAGE, STAGE_LINE};
use super::effects::{card, chip, chips, fold, knob, link, note, panel, percent, segments, slide, switch_row, CHIP, FAINT, ROW, SOFT};
use super::equalizer::COLORS;
use super::settings::{back_button, page_title};
use super::settings_prefs::set_pref;
use super::Shell;
use crate::audio::mixer::kinds::{Kind, Knob, Scale, KINDS};
use crate::audio::mixer::meter::NONE;
use crate::audio::mixer::tail::{self, Tail, POINTS};
use crate::audio::mixer::{Bus, Focus, Mix, MixerControl, BUSES, COLORS as HUES, GAIN, MASTER, SLOTS};
use crate::gfx::{Align, Color, Fill, Rect, Scene};
use crate::i18n::tr_str;
use crate::theme::{bold, font};
use crate::ui::{col, div, icon, id, id_at, id_pair, paint, row, sub, text, text_raw, El, Id, Painter, Ui};
use crate::widgets::{hover, text_field, toggle_switch, TextFieldOpts};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use vinyl_core::library::AppSettings;

const MIXER: &[&str] = &["audioLab", "mixer"];
const MIXES: &[&str] = &["audioLab", "mixes"];
const WHITE: Color = Color::hex(0xf2f2f7);
const GREEN: Color = Color::hex(0x8fd98b);
const YELLOW: Color = Color::hex(0xf2d46b);
const RED: Color = Color::hex(0xf26b6b);
const BASS: Color = Color::hex(0xf2a46b);
const TREBLE: Color = Color::hex(0x6bbaf2);
const STRIP: f32 = 88.0;
const GAP: f32 = 10.0;
const FADER: f32 = 200.0;
const CABLES: f32 = 46.0;
const FLOOR: f32 = -60.0;
const TOP: f32 = 6.0;
const FOCUSES: [(Focus, &str); 5] =
    [(Focus::All, "Full mix"), (Focus::Mid, "Middle (mid)"), (Focus::Side, "Sides"), (Focus::Left, "Left side"), (Focus::Right, "Right side")];

#[derive(Default)]
pub(crate) struct MixerUi {
    bus: usize,
    adding: bool,
    saving: bool,
    name: String,
    bus_name: String,
    named: Option<usize>,
}

pub(super) fn mix_of(settings: &AppSettings) -> Mix {
    Mix::read(MIXER.iter().try_fold(&settings.prefs, |v, key| v.get(*key)).unwrap_or(&Value::Null))
}

fn keep(settings: &mut AppSettings, mix: &Mix) {
    set_pref(settings, MIXER, json!(mix));
}

fn saved(settings: &AppSettings) -> Vec<Value> {
    MIXES.iter().try_fold(&settings.prefs, |v, key| v.get(*key)).and_then(Value::as_array).cloned().unwrap_or_default()
}

fn hue(bus: &Bus) -> Color {
    if bus.is_master() { WHITE } else { COLORS[bus.color % HUES] }
}

fn name_of(bus: &Bus) -> String {
    match bus {
        b if b.is_master() => tr_str("Master").to_string(),
        b if !b.name.trim().is_empty() => b.name.clone(),
        b => format!("{} {}", tr_str("Bus"), b.id + 1),
    }
}

fn place(db: f32) -> f32 {
    if db >= 0.0 { 0.75 + (db / GAIN.1).min(1.0) * 0.25 } else { 0.75 * (1.0 - (db / GAIN.0).clamp(0.0, 1.0).sqrt()) }
}

fn db_at(place: f32) -> f32 {
    let p = place.clamp(0.0, 1.0);
    let db = if p >= 0.75 { (p - 0.75) / 0.25 * GAIN.1 } else { GAIN.0 * (1.0 - p / 0.75).powi(2) };
    if db.abs() < 0.6 { 0.0 } else { db }
}

fn db_words(db: f32) -> String {
    match db {
        d if d <= GAIN.0 + 0.05 => "−∞".into(),
        d if d > 0.0 => format!("+{d:.1}"),
        d => format!("{d:.1}").replace('-', "−"),
    }
}

fn lufs_words(v: f32) -> String {
    if v < -150.0 { "–".into() } else { format!("{v:.1}").replace('-', "−") }
}

#[derive(Clone, Copy, Default)]
struct Grip {
    from: Option<(f32, Point)>,
    clicked: f32,
}

enum Turned {
    To(f32),
    Back,
}

fn grip(ui: &mut Ui, me: Id, share: f32, travel: f32, aside: bool) -> Option<Turned> {
    let (time, holding, clicked) = (ui.time(), ui.dragging(me), ui.clicked(me));
    let (origin, now) = (ui.gesture_origin(me), ui.input.pointer);
    let kept = ui.memory::<Grip>(sub(me, 3));
    if clicked {
        let twice = time - kept.clicked < 0.4;
        kept.clicked = if twice { 0.0 } else { time };
        if twice {
            kept.from = None;
            return Some(Turned::Back);
        }
    }
    let (Some(start), Some(now), true) = (origin, now, holding) else {
        kept.from = None;
        return None;
    };
    let (share, start) = *kept.from.get_or_insert((share, start));
    let moved = start.1 - now.1 + if aside { now.0 - start.0 } else { 0.0 };
    (moved.abs() > 1.0).then(|| Turned::To((share + moved / travel).clamp(0.0, 1.0)))
}

fn arc(scene: &mut Scene, c: Point, r: f32, from: f32, sweep: f32, width: f32, color: Color) {
    let steps = (sweep.abs() / 7.0).ceil().max(1.0) as usize;
    let at = |k: usize| {
        let (sin, cos) = (from + sweep * k as f32 / steps as f32).to_radians().sin_cos();
        (c.0 + cos * r, c.1 + sin * r)
    };
    let points: Vec<Point> = (0..=steps).map(at).collect();
    trace(scene, &points, width, color);
}

struct Levels {
    shown: [[f32; 2]; BUSES + 1],
    held: [[f32; 2]; BUSES + 1],
    left: [[f32; 2]; BUSES + 1],
    loud: [f32; 5],
    history: Vec<f32>,
    waited: [f32; 2],
}

impl Default for Levels {
    fn default() -> Self {
        let floor = [[FLOOR; 2]; BUSES + 1];
        Self { shown: floor, held: floor, left: [[0.0; 2]; BUSES + 1], loud: [NONE; 5], history: vec![NONE; 120], waited: [0.0; 2] }
    }
}

impl Levels {
    fn follow(ui: &mut Ui, control: &MixerControl, on: bool) -> Arc<Self> {
        let dt = ui.dt().min(0.1);
        let kept = ui.memory::<Arc<Levels>>(id("mixer-levels"));
        let mut now = Levels { history: kept.history.clone(), ..**kept };
        if on {
            control.watch();
        }
        let fall = 24.0 * dt;
        for bus in 0..=BUSES {
            let peaks = control.peaks(bus);
            for side in 0..2 {
                let db = if on && peaks[side] > 1e-6 { (20.0 * peaks[side].log10()).max(FLOOR) } else { FLOOR };
                let level = db.max(now.shown[bus][side] - fall).max(FLOOR);
                now.shown[bus][side] = level;
                now.left[bus][side] -= dt;
                if level >= now.held[bus][side] {
                    (now.held[bus][side], now.left[bus][side]) = (level, 1.5);
                } else if now.left[bus][side] <= 0.0 {
                    now.held[bus][side] = (now.held[bus][side] - fall).max(level);
                }
            }
        }
        now.waited = now.waited.map(|w| w + dt);
        if now.waited[0] > 0.12 {
            now.waited[0] = 0.0;
            now.loud = control.loudness();
        }
        if now.waited[1] > 0.5 {
            now.waited[1] = 0.0;
            now.history.remove(0);
            now.history.push(if on { now.loud[1] } else { NONE });
        }
        *kept = Arc::new(now);
        kept.clone()
    }
}

fn fader<'a>(ui: &mut Ui, bus: &mut Bus, accent: Color) -> El<'a> {
    let me = id_at("mixer-fader", bus.id);
    match grip(ui, me, place(bus.gain_db), FADER - 16.0, false) {
        Some(Turned::To(p)) => bus.gain_db = db_at(p),
        Some(Turned::Back) => bus.gain_db = 0.0,
        None => {}
    }
    let (db, lit) = (bus.gain_db, hover(ui, me).max(if ui.dragging(me) { 1.0 } else { 0.0 }));
    let picture = paint(move |p: &mut Painter<'_>, r: Rect| {
        const THUMB: f32 = 16.0;
        let x = r.x + r.w * 0.5;
        let y = |db: f32| r.y + THUMB * 0.5 + (1.0 - place(db)) * (r.h - THUMB);
        for mark in [12.0, 6.0, 0.0, -6.0, -12.0, -24.0, -48.0] {
            let ink = FAINT.with_alpha(if mark == 0.0 { 0.95 } else { 0.45 });
            p.scene.fill(Rect::new(r.x, y(mark), r.w * 0.22, 1.0), 0.0, ink);
            p.scene.fill(Rect::new(r.x + r.w * 0.78, y(mark), r.w * 0.22, 1.0), 0.0, ink);
        }
        let at = y(db);
        p.scene.fill(Rect::new(x - 3.0, r.y, 6.0, r.h), 3.0, STAGE);
        p.scene.fill(Rect::new(x - 3.0, at, 6.0, r.y + r.h - at), 3.0, accent.with_alpha(0.85));
        p.scene.fill(Rect::new(r.x, at - THUMB * 0.5, r.w, THUMB), 5.0, Color::hex(0x3a3a40).lerp(Color::WHITE, 0.14 * lit));
        p.scene.fill(Rect::new(r.x + r.w * 0.2, at - 1.25, r.w * 0.6, 2.5), 1.25, accent);
    });
    div().id(me).size(28.0, FADER).no_shrink().child(picture.w_full().h_full())
}

fn meter<'a>(levels: &Levels, bus: usize) -> El<'a> {
    let (shown, held) = (levels.shown[bus], levels.held[bus]);
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let wide = (r.w - 2.0) * 0.5;
        let y = |db: f32| r.h * (1.0 - ((db - FLOOR) / (TOP - FLOOR)).clamp(0.0, 1.0));
        for side in 0..2 {
            let x = r.x + side as f32 * (wide + 2.0);
            let lit = y(shown[side]);
            let mut top = r.h - 3.0;
            while top > 0.0 {
                let db = FLOOR + (1.0 - top / r.h) * (TOP - FLOOR);
                let color = if db > 0.0 { RED } else if db > -6.0 { YELLOW } else { GREEN };
                p.scene.fill(Rect::new(x, r.y + top, wide, 3.0), 0.5, if top >= lit { color } else { STAGE });
                top -= 4.0;
            }
            if held[side] > FLOOR + 1.0 {
                p.scene.fill(Rect::new(x, r.y + y(held[side]), wide, 1.5), 0.0, if held[side] > 0.0 { RED } else { Color::WHITE });
            }
        }
    })
}

fn pan_dial<'a>(ui: &mut Ui, bus: &mut Bus, accent: Color) -> El<'a> {
    let me = id_at("mixer-pan", bus.id);
    match grip(ui, me, (bus.pan + 1.0) * 0.5, 140.0, true) {
        Some(Turned::To(p)) => bus.pan = if (p - 0.5).abs() < 0.015 { 0.0 } else { p * 2.0 - 1.0 },
        Some(Turned::Back) => bus.pan = 0.0,
        None => {}
    }
    let pan = bus.pan;
    let picture = paint(move |p: &mut Painter<'_>, r: Rect| {
        let c = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        arc(p.scene, c, r.w * 0.5 - 3.0, 135.0, 270.0, 3.0, Color::hex(0x3a3a3f));
        if pan.abs() > 0.004 {
            arc(p.scene, c, r.w * 0.5 - 3.0, 270.0, 135.0 * pan, 3.0, accent);
        }
        let (sin, cos) = (270.0 + 135.0 * pan).to_radians().sin_cos();
        dot(p.scene, (c.0 + cos * (r.w * 0.5 - 9.0), c.1 + sin * (r.w * 0.5 - 9.0)), 2.6, Color::WHITE);
    });
    div().id(me).size(36.0, 36.0).no_shrink().child(picture.w_full().h_full())
}

fn round_toggle<'a>(ui: &mut Ui, me: Id, letter: &'static str, on: bool, color: Color) -> El<'a> {
    let back = if on { color } else { CHIP.lerp(Color::WHITE, 0.1 * hover(ui, me)) };
    row().id(me).size(30.0, 30.0).radius(15.0).center().no_shrink().bg(back).child(text_raw(letter, bold(12.0, if on { Color::BLACK } else { SOFT })))
}

fn pill<'a>(ui: &mut Ui, me: Id, words: String, lit: Option<Color>) -> El<'a> {
    let back = lit.map_or(CHIP.lerp(Color::WHITE, 0.08 * hover(ui, me)), |c| CHIP.lerp(c, 0.24));
    row().id(me).h(25.0).px(10.0).radius(12.5).center().no_shrink().bg(back).child(text_raw(words, bold(11.0, lit.unwrap_or(SOFT)).lines(1)))
}

fn strip<'a>(ui: &mut Ui, bus: &mut Bus, levels: &Levels, state: &mut MixerUi) -> El<'a> {
    let accent = hue(bus);
    let (open, fx, mute, solo, input) =
        (id_at("mixer-open", bus.id), id_at("mixer-fx", bus.id), id_at("mixer-mute", bus.id), id_at("mixer-solo", bus.id), id_at("mixer-in", bus.id));
    if ui.clicked(open) || ui.clicked(fx) {
        (state.bus, state.adding) = (bus.id, false);
    }
    if ui.clicked(mute) {
        bus.mute = !bus.mute;
    }
    if ui.clicked(solo) {
        bus.solo = !bus.solo;
    }
    if ui.clicked(input) && !bus.is_master() {
        bus.song_in = !bus.song_in;
    }
    let chosen = ui.flag(sub(open, 2), state.bus == bus.id, 0.25);
    let number = if bus.is_master() { "M".to_string() } else { format!("{}", bus.id + 1) };
    let badge = row().size(30.0, 30.0).radius(15.0).center().no_shrink().stroke(2.0, accent).child(text_raw(number, bold(12.0, Color::WHITE)));
    let head = col().id(open).w_full().px(6.0).gap(6.0).align_center().no_shrink().child(badge).child(text_raw(name_of(bus), bold(13.0, Color::WHITE).lines(1)));
    let count = bus.slots.len();
    let effects = pill(ui, fx, if count > 0 { format!("{count} FX") } else { "FX".into() }, (count > 0).then_some(accent));
    let sound = row().gap(7.0).no_shrink().child(fader(ui, bus, accent)).child(meter(levels, bus.id).w(14.0).h(FADER));
    let dial = pan_dial(ui, bus, accent);
    let mut toggles = row().gap(6.0).no_shrink().child(round_toggle(ui, mute, "M", bus.mute, RED));
    if !bus.is_master() {
        toggles = toggles.child(round_toggle(ui, solo, "S", bus.solo, YELLOW));
    }
    let foot = if bus.is_master() {
        col().h(25.0).center().no_shrink().child(text_raw(format!("{} LUFS", lufs_words(levels.loud[1])), bold(11.0, SOFT)))
    } else {
        pill(ui, input, tr_str("Song input").into(), bus.song_in.then_some(accent))
    };
    col()
        .w(STRIP)
        .py(12.0)
        .gap(9.0)
        .radius(22.0)
        .no_shrink()
        .align_center()
        .bg(ROW.lerp(Color::WHITE, 0.05 * chosen))
        .stroke(1.5, accent.with_alpha(0.8 * chosen))
        .child(head)
        .child(effects)
        .child(sound)
        .child(text_raw(db_words(bus.gain_db), bold(12.0, Color::WHITE)))
        .child(dial)
        .child(toggles)
        .child(foot)
}

fn cables<'a>(mix: &Mix) -> El<'a> {
    let order: Vec<usize> = mix.all().map(|b| b.id).collect();
    let spot = move |id: usize| order.iter().position(|o| *o == id);
    let ropes: Vec<(usize, usize, f32, Color)> =
        mix.buses.iter().flat_map(|b| b.sends.iter().map(|s| (b.id, s.0, s.1, hue(b)))).filter_map(|(from, to, level, c)| Some((spot(from)?, spot(to)?, level, c))).collect();
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let x = |i: usize| r.x + i as f32 * (STRIP + GAP) + STRIP * 0.5;
        for (from, to, level, color) in &ropes {
            let (a, b) = (x(*from), x(*to));
            let sag = (r.h * 0.45 + from.abs_diff(*to) as f32 * 7.0).min(r.h * 1.25);
            let at = |k: usize| {
                let t = k as f32 / 28.0;
                let u = 1.0 - t;
                let hang = 3.0 * u * u * t * sag + 3.0 * u * t * t * sag;
                (a * (u * u * u + 3.0 * u * u * t) + b * (3.0 * u * t * t + t * t * t), r.y + hang)
            };
            let points: Vec<Point> = (0..=28).map(at).collect();
            trace(p.scene, &points, 1.5 + 2.5 * level, STAGE.lerp(*color, 0.35 + 0.6 * level));
        }
    })
}

fn heading<'a>(words: &'static str) -> El<'a> {
    text(words, bold(13.0, SOFT)).margin(0.0, 0.0, 8.0, 6.0)
}

fn console<'a>(ui: &mut Ui, mix: &mut Mix, levels: &Levels, state: &mut MixerUi) -> El<'a> {
    let add = id("mixer-add");
    if ui.clicked(add) {
        if let Some(new) = mix.add_bus() {
            (state.bus, state.adding) = (new, false);
        }
    }
    let mut line = row().gap(GAP).no_shrink();
    for bus in mix.buses.iter_mut().chain([&mut mix.master]) {
        line = line.child(strip(ui, bus, levels, state));
    }
    if mix.buses.len() < BUSES {
        let lit = hover(ui, add);
        let tile = col().id(add).w(STRIP).h(462.0).radius(22.0).no_shrink().center().gap(6.0).bg(Color::WHITE.with_alpha(0.04 * lit)).stroke(1.0, STAGE_LINE);
        line = line.child(tile.child(icon("plus", 22.0, Color::WHITE)).child(text("New bus", bold(12.0, Color::WHITE))));
    }
    let count = mix.buses.len() + 1;
    let ropes = cables(mix).w(count as f32 * (STRIP + GAP)).h(CABLES).no_shrink();
    let desk = row().id(id("mixer-desk")).w_full().no_shrink().scroll_x(id("mixer-strips")).child(col().no_shrink().child(line).child(ropes));
    card().child(heading("Buses")).child(desk)
}

fn mixes<'a>(ui: &mut Ui, settings: &mut AppSettings, mix: &mut Mix, state: &mut MixerUi, dirty: &mut bool) -> El<'a> {
    let mut all = saved(settings);
    let same = |v: &Value| Mix { on: mix.on, next_uid: mix.next_uid, ..Mix::read(&v["mix"]) } == *mix;
    let picked = all.iter().position(same);
    let (reset, back) = link(ui, id("mixer-reset"), "repeat", "Reset", true);
    let mut head = row().w_full().align_center().child(text("Saved mixes", bold(13.0, SOFT)).grow(1.0).margin(0.0, 0.0, 0.0, 6.0));
    let mut gone = None;
    if let Some(i) = picked {
        let (delete, clicked) = link(ui, id("mixer-forget"), "close", "Delete", true);
        head = head.child(delete);
        gone = clicked.then_some(i);
    }
    let add = id("mixer-save");
    if ui.clicked(add) {
        state.saving = !state.saving;
        state.name.clear();
    }
    let plus = row().id(add).size(36.0, 36.0).radius(18.0).center().no_shrink().bg(CHIP.lerp(Color::WHITE, 0.1 * hover(ui, add))).child(icon("plus", 17.0, Color::WHITE));
    let mut line = row().w_full().no_shrink().wrap().gap(8.0).margin(8.0, 0.0, 0.0, 0.0).child(plus);
    let mut chosen = None;
    for (i, one) in all.iter().enumerate() {
        let (me, on) = (id_at("mixer-mix", i), picked == Some(i));
        let name = one["name"].as_str().unwrap_or_default().to_string();
        line = line.child(chip(ui, me, text_raw(name, font(14.0, if on { Color::BLACK } else { Color::WHITE }).lines(1)), on));
        if ui.clicked(me) {
            chosen = Some(Mix::read(&one["mix"]));
        }
    }
    let mut part = card().child(head.child(reset)).child(line);
    if state.saving {
        let opts = TextFieldOpts { placeholder: "Name of the mix", max_len: 40, height: 44.0, radius: 16.0, clearable: true, ..TextFieldOpts::default() };
        let (field, _, entered) = text_field(ui, id("mixer-name"), &mut state.name, opts);
        let name = state.name.trim().to_string();
        let (save, clicked) = link(ui, id("mixer-keep"), "check", "Save", !name.is_empty());
        if (clicked || entered) && !name.is_empty() {
            all.push(json!({ "name": name, "mix": mix }));
            set_pref(settings, MIXES, json!(all));
            (state.saving, *dirty) = (false, true);
            ui.blur();
        }
        part = part.child(row().w_full().gap(8.0).align_center().margin(10.0, 0.0, 0.0, 0.0).child(div().grow(1.0).min_w(0.0).child(field)).child(save));
    }
    if let Some(i) = gone {
        all.remove(i);
        set_pref(settings, MIXES, json!(all));
        *dirty = true;
    }
    if back {
        chosen = Some(Mix::default());
    }
    if let Some(new) = chosen {
        let next_uid = mix.next_uid.max(new.next_uid);
        *mix = Mix { on: mix.on, next_uid, ..new };
        (state.bus, state.named, state.adding) = (mix.buses[0].id, None, false);
    }
    part
}

fn loudness<'a>(ui: &mut Ui, levels: &Arc<Levels>, control: &MixerControl) -> El<'a> {
    let (reset, back) = link(ui, id("mixer-loud-reset"), "repeat", "Reset", true);
    if back {
        control.restart();
        *ui.memory::<Arc<Levels>>(id("mixer-levels")) = Arc::default();
    }
    let names = [("Momentary", "LUFS"), ("Short term", "LUFS"), ("Integrated", "LUFS"), ("Loudness range", "LU"), ("True peak", "dBTP")];
    let mut line = row().w_full().no_shrink().px(6.0).justify_between();
    for ((name, unit), v) in names.into_iter().zip(levels.loud) {
        let value = row().gap(3.0).align_end().child(text_raw(lufs_words(v), bold(18.0, Color::WHITE))).child(text_raw(unit, font(10.0, SOFT)).margin(0.0, 0.0, 3.0, 0.0));
        line = line.child(col().gap(2.0).child(text(name, font(11.0, SOFT))).child(value));
    }
    let levels = levels.clone();
    let picture = paint(move |p: &mut Painter<'_>, r: Rect| {
        let y = |v: f32| r.y + 10.0 + (r.h - 20.0) * (1.0 - ((v + 36.0) / 30.0).clamp(0.0, 1.0));
        p.scene.fill(Rect::new(r.x + 10.0, y(-14.0), r.w - 20.0, 1.0), 0.0, STAGE_LINE);
        let last = (levels.history.len() - 1) as f32;
        let points: Vec<Point> = levels.history.iter().enumerate().filter(|(_, v)| **v > -150.0).map(|(i, v)| (r.x + 10.0 + i as f32 / last * (r.w - 20.0), y(*v))).collect();
        trace(p.scene, &points, 2.0, WHITE);
    });
    let stage = div().w_full().h(88.0).no_shrink().radius(18.0).bg(STAGE).stroke(1.0, STAGE_LINE).clip().child(picture.w_full().h_full());
    let head = row().w_full().align_center().child(text("Loudness", bold(13.0, SOFT)).grow(1.0).margin(0.0, 0.0, 0.0, 6.0)).child(reset);
    card().gap(10.0).child(head).child(line).child(stage)
}

fn dial<'a>(ui: &mut Ui, me: Id, k: &'static Knob, value: f32, accent: Color) -> (El<'a>, Option<f32>) {
    let turned = match grip(ui, me, k.share(value), 150.0, false) {
        Some(Turned::To(share)) => Some(k.at(share)),
        Some(Turned::Back) => Some(k.usual),
        None => None,
    };
    let now = turned.unwrap_or(value);
    let (share, zero) = (k.share(now), if k.min < 0.0 && k.max > 0.0 { k.share(0.0) } else { 0.0 });
    let lit = hover(ui, me).max(if ui.dragging(me) { 1.0 } else { 0.0 });
    let picture = paint(move |p: &mut Painter<'_>, r: Rect| {
        let (c, big) = ((r.x + r.w * 0.5, r.y + r.h * 0.5), r.w * 0.5 - 4.0);
        arc(p.scene, c, big, 135.0, 270.0, 4.0, Color::hex(0x3a3a3f));
        if (share - zero).abs() > 0.002 {
            arc(p.scene, c, big, 135.0 + 270.0 * zero.min(share), 270.0 * (share - zero).abs(), 4.0, accent);
        }
        let inner = big - 8.0;
        dot(p.scene, c, inner, Color::hex(0x2a2a2f).lerp(Color::WHITE, 0.08 * lit));
        let (sin, cos) = (135.0 + 270.0 * share).to_radians().sin_cos();
        p.scene.line((c.0 + cos * inner * 0.28, c.1 + sin * inner * 0.28), (c.0 + cos * inner * 0.78, c.1 + sin * inner * 0.78), 2.6, Color::WHITE);
    });
    let face = div().id(me).size(58.0, 58.0).no_shrink().child(picture.w_full().h_full());
    let name = col().w_full().h(28.0).no_shrink().justify_end().child(text(k.name, font(11.0, SOFT).line_height(1.2).align(Align::Center).lines(2)).w_full());
    let part = col().w(84.0).no_shrink().align_center().gap(5.0).child(name).child(face).child(text_raw(k.words(now), bold(12.0, Color::WHITE).lines(1)));
    (part, turned)
}

fn arrow<'a>(ui: &mut Ui, me: Id, up: bool, on: bool) -> El<'a> {
    let ink = if on { SOFT.lerp(Color::WHITE, hover(ui, me)) } else { FAINT.with_alpha(0.4) };
    let picture = paint(move |p: &mut Painter<'_>, r: Rect| {
        let (x, y, s) = (r.x + r.w * 0.5, r.y + r.h * 0.5, if up { -1.0 } else { 1.0 });
        trace(p.scene, &[(x - 5.0, y - 2.5 * s), (x, y + 2.5 * s), (x + 5.0, y - 2.5 * s)], 1.8, ink);
    });
    div().id(me).size(30.0, 30.0).no_shrink().child(picture.w_full().h_full())
}

type Answer = Arc<Mutex<Option<Tail>>>;

#[derive(Default)]
struct TailView {
    wanted: Vec<f32>,
    moved: f32,
    made: Vec<f32>,
    waiting: Option<Answer>,
    shown: Option<Arc<Tail>>,
    held: Option<(f32, usize)>,
}

fn tail_view<'a>(ui: &mut Ui, uid: u64, kind: &'static Kind, values: &mut [f32], accent: Color) -> El<'a> {
    let me = id_at("mixer-tail", uid as usize);
    let (time, holding, pointer, origin, area) = (ui.time(), ui.dragging(me), ui.input.pointer, ui.gesture_origin(me), ui.rect(me));
    let fade = kind.knob("Decay").or(kind.knob("Delay time"));
    let before = kind.knob("Pre-delay").or(kind.knob("Delay"));
    let seconds = move |values: &[f32], i: usize| values[i] * if kind.knobs[i].unit == "ms" { 0.001 } else { 1.0 };
    let view = ui.memory::<TailView>(sub(me, 1));
    if let (true, Some(r), Some((x, _)), Some(start), Some(shown)) = (holding, area, pointer, origin, &view.shown) {
        let near = |i: Option<usize>| i.map_or(f32::MAX, |i| (seconds(values, i) / shown.seconds * r.w - (start.0 - r.x)).abs());
        let first = if near(before) < near(fade) { before } else { fade };
        let (span, knob) = *view.held.get_or_insert((shown.seconds, first.unwrap_or(0)));
        let at = ((x - r.x) / r.w).clamp(0.0, 1.0) * span;
        values[knob] = kind.knobs[knob].fit(if kind.knobs[knob].unit == "ms" { at * 1000.0 } else { at });
    }
    if !holding {
        view.held = None;
    }
    if view.wanted != values {
        (view.wanted, view.moved) = (values.to_vec(), time);
    }
    let landed = view.waiting.as_ref().and_then(|w| w.try_lock().ok().and_then(|mut t| t.take()));
    if let Some(tail) = landed {
        (view.shown, view.waiting) = (Some(Arc::new(tail)), None);
    }
    if view.waiting.is_none() && view.made != view.wanted && (time - view.moved > 0.16 || view.shown.is_none()) {
        view.made = view.wanted.clone();
        let (answer, wanted) = (Answer::default(), view.wanted.clone());
        let span = view.held.map_or_else(|| tail::span(kind, &wanted), |h| h.0);
        view.waiting = Some(answer.clone());
        std::thread::spawn(move || {
            let made = tail::render(kind, &wanted, span);
            if let Ok(mut slot) = answer.lock() {
                *slot = Some(made);
            }
        });
    }
    let shown = view.shown.clone();
    let spots = [(before, false), (fade, true)].map(|(i, solid)| i.map(|i| (seconds(values, i).max(0.0), solid)));
    let picture = {
        let shown = shown.clone();
        paint(move |p: &mut Painter<'_>, r: Rect| {
            let (top, tall) = (r.y + 12.0, r.h - 24.0);
            let y = |db: f32| top + (db / -72.0).clamp(0.0, 1.0) * tall;
            for db in [-24.0, -48.0] {
                p.scene.fill(Rect::new(r.x, y(db), r.w, 1.0), 0.0, STAGE_LINE);
            }
            let Some(tail) = &shown else { return };
            let x = |i: usize| r.x + i as f32 / (POINTS - 1) as f32 * r.w;
            let step = r.w / (POINTS - 1) as f32;
            for (i, level) in tail.levels.iter().enumerate() {
                let from = y(level[0]);
                let fill = Fill::Linear { from: (0.0, top), to: (0.0, top + tall), start: accent.with_alpha(0.32), end: accent.with_alpha(0.02) };
                p.scene.fill(Rect::new(x(i) - step * 0.5, from, step, top + tall - from), 0.0, fill);
            }
            for (band, color, wide) in [(1, BASS, 1.5), (2, TREBLE, 1.5), (0, accent, 2.2)] {
                let points: Vec<Point> = tail.levels.iter().enumerate().map(|(i, l)| (x(i), y(l[band]))).collect();
                trace(p.scene, &points, wide, color);
            }
            for (at, solid) in spots.into_iter().flatten() {
                let x = (r.x + at / tail.seconds * r.w).clamp(r.x + 9.0, r.x + r.w - 9.0);
                p.scene.fill(Rect::new(x - 0.5, r.y, 1.0, r.h), 0.0, accent.with_alpha(0.45));
                dot(p.scene, (x, r.y + 11.0), 7.0, accent);
                dot(p.scene, (x, r.y + 11.0), if solid { 3.2 } else { 5.0 }, if solid { Color::BLACK } else { STAGE });
            }
        })
    };
    let words = |s: Option<f32>| match s {
        Some(s) if s < 1.0 => format!("{:.0} ms", s * 1000.0),
        Some(s) => format!("{s:.1} s"),
        None if shown.is_some() => tr_str("Very long").to_string(),
        None => "…".into(),
    };
    let mut labels = row().w_full().no_shrink().px(6.0).gap(16.0);
    for (name, color, band) in [("Fade time", accent, 0), ("Bass", BASS, 1), ("Treble", TREBLE, 2)] {
        let time = words(shown.as_ref().and_then(|t| t.decays[band]));
        labels = labels.child(row().gap(5.0).child(text(name, font(12.0, color))).child(text_raw(time, bold(12.0, Color::WHITE))));
    }
    let stage = div().id(me).w_full().h(140.0).no_shrink().radius(18.0).bg(STAGE).stroke(1.0, STAGE_LINE).clip().child(picture.w_full().h_full());
    col().w_full().no_shrink().gap(8.0).child(stage).child(labels)
}

enum Act {
    Remove,
    Move(isize),
}

fn slot_card<'a>(ui: &mut Ui, bus: &mut Bus, at: usize, accent: Color, control: &MixerControl) -> Option<(El<'a>, Option<Act>)> {
    let count = bus.slots.len();
    let slot = &mut bus.slots[at];
    let (kind, uid) = (slot.kind()?, slot.uid as usize);
    let (up, down, gone, switch) = (id_at("mixer-up", uid), id_at("mixer-down", uid), id_at("mixer-gone", uid), id_at("mixer-switch", uid));
    let act = if ui.clicked(gone) {
        Some(Act::Remove)
    } else if ui.clicked(up) && at > 0 {
        Some(Act::Move(-1))
    } else if ui.clicked(down) && at + 1 < count {
        Some(Act::Move(1))
    } else {
        None
    };
    if ui.clicked(switch) {
        slot.bypass = !slot.bypass;
    }
    let on = !slot.bypass;
    let lit = ui.flag(sub(switch, 2), on, 0.25);
    let badge = row().size(24.0, 24.0).radius(12.0).center().no_shrink().bg(CHIP.lerp(accent, lit)).child(text_raw(format!("{}", at + 1), bold(12.0, SOFT.lerp(Color::BLACK, lit))));
    let cross = row().id(gone).size(30.0, 30.0).radius(15.0).center().no_shrink().bg(Color::WHITE.with_alpha(0.1 * hover(ui, gone))).child(icon("close", 13.0, SOFT));
    let head = row()
        .w_full()
        .no_shrink()
        .gap(6.0)
        .align_center()
        .child(badge)
        .child(text(kind.name, bold(16.0, Color::WHITE).lines(1)).grow(1.0).min_w(0.0).margin(0.0, 0.0, 0.0, 4.0))
        .child(arrow(ui, up, true, at > 0))
        .child(arrow(ui, down, false, at + 1 < count))
        .child(cross)
        .child(row().id(switch).no_shrink().child(toggle_switch(ui, switch, on)));
    let mut body = col().w_full().no_shrink().gap(12.0).opacity(0.45 + 0.55 * lit);
    if kind.tail {
        body = body.child(tail_view(ui, slot.uid, kind, &mut slot.values, accent));
    }
    if let Some(floor) = kind.reduction {
        let db = if on { control.reading(slot.uid).clamp(floor, 0.0) } else { 0.0 };
        let bar = div().grow(1.0).h(8.0).radius(4.0).clip().bg(Color::hex(0x3a3a3f)).child(div().absolute(Some(0.0), Some(0.0), Some(0.0), None).w_pct(db / floor).radius(4.0).bg(accent));
        let value = row().w(64.0).no_shrink().justify_end().child(text_raw(format!("{db:.1} dB"), bold(12.0, Color::WHITE)));
        body = body.child(row().w_full().px(6.0).gap(10.0).align_center().child(text("Reduction", font(12.0, SOFT)).no_shrink()).child(bar).child(value));
    }
    if !kind.presets.is_empty() {
        let names: Vec<&'static str> = kind.presets.iter().map(|p| p.0).collect();
        let now = kind.presets.iter().position(|p| p.1.iter().zip(&slot.values).all(|(a, b)| (a - b).abs() < 1e-3));
        let (line, chosen) = chips(ui, &format!("mixer-preset-{uid}"), &names, now);
        if let Some(i) = chosen {
            slot.values = kind.presets[i].1.to_vec();
        }
        body = body.child(line);
    }
    let mut dials = row().w_full().no_shrink().wrap().gap(10.0).justify_center();
    for (i, k) in kind.knobs.iter().enumerate() {
        let me = id_pair("mixer-knob", uid, i);
        match k.scale {
            Scale::Switch => {
                let (line, flip) = switch_row(ui, me, k.name, slot.values[i] > 0.5, false);
                if flip {
                    slot.values[i] = 1.0 - slot.values[i];
                }
                body = body.child(line);
            }
            Scale::Pick(of) => {
                let name = format!("mixer-pick-{uid}-{i}");
                let now = slot.values[i] as usize;
                let (line, chosen) = if of.len() <= 3 { segments(ui, &name, of, now) } else { chips(ui, &name, of, Some(now)) };
                if let Some(v) = chosen {
                    slot.values[i] = v as f32;
                }
                body = body.child(col().w_full().no_shrink().gap(6.0).child(text(k.name, bold(12.0, SOFT)).margin(0.0, 0.0, 0.0, 6.0)).child(line));
            }
            _ => {
                let (part, turned) = dial(ui, me, k, slot.values[i], accent);
                if let Some(v) = turned {
                    slot.values[i] = v;
                }
                dials = dials.child(part);
            }
        }
    }
    Some((card().gap(12.0).child(head).child(body.child(dials)), act))
}

fn picker<'a>(ui: &mut Ui, mix: &mut Mix, state: &mut MixerUi, accent: Color) -> El<'a> {
    let mut part = card().gap(8.0);
    let mut group = "";
    for (i, kind) in KINDS.iter().enumerate() {
        if kind.group != group {
            group = kind.group;
            part = part.child(text(kind.group, bold(12.0, SOFT)).margin(6.0, 0.0, 0.0, 6.0));
        }
        let me = id_at("mixer-kind", i);
        if ui.clicked(me) {
            mix.add_slot(state.bus, kind);
            state.adding = false;
        }
        let words = col().grow(1.0).min_w(0.0).gap(2.0).child(text(kind.name, bold(14.0, Color::WHITE))).child(note(kind.about));
        let line = row().id(me).w_full().no_shrink().px(14.0).py(10.0).gap(12.0).radius(16.0).align_center().bg(ROW.lerp(Color::WHITE, 0.07 * hover(ui, me)));
        part = part.child(line.child(words).child(icon("plus", 16.0, accent)));
    }
    part
}

fn bus_settings<'a>(ui: &mut Ui, mix: &mut Mix, state: &mut MixerUi) -> El<'a> {
    let me = state.bus;
    let Some(bus) = mix.bus_mut(me) else { return col() };
    if state.named != Some(me) {
        (state.named, state.bus_name) = (Some(me), bus.name.clone());
    }
    let opts = TextFieldOpts { placeholder: "Name of the bus", max_len: 24, height: 44.0, radius: 16.0, clearable: true, ..TextFieldOpts::default() };
    let (field, ..) = text_field(ui, id("mixer-bus-name"), &mut state.bus_name, opts);
    if bus.name != state.bus_name.trim() {
        bus.name = state.bus_name.trim().to_string();
    }
    let (input, flip) = switch_row(ui, id("mixer-song"), "The song comes in here", bus.song_in, false);
    if flip {
        bus.song_in = !bus.song_in;
    }
    let names = FOCUSES.map(|f| f.1);
    let (focus, chosen) = chips(ui, "mixer-focus", &names, FOCUSES.iter().position(|f| f.0 == bus.focus));
    if let Some(i) = chosen {
        bus.focus = FOCUSES[i].0;
    }
    let mut hues = row().w_full().no_shrink().gap(10.0).px(6.0);
    for i in 0..HUES {
        let me = id_at("mixer-hue", i);
        if ui.clicked(me) {
            bus.color = i;
        }
        let ring = if bus.color == i { 1.0 } else { 0.25 * hover(ui, me) };
        hues = hues.child(row().id(me).size(28.0, 28.0).radius(14.0).center().no_shrink().stroke(2.0, Color::WHITE.with_alpha(ring)).child(div().size(18.0, 18.0).radius(9.0).bg(COLORS[i])));
    }
    let mut routes = panel();
    let others: Vec<(usize, String)> = [&mix.master].into_iter().chain(&mix.buses).filter(|b| b.id != me).map(|b| (b.id, name_of(b))).collect();
    let mut sends = Vec::new();
    for (to, name) in others {
        let level = mix.bus(me).map_or(0.0, |b| b.send(to));
        if level <= 0.0 && !mix.can_send(me, to) {
            continue;
        }
        let (line, moved) = slide(ui, knob(&format!("mixer-send-{to}"), "", percent(level), level, (0.0, 1.0), 0.01));
        let label = text_raw(format!("{} {name}", tr_str("To")), font(13.0, Color::WHITE)).margin(0.0, 0.0, -18.0, 0.0);
        routes = routes.child(col().w_full().child(label).child(line));
        sends.extend(moved.map(|v| (to, v)));
    }
    sends.into_iter().for_each(|(to, v)| mix.set_send(me, to, v));
    let (remove, gone) = link(ui, id("mixer-drop"), "close", "Remove this bus", mix.buses.len() > 1);
    if gone {
        mix.remove_bus(me);
        (state.bus, state.named) = (mix.buses[0].id, None);
    }
    let part = |name: &'static str, inside: El<'a>| col().w_full().no_shrink().child(heading(name)).child(inside);
    card()
        .gap(16.0)
        .child(part("Bus settings", field))
        .child(input)
        .child(part("Works on", focus))
        .child(part("Sends", routes))
        .child(part("Color", hues))
        .child(row().w_full().justify_end().child(remove))
}

pub(super) fn meters_card<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    let mut mix = mix_of(&shell.settings);
    let levels = Levels::follow(ui, shell.player.mixer(), mix.on && shell.playing());
    let (head, flip) = switch_row(ui, id("fx-mixer"), "Sound mixer", mix.on, false);
    if flip {
        mix.on = !mix.on;
        keep(&mut shell.settings, &mix);
        *dirty = true;
    }
    let (open, _) = link(ui, id("fx-mixer-open"), "arrowRight", "Open the mixer", true);
    let bars: Vec<(f32, Color)> = mix.all().map(|b| (levels.shown[b.id][0].max(levels.shown[b.id][1]), hue(b))).collect();
    let on = ui.flag(id("fx-mixer-lit"), mix.on, 0.3);
    let picture = paint(move |p: &mut Painter<'_>, r: Rect| {
        let (left, top, wide, tall) = (r.x + 20.0, r.y + 18.0, r.w - 40.0, r.h - 36.0);
        let lane = wide / bars.len() as f32;
        let bar = (lane * 0.42).min(26.0);
        for (i, (db, color)) in bars.iter().enumerate() {
            let x = left + lane * i as f32 + (lane - bar) * 0.5;
            let high = tall * ((db - FLOOR) / -FLOOR).clamp(0.07, 1.0);
            p.scene.fill(Rect::new(x, top, bar, tall), bar * 0.5, STAGE_LINE);
            p.scene.fill(Rect::new(x, top + tall - high, bar, high), bar * 0.5, color.with_alpha(0.35 + 0.55 * on));
        }
    });
    let count = mix.effects();
    let words = format!("{count} {}", tr_str(if count == 1 { "effect" } else { "effects" }));
    let stage = div().id(id("fx-mixer-picture")).w_full().h(150.0).no_shrink().radius(18.0).bg(STAGE).stroke(1.0, STAGE_LINE).clip().child(picture.w_full().h_full());
    let foot = row().w_full().no_shrink().align_center().justify_between().child(text_raw(words, font(13.0, SOFT)).margin(0.0, 0.0, 0.0, 6.0)).child(open);
    card().child(stage).child(head.margin(10.0, 0.0, 0.0, 0.0)).child(foot)
}

pub(super) fn render_mixer<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    ui.keep_moving();
    let before = mix_of(&shell.settings);
    let mut mix = before.clone();
    let mut state = std::mem::take(&mut shell.settings_ui.mixer);
    if mix.bus(state.bus).is_none() {
        state.bus = mix.buses[0].id;
    }
    let levels = Levels::follow(ui, shell.player.mixer(), mix.on && shell.playing());
    let back = back_button(ui, id("stage-back"), "Audio effects");
    let (switch, flip) = switch_row(ui, id("mixer-on"), "Turn on the mixer", mix.on, true);
    if flip {
        mix.on = !mix.on;
    }
    let kept = mixes(ui, &mut shell.settings, &mut mix, &mut state, dirty);
    let desk = console(ui, &mut mix, &levels, &mut state);
    let loud = loudness(ui, &levels, shell.player.mixer());

    let chosen = state.bus;
    let mut detail = col().w_full().no_shrink().gap(14.0);
    if let Some(bus) = mix.bus_mut(chosen) {
        let accent = hue(bus);
        let (add, clicked) = link(ui, id("mixer-effect"), "plus", "Add effect", bus.slots.len() < SLOTS);
        if clicked {
            state.adding = !state.adding;
        }
        let name = text_raw(name_of(bus), bold(20.0, Color::WHITE).lines(1)).grow(1.0).min_w(0.0);
        let head = row().w_full().no_shrink().px(6.0).gap(10.0).align_center().child(div().size(12.0, 12.0).radius(6.0).no_shrink().bg(accent)).child(name).child(add);
        detail = detail.child(head.margin(10.0, 0.0, 0.0, 0.0));
        let empty = bus.slots.is_empty();
        let mut slots = Vec::new();
        let mut act = None;
        for at in 0..bus.slots.len() {
            if let Some((part, wanted)) = slot_card(ui, bus, at, accent, shell.player.mixer()) {
                slots.push(part);
                act = wanted.map(|w| (at, w)).or(act);
            }
        }
        match act {
            Some((at, Act::Remove)) => drop(bus.slots.remove(at)),
            Some((at, Act::Move(by))) => bus.slots.swap(at, at.saturating_add_signed(by)),
            None => {}
        }
        let choices = state.adding.then(|| picker(ui, &mut mix, &mut state, accent));
        detail = detail.child_opt(choices).children(slots);
        if empty && !state.adding {
            detail = detail.child(panel().child(note("No effects on this bus yet. Add one and it plays in order, from top to bottom.")));
        }
        if chosen != MASTER {
            detail = detail.child(bus_settings(ui, &mut mix, &mut state));
        }
    }
    shell.settings_ui.mixer = state;
    if mix != before {
        keep(&mut shell.settings, &mix);
        *dirty = true;
    }
    let dim = 0.5 + 0.5 * ui.flag(id("mixer-lit"), mix.on, 0.3);
    let hint = fold(ui, id("mixer-hint"), mix.on, 40.0, note("Drag up or down on a fader or a knob. Double-click puts it back.").margin(0.0, 0.0, 0.0, 6.0));
    let body = col().w_full().no_shrink().gap(14.0).opacity(dim).child(kept).child(desk).child_opt(hint).child(loud).child(detail);
    col().w_full().child(back).child(page_title("Sound mixer")).child(card().p(10.0).child(switch)).child(body.margin(14.0, 0.0, 0.0, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faders_travel_both_ways_and_stick_at_zero() {
        for db in [-60.0, -24.0, -6.0, 0.0, 6.0, 12.0] {
            assert!((db_at(place(db)) - db).abs() < 0.01, "{db}");
        }
        assert_eq!((db_at(place(0.4)), place(0.0)), (0.0, 0.75));
        assert_eq!((db_words(-60.0), db_words(3.0), db_words(-3.0)), ("−∞".to_string(), "+3.0".to_string(), "−3.0".to_string()));
    }

    #[test]
    fn the_mix_is_kept_in_the_settings() {
        let mut s = AppSettings::default();
        assert_eq!(mix_of(&s), Mix::default());
        let mut mix = Mix { on: true, ..Mix::default() };
        mix.add_slot(0, &KINDS[0]);
        keep(&mut s, &mix);
        assert_eq!(mix_of(&s), mix);
    }
}
