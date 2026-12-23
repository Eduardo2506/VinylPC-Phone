use super::effect_pictures::{self as pictures, Beat, Face, STAGE, STAGE_LINE};
use super::settings::back_button;
use super::settings_prefs::{pref_bool, pref_f32, pref_str, set_pref};
use super::Shell;
use crate::audio::fx::{FxSettings, Orbit, Reverb};
use crate::audio::loudness::Loudness;
use crate::audio::spatial::Spatial;
use crate::audio::VolumeCurve;
use crate::gfx::Color;
use crate::i18n::tr_str;
use crate::theme::{bold, font};
use crate::ui::{col, div, icon, id, id_at, row, sub, text, text_raw, El, Id, Ui};
use crate::widgets::{hover, text_field, toggle_switch, TextFieldOpts};
use serde_json::{json, Value};
use vinyl_core::library::AppSettings;

const CARD: Color = Color::hex(0x1c1c1e);
pub(super) const ROW: Color = Color::hex(0x26262a);
pub(super) const CHIP: Color = Color::hex(0x29292e);
pub(super) const SOFT: Color = Color::hex(0x9a9aa0);
pub(super) const FAINT: Color = Color::hex(0x5c5c63);
const STAGE_H: f32 = 150.0;

const REVERB: &str = "reverb";
const ORBIT: &str = "orbit";
const LOUD: &str = "loudness";
const SPATIAL: &str = "spatial";
const CURVE: &str = "curve";
const PITCH: &str = "pitch";
const KEEP: &str = "keepPitch";
const STAGE_3D: &str = "stage";
const PARTS: [&str; 8] = [REVERB, ORBIT, LOUD, SPATIAL, CURVE, PITCH, KEEP, STAGE_3D];

struct Space {
    id: &'static str,
    name: &'static str,
    sound: Reverb,
}

const fn space(id: &'static str, name: &'static str, v: [f32; 7]) -> Space {
    let sound = Reverb { on: false, mix: v[0], room: v[1], damping: v[2], wet: v[3], dry: 1.0, width: v[4], delay_ms: v[5], low_cut: v[6] };
    Space { id, name, sound }
}

const SPACES: [Space; 8] = [
    space("room", "Room", [0.5, 0.55, 0.45, 0.6, 1.0, 12.0, 180.0]),
    space("studio", "Studio", [0.4, 0.3, 0.65, 0.45, 0.8, 5.0, 250.0]),
    space("bathroom", "Bathroom", [0.5, 0.42, 0.05, 0.7, 0.6, 2.0, 120.0]),
    space("plate", "Plate", [0.45, 0.65, 0.1, 0.55, 1.0, 0.0, 300.0]),
    space("hall", "Hall", [0.5, 0.78, 0.35, 0.6, 1.0, 25.0, 150.0]),
    space("cathedral", "Cathedral", [0.55, 0.95, 0.2, 0.7, 1.0, 40.0, 120.0]),
    space("stadium", "Stadium", [0.6, 0.9, 0.5, 0.65, 1.0, 60.0, 200.0]),
    space("dream", "Dreamy", [0.7, 0.93, 0.6, 0.85, 1.0, 30.0, 300.0]),
];

const ORBITS: [(&str, [f32; 3]); 3] = [("Relaxed", [0.08, 0.45, 0.2]), ("Balanced", [0.15, 0.85, 0.4]), ("Extreme", [0.5, 1.0, 0.85])];
const LOUDS: [(&str, [f32; 2]); 4] = [("Gentle", [2.0, 0.15]), ("Punchy", [4.0, 0.3]), ("Night mode", [3.0, 0.85]), ("Max", [9.0, 0.5])];
const CROSSES: [(&str, [f32; 2]); 3] = [("Slight", [700.0, 4.5]), ("Natural", [700.0, 6.0]), ("Strong", [650.0, 9.5])];
const BENDS: [(&str, f32); 3] = [("Gentle", 1.6), ("Exponential", 2.2), ("Steep", 3.2)];
const SPEEDS: [(&str, f32, bool); 8] = [
    ("Normal", 1.0, true),
    ("Slowed", 0.85, false),
    ("Slowed + reverb", 0.85, false),
    ("Nightcore", 1.25, false),
    ("0.75×", 0.75, true),
    ("1.25×", 1.25, true),
    ("1.5×", 1.5, true),
    ("2×", 2.0, true),
];

#[derive(Default)]
pub(crate) struct EffectsUi {
    name: String,
    adding: bool,
    editing: bool,
}

fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn reverb_of(settings: &AppSettings) -> (Reverb, &str) {
    let picked = pref_str(settings, &["audioLab", REVERB, "space"], "room");
    let usual = SPACES.iter().find(|s| s.id == picked).unwrap_or(&SPACES[0]).sound;
    let of = |key: &str, usual: f32| pref_f32(settings, &["audioLab", REVERB, key], usual);
    let sound = Reverb {
        on: pref_bool(settings, &["audioLab", REVERB, "on"], false),
        mix: of("mix", usual.mix),
        room: of("room", usual.room),
        damping: of("damping", usual.damping),
        wet: of("wet", usual.wet),
        dry: of("dry", usual.dry),
        width: of("width", usual.width),
        delay_ms: of("delay", usual.delay_ms),
        low_cut: of("lowCut", usual.low_cut),
    };
    (sound, picked)
}

pub(crate) fn build_fx(settings: &AppSettings) -> FxSettings {
    let of = |group: &str, key: &str, usual: f32| pref_f32(settings, &["audioLab", group, key], usual);
    let is = |group: &str, key: &str| pref_bool(settings, &["audioLab", group, key], false);
    let (orbit, loud, spatial) = (Orbit::default(), Loudness::default(), Spatial::default());
    FxSettings {
        reverb: reverb_of(settings).0,
        orbit: Orbit { on: is(ORBIT, "on"), speed: of(ORBIT, "speed", orbit.speed), depth: of(ORBIT, "depth", orbit.depth), echo: of(ORBIT, "echo", orbit.echo) },
        loudness: Loudness { on: is(LOUD, "on"), boost: of(LOUD, "boost", loud.boost), press: of(LOUD, "press", loud.press) },
        spatial: Spatial {
            on: is(SPATIAL, "on"),
            speakers: is(SPATIAL, "speakers"),
            cutoff: of(SPATIAL, "cutoff", spatial.cutoff),
            feed: of(SPATIAL, "feed", spatial.feed),
            angle: of(SPATIAL, "angle", spatial.angle),
            amount: of(SPATIAL, "amount", spatial.amount),
            mono: is(SPATIAL, "mono"),
        },
        semitones: pref_f32(settings, &["audioLab", PITCH], 0.0).clamp(-12.0, 12.0),
        keep_pitch: keeps_pitch(settings),
    }
}

pub(crate) fn keeps_pitch(settings: &AppSettings) -> bool {
    pref_bool(settings, &["audioLab", KEEP], true)
}

pub(crate) fn build_curve(settings: &AppSettings) -> VolumeCurve {
    let usual = VolumeCurve::default();
    VolumeCurve {
        on: pref_bool(settings, &["audioLab", CURVE, "on"], false),
        bend: pref_f32(settings, &["audioLab", CURVE, "bend"], usual.bend),
        limit: pref_f32(settings, &["audioLab", CURVE, "limit"], usual.limit),
    }
}

fn speed_of(settings: &AppSettings) -> f32 {
    pref_f32(settings, &["playback", "speed"], 1.0).clamp(0.5, 2.0)
}

pub(super) fn active(settings: &AppSettings) -> Vec<(&'static str, &'static str)> {
    let fx = build_fx(settings);
    let moved = !same(speed_of(settings), 1.0) || (fx.keep_pitch && fx.semitones != 0.0);
    let all = [
        (super::stage::room_of(settings).on, "face-stage", "3D"),
        (super::mixer::mix_of(settings).on, "face-mixer", "Mixer"),
        (fx.reverb.on, "face-reverb", "Reverb"),
        (fx.loudness.on, "face-loud", "Loudness"),
        (settings.normalize_volume, "face-norm", "Normalization"),
        (fx.spatial.on, "face-spatial", "Spatial"),
        (fx.orbit.on, "face-orbit", "8D audio"),
        (fx.spatial.mono, "face-mono", "Mono"),
        (moved, "face-speed", "Speed"),
        (build_curve(settings).on, "face-volume", "Volume"),
    ];
    all.into_iter().filter(|(on, ..)| *on).map(|(_, key, name)| (key, name)).collect()
}

pub(super) fn percent(value: f32) -> String {
    format!("{}%", (value * 100.0).round() as i32)
}

struct Page<'s> {
    settings: &'s mut AppSettings,
    changed: bool,
    beat: Beat,
}

impl Page<'_> {
    fn set(&mut self, part: &str, key: &str, value: impl Into<Value>) {
        set_pref(self.settings, &["audioLab", part, key], value.into());
        self.changed = true;
    }

    fn put(&mut self, part: &str, value: impl Into<Value>) {
        set_pref(self.settings, &["audioLab", part], value.into());
        self.changed = true;
    }

    fn speed(&mut self, speed: f32) {
        let speed = (speed.clamp(0.5, 2.0) * 100.0).round() / 100.0;
        set_pref(self.settings, &["playback", "speed"], json!(speed));
        self.changed = true;
    }

    fn own_reverb(&mut self, sound: Reverb) {
        let kept = json!({
            "on": sound.on, "space": "custom", "mix": sound.mix, "room": sound.room, "damping": sound.damping, "wet": sound.wet,
            "dry": sound.dry, "width": sound.width, "delay": sound.delay_ms, "lowCut": sound.low_cut,
        });
        self.put(REVERB, kept);
    }
}

pub(super) fn card<'a>() -> El<'a> {
    col().w_full().no_shrink().radius(26.0).bg(CARD).p(14.0)
}

fn stage<'a>(picture: El<'a>) -> El<'a> {
    div().w_full().h(STAGE_H).no_shrink().radius(18.0).bg(STAGE).stroke(1.0, STAGE_LINE).clip().child(picture.w_full().h_full())
}

pub(super) fn panel<'a>() -> El<'a> {
    col().w_full().no_shrink().radius(18.0).bg(ROW).px(16.0).py(14.0).gap(12.0)
}

pub(super) fn note<'a>(words: &'static str) -> El<'a> {
    text(words, font(12.0, SOFT).line_height(1.33))
}

fn small_title<'a>(words: &'static str) -> El<'a> {
    text(words, font(11.0, SOFT).tracking(0.12)).margin(6.0, 0.0, 0.0, 0.0)
}

pub(super) fn switch_row<'a>(ui: &mut Ui, me: Id, title: &'static str, on: bool, dot: bool) -> (El<'a>, bool) {
    let mark = Color::hex(0xd9d9de).lerp(Color::WHITE, if on { 1.0 } else { 0.0 });
    let line = row()
        .id(me)
        .w_full()
        .no_shrink()
        .px(6.0)
        .py(8.0)
        .gap(12.0)
        .align_center()
        .child_if(dot, || div().size(20.0, 20.0).radius(10.0).no_shrink().bg(mark))
        .child(text(title, font(15.0, Color::WHITE)).grow(1.0).min_w(0.0))
        .child(toggle_switch(ui, me, on));
    (line, ui.clicked(me))
}

pub(super) struct Knob {
    me: Id,
    label: &'static str,
    value: String,
    at: f32,
    range: (f32, f32),
    step: f32,
    on: bool,
}

pub(super) fn knob(name: &str, label: &'static str, value: String, at: f32, range: (f32, f32), step: f32) -> Knob {
    Knob { me: id(name), label, value, at, range, step, on: true }
}

pub(super) fn slide<'a>(ui: &mut Ui, k: Knob) -> (El<'a>, Option<f32>) {
    let (min, max) = k.range;
    let mut moved = None;
    if k.on && (ui.dragging(k.me) || ui.clicked(k.me)) {
        if let (Some(r), Some((x, _))) = (ui.rect(k.me), ui.input.pointer) {
            let raw = min + ((x - r.x) / r.w.max(1.0)).clamp(0.0, 1.0) * (max - min);
            let value = if k.step > 0.0 { (raw / k.step).round() * k.step } else { raw }.clamp(min, max);
            moved = ((value - k.at).abs() > 1e-4).then_some(value);
        }
    }
    let share = ((moved.unwrap_or(k.at) - min) / (max - min)).clamp(0.0, 1.0);
    let lit = if k.on { hover(ui, k.me) } else { 0.0 };
    let (ink, fill) = if k.on { (Color::WHITE, Color::WHITE) } else { (FAINT, Color::hex(0x8a8a90)) };
    let thick = 7.0 + 2.0 * lit;
    let track = div()
        .w_full()
        .h(thick)
        .radius(thick * 0.5)
        .bg(Color::WHITE.with_alpha(0.2))
        .clip()
        .child(div().absolute(Some(0.0), None, Some(0.0), Some(0.0)).w_pct(share).radius(thick * 0.5).bg(fill));
    let bar = row().id(k.me).w_full().h(22.0).align_center().child(track);
    let head = row().w_full().justify_between().gap(12.0).child(text(k.label, font(13.0, ink)).min_w(0.0)).child(text_raw(k.value, font(13.0, ink)).no_shrink());
    (col().w_full().gap(4.0).child(head).child(bar), moved)
}

pub(super) fn chip<'a>(ui: &mut Ui, me: Id, words: El<'a>, on: bool) -> El<'a> {
    let lit = hover(ui, me);
    let back = if on { Color::WHITE } else { CHIP.lerp(Color::WHITE, 0.08 * lit) };
    row().id(me).h(36.0).px(16.0).radius(18.0).no_shrink().align_center().bg(back).child(words)
}

pub(super) fn chips<'a>(ui: &mut Ui, name: &str, labels: &[&'static str], picked: Option<usize>) -> (El<'a>, Option<usize>) {
    let mut line = row().w_full().no_shrink().wrap().gap(8.0);
    let mut chosen = None;
    for (i, label) in labels.iter().enumerate() {
        let me = id_at(name, i);
        if ui.clicked(me) {
            chosen = Some(i);
        }
        let on = picked == Some(i);
        line = line.child(chip(ui, me, text(*label, font(14.0, if on { Color::BLACK } else { Color::WHITE })), on));
    }
    (line, chosen)
}

pub(super) fn segments<'a>(ui: &mut Ui, name: &str, labels: &[&'static str], picked: usize) -> (El<'a>, Option<usize>) {
    let count = labels.len() as f32;
    let at = ui.anim(id(name), picked as f32, 0.32, crate::ui::Curve::Ios);
    let mut chosen = None;
    let mut line = row().w_full().h_full();
    for (i, label) in labels.iter().enumerate() {
        let me = id_at(name, i);
        if ui.clicked(me) {
            chosen = Some(i);
        }
        let near = (1.0 - (at - i as f32).abs()).clamp(0.0, 1.0);
        let ink = Color::WHITE.lerp(Color::BLACK, near);
        line = line.child(row().id(me).grow(1.0).w(0.0).min_w(0.0).h_full().center().child(text(*label, font(14.0, ink).lines(1))));
    }
    let pill = row().absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).child(div().w_pct(at / count).h_full().no_shrink()).child(div().w_pct(1.0 / count).h_full().no_shrink().radius(19.0).bg(Color::WHITE));
    let track = div().w_full().h_full().child(pill).child(line);
    (div().w_full().h(46.0).no_shrink().radius(23.0).bg(CARD).stroke(1.0, STAGE_LINE).p(4.0).child(track), chosen)
}

pub(super) fn link<'a>(ui: &mut Ui, me: Id, glyph: &'static str, words: &'static str, on: bool) -> (El<'a>, bool) {
    let lit = if on { hover(ui, me) } else { 0.0 };
    let ink = if on { Color::WHITE.with_alpha(0.8 + 0.2 * lit) } else { FAINT };
    let line = row().id(me).gap(6.0).px(8.0).py(4.0).align_center().no_shrink().child(icon(glyph, 15.0, ink)).child(text(words, font(14.0, ink)));
    (line, on && ui.clicked(me))
}

pub(super) fn fold<'a>(ui: &mut Ui, me: Id, open: bool, guess: f32, inside: El<'a>) -> Option<El<'a>> {
    let share = ui.flag(sub(me, 40), open, 0.34);
    if share <= 0.001 {
        return None;
    }
    let inside = inside.sensor(sub(me, 41)).no_shrink();
    if share >= 0.999 {
        return Some(inside);
    }
    let tall = ui.rect(sub(me, 41)).map_or(guess, |r| r.h);
    Some(col().w_full().h(tall * share).no_shrink().clip().opacity(share).child(inside))
}

pub(super) fn options<'a>() -> El<'a> {
    col().w_full().gap(10.0).pad(10.0, 0.0, 0.0, 0.0)
}

fn stage_card<'a>(page: &mut Page<'_>, ui: &mut Ui) -> El<'a> {
    let room = super::stage::room_of(page.settings);
    let on = room.on;
    let (head, flip) = switch_row(ui, id("fx-stage"), "3D simulation", on, false);
    if flip {
        page.set(STAGE_3D, "on", !on);
    }
    let (open, _) = link(ui, id("fx-stage-open"), "arrowRight", "Open the room", true);
    let picture = super::stage::small_picture(ui, room, page.beat).id(id("fx-stage-picture"));
    card().child(stage(picture)).child(head.margin(10.0, 0.0, 0.0, 0.0)).child(row().w_full().no_shrink().justify_end().child(open))
}

fn reverb_card<'a>(page: &mut Page<'_>, ui: &mut Ui) -> El<'a> {
    let (now, picked) = reverb_of(page.settings);
    let picked = SPACES.iter().position(|s| s.id == picked);
    let (head, flip) = switch_row(ui, id("fx-reverb"), "Reverb", now.on, false);
    let mut names: Vec<&'static str> = SPACES.iter().map(|s| s.name).collect();
    if picked.is_none() {
        names.push("Custom");
    }
    let (line, chosen) = chips(ui, "fx-space", &names, picked.or(Some(SPACES.len())));
    let share = |name: &str, label: &'static str, at: f32| knob(name, label, percent(at), at, (0.0, 1.0), 0.01);
    let (mix, a) = slide(ui, share("fx-mix", "Mix", now.mix));
    let (room, b) = slide(ui, share("fx-room", "Room size", now.room));
    let (damping, c) = slide(ui, share("fx-damping", "Damping", now.damping));
    let (wet, d) = slide(ui, share("fx-wet", "Wet", now.wet));
    let (dry, e) = slide(ui, share("fx-dry", "Dry", now.dry));
    let (width, f) = slide(ui, share("fx-width", "Width", now.width));
    let (delay, g) = slide(ui, knob("fx-delay", "Pre-delay", format!("{:.0} ms", now.delay_ms), now.delay_ms, (0.0, 120.0), 1.0));
    let low = now.low_cut.max(20.0);
    let (cut, h) = slide(ui, knob("fx-low-cut", "Low cut", format!("{low:.0} Hz"), low.log10(), (20f32.log10(), 3.0), 0.0));
    let moves = [a, b, c, d, e, f, g, h.map(|v| 10f32.powf(v).round())];
    if flip {
        page.set(REVERB, "on", !now.on);
    } else if let Some(one) = chosen.and_then(|i| SPACES.get(i)) {
        page.put(REVERB, json!({ "on": now.on, "space": one.id }));
    } else if moves.iter().any(Option::is_some) {
        page.own_reverb(Reverb {
            on: now.on,
            mix: a.unwrap_or(now.mix),
            room: b.unwrap_or(now.room),
            damping: c.unwrap_or(now.damping),
            wet: d.unwrap_or(now.wet),
            dry: e.unwrap_or(now.dry),
            width: f.unwrap_or(now.width),
            delay_ms: g.unwrap_or(now.delay_ms),
            low_cut: moves[7].unwrap_or(low),
        });
    }
    let sliders = panel().child(mix).child(room).child(damping).child(wet).child(small_title("FINE TUNE")).child(dry).child(width).child(delay).child(cut);
    let inside = options().child(line).child(sliders);
    card().child(stage(pictures::reverb(ui, &now, page.beat))).child(head.margin(10.0, 0.0, 0.0, 0.0)).child_opt(fold(ui, id("fx-reverb"), now.on, 560.0, inside))
}

fn orbit_card<'a>(page: &mut Page<'_>, ui: &mut Ui) -> El<'a> {
    let now = build_fx(page.settings).orbit;
    let me = id("fx-orbit");
    let again = id("fx-orbit-again");
    let lit = hover(ui, again);
    let words = col().grow(1.0).min_w(0.0).gap(3.0).child(text("8D audio", font(17.0, Color::WHITE))).child(note("Surround sound that turns around you"));
    let reset = row().id(again).size(44.0, 44.0).radius(22.0).center().no_shrink().bg(Color::WHITE.with_alpha(0.08 * lit)).child(icon("update", 19.0, SOFT));
    let switch = row().id(me).no_shrink().child(toggle_switch(ui, me, now.on));
    let head = row().w_full().no_shrink().gap(8.0).px(2.0).align_center().child(words).child(reset).child(switch);
    let picked = ORBITS.iter().position(|(_, v)| now.on && same(v[0], now.speed) && same(v[1], now.depth) && same(v[2], now.echo));
    let (line, chosen) = chips(ui, "fx-orbit-set", &ORBITS.map(|o| o.0), picked);
    let size = if now.echo < 0.4 { "Small" } else if now.echo < 0.75 { "Medium" } else { "Large" };
    let turn = format!("{:.2} Hz (~{:.1} {})", now.speed, 1.0 / now.speed.max(0.01), tr_str("s/turn"));
    let with = |k: Knob| Knob { on: now.on, ..k };
    let (speed, a) = slide(ui, with(knob("fx-orbit-speed", "Rotation speed", turn, now.speed, (0.05, 0.5), 0.01)));
    let (depth, b) = slide(ui, with(knob("fx-orbit-depth", "Spatial depth", percent(now.depth), now.depth, (0.0, 1.0), 0.01)));
    let (echo, c) = slide(ui, with(knob("fx-orbit-echo", "Room reverb", format!("{} · {}", percent(now.echo), tr_str(size)), now.echo, (0.0, 1.0), 0.01)));
    if ui.clicked(me) {
        page.set(ORBIT, "on", !now.on);
    } else if ui.clicked(again) {
        page.put(ORBIT, json!({}));
    } else if let Some((_, v)) = chosen.map(|i| ORBITS[i]) {
        page.put(ORBIT, json!({ "on": true, "speed": v[0], "depth": v[1], "echo": v[2] }));
    }
    for (key, value) in [("speed", a), ("depth", b), ("echo", c)] {
        if let Some(value) = value {
            page.set(ORBIT, key, value);
        }
    }
    let picture = pictures::orbit(ui, &now, page.beat).w_full().h(STAGE_H).no_shrink().margin(12.0, 0.0, 12.0, 0.0);
    card().child(head).child(picture).child(line).child(panel().margin(10.0, 0.0, 0.0, 0.0).child(speed).child(depth).child(echo))
}

fn loudness_card<'a>(page: &mut Page<'_>, ui: &mut Ui, pressed_db: f32) -> El<'a> {
    let now = build_fx(page.settings).loudness;
    let (head, flip) = switch_row(ui, id("fx-loud"), "Loudness", now.on, false);
    let picked = LOUDS.iter().position(|(_, v)| same(v[0], now.boost) && same(v[1], now.press));
    let (line, chosen) = chips(ui, "fx-loud-set", &LOUDS.map(|l| l.0), picked);
    let (boost, a) = slide(ui, knob("fx-boost", "Boost", format!("+{:.1} dB", now.boost), now.boost, (0.0, 12.0), 0.5));
    let (press, b) = slide(ui, knob("fx-press", "Compression", percent(now.press), now.press, (0.0, 1.0), 0.01));
    if flip {
        page.set(LOUD, "on", !now.on);
    }
    if let Some((_, v)) = chosen.map(|i| LOUDS[i]) {
        page.put(LOUD, json!({ "on": now.on, "boost": v[0], "press": v[1] }));
    }
    for (key, value) in [("boost", a), ("press", b)] {
        if let Some(value) = value {
            page.set(LOUD, key, value);
        }
    }
    let even = page.settings.normalize_volume;
    let (norm, flip) = switch_row(ui, id("fx-norm"), "Audio normalization", even, false);
    if flip {
        page.settings.normalize_volume = !even;
        page.changed = true;
    }
    let sliders = panel().child(boost).child(press).child(note("Compression lifts the quiet parts up toward the loud ones."));
    let inside = options().child(line).child(sliders);
    card()
        .child(stage(pictures::loudness(ui, &now, page.beat, pressed_db)))
        .child(head.margin(10.0, 0.0, 0.0, 0.0))
        .child_opt(fold(ui, id("fx-loud"), now.on, 220.0, inside))
        .child(norm.margin(6.0, 0.0, 0.0, 0.0))
}

fn spatial_card<'a>(page: &mut Page<'_>, ui: &mut Ui) -> El<'a> {
    let now = build_fx(page.settings).spatial;
    let (head, flip) = switch_row(ui, id("fx-spatial"), "Spatial audio", now.on, false);
    let (modes, mode) = segments(ui, "fx-spatial-mode", &["Crossfeed", "Virtual speakers"], usize::from(now.speakers));
    let mut changes: Vec<(&str, Value)> = Vec::new();
    if flip {
        changes.push(("on", json!(!now.on)));
    }
    if let Some(mode) = mode {
        changes.push(("speakers", json!(mode == 1)));
    }
    let (amount, moved) = slide(ui, knob("fx-spatial-amount", "Amount", percent(now.amount), now.amount, (0.0, 1.0), 0.01));
    if let Some(v) = moved {
        changes.push(("amount", json!(v)));
    }
    let mut inside = options().child(modes);
    if now.speakers {
        let (angle, moved) = slide(ui, knob("fx-angle", "Speaker angle", format!("±{:.0}°", now.angle), now.angle, (10.0, 90.0), 1.0));
        if let Some(v) = moved {
            changes.push(("angle", json!(v)));
        }
        inside = inside.child(panel().child(angle).child(amount).child(note("Two virtual speakers in front of you, heard by both ears as in a room.")));
    } else {
        let picked = CROSSES.iter().position(|(_, v)| same(v[0], now.cutoff) && same(v[1], now.feed));
        let (line, chosen) = chips(ui, "fx-cross-set", &CROSSES.map(|c| c.0), picked);
        if let Some((_, v)) = chosen.map(|i| CROSSES[i]) {
            changes.extend([("cutoff", json!(v[0])), ("feed", json!(v[1]))]);
        }
        let (cutoff, a) = slide(ui, knob("fx-cutoff", "Head shadow", format!("{:.0} Hz", now.cutoff), now.cutoff, (300.0, 1500.0), 10.0));
        let (feed, b) = slide(ui, knob("fx-feed", "Crossfeed", format!("−{:.1} dB", now.feed), 16.0 - now.feed, (1.0, 15.0), 0.5));
        if let Some(v) = a {
            changes.push(("cutoff", json!(v)));
        }
        if let Some(v) = b {
            changes.push(("feed", json!(16.0 - v)));
        }
        inside = inside.child(line).child(panel().child(cutoff).child(feed).child(amount));
    }
    for (key, value) in changes {
        page.set(SPATIAL, key, value);
    }
    let taken = super::stage::room_of(page.settings).on && now.on;
    card().child(stage(pictures::spatial(ui, &now, page.beat))).child(head.margin(10.0, 0.0, 0.0, 0.0)).child_opt(fold(ui, id("fx-spatial"), now.on, 290.0, inside)).child_if(taken, || note("The 3D simulation is on, so it places the sound instead.").margin(10.0, 0.0, 0.0, 6.0))
}

fn mono_card<'a>(page: &mut Page<'_>, ui: &mut Ui) -> El<'a> {
    let on = build_fx(page.settings).spatial.mono;
    let (line, flip) = switch_row(ui, id("fx-mono"), "Mono audio", on, true);
    if flip {
        page.set(SPATIAL, "mono", !on);
    }
    card().p(10.0).child(line)
}

fn step_button<'a>(ui: &mut Ui, name: &str, glyph: &'static str) -> (El<'a>, bool) {
    let me = id(name);
    let lit = hover(ui, me);
    (row().id(me).size(34.0, 34.0).radius(17.0).center().no_shrink().bg(ROW.lerp(Color::WHITE, 0.1 * lit)).child(text_raw(glyph, bold(16.0, Color::WHITE))), ui.clicked(me))
}

fn speed_card<'a>(page: &mut Page<'_>, ui: &mut Ui) -> El<'a> {
    let fx = build_fx(page.settings);
    let speed = speed_of(page.settings);
    let (less, down) = step_button(ui, "fx-slower", "−");
    let (more, up) = step_button(ui, "fx-faster", "+");
    if down || up {
        page.speed(speed + if up { 0.05 } else { -0.05 });
    }
    let line = if fx.keep_pitch { "Pitch stays where it is" } else { "Pitch follows the speed, like a record" };
    let words = col().grow(1.0).min_w(0.0).gap(3.0).child(text("Playback speed", font(15.0, Color::WHITE))).child(text(line, font(12.0, SOFT)));
    let shown = text_raw(format!("{speed:.2}×"), bold(17.0, Color::WHITE)).no_shrink();
    let head = row().w_full().no_shrink().px(6.0).py(6.0).gap(10.0).align_center().margin(10.0, 0.0, 0.0, 0.0).child(words).child(less).child(shown).child(more);

    let picked = if same(speed, 0.85) && !fx.keep_pitch {
        Some(if fx.reverb.on { 2 } else { 1 })
    } else {
        SPEEDS.iter().enumerate().position(|(i, (_, s, keep))| i != 2 && same(*s, speed) && *keep == fx.keep_pitch && (!keep || fx.semitones == 0.0))
    };
    let (line, chosen) = chips(ui, "fx-speed-set", &SPEEDS.map(|s| s.0), picked);
    if let Some(i) = chosen {
        page.speed(SPEEDS[i].1);
        page.put(KEEP, SPEEDS[i].2);
        page.put(PITCH, 0.0);
        if i == 2 {
            page.put(REVERB, json!({ "on": true, "space": "hall" }));
        } else if i == 1 && fx.reverb.on {
            page.set(REVERB, "on", false);
        }
    }
    let (rate, a) = slide(ui, knob("fx-rate", "Speed", format!("{speed:.2}×"), speed.log10(), (0.5f32.log10(), 2f32.log10()), 0.0));
    let (keep, flip) = switch_row(ui, id("fx-keep"), "Preserve pitch", fx.keep_pitch, false);
    let tone = format!("{:+} {}", fx.semitones, tr_str("semitones"));
    let (pitch, b) = slide(ui, knob("fx-pitch", "Pitch", if fx.semitones == 0.0 { tone.replace('+', "") } else { tone }, fx.semitones, (-12.0, 12.0), 1.0));
    if let Some(v) = a {
        page.speed(10f32.powf(v));
    }
    if flip {
        page.put(KEEP, !fx.keep_pitch);
    }
    if let Some(v) = b {
        page.put(PITCH, v);
    }
    let usual = same(speed, 1.0) && fx.keep_pitch && fx.semitones == 0.0;
    let (reset, again) = link(ui, id("fx-speed-again"), "update", "Reset", !usual);
    if again {
        page.speed(1.0);
        page.put(KEEP, true);
        page.put(PITCH, 0.0);
    }
    let sliders = panel().child(rate).child(keep).child_opt(fold(ui, id("fx-keep"), fx.keep_pitch, 46.0, pitch));
    let ratio = if fx.keep_pitch { 2f32.powf(fx.semitones / 12.0) } else { speed };
    card()
        .child(stage(pictures::speed(ui, speed, ratio, page.beat)))
        .child(head)
        .child(options().no_shrink().child(line).child(sliders))
        .child(row().w_full().no_shrink().justify_end().margin(8.0, 0.0, 0.0, 0.0).child(reset))
}

fn volume_card<'a>(page: &mut Page<'_>, ui: &mut Ui, level: f32) -> El<'a> {
    let now = build_curve(page.settings);
    let (head, flip) = switch_row(ui, id("fx-curve"), "Exponential volume", now.on, false);
    let picked = BENDS.iter().position(|(_, bend)| same(*bend, now.bend));
    let (line, chosen) = chips(ui, "fx-curve-set", &BENDS.map(|b| b.0), picked);
    let (bend, a) = slide(ui, knob("fx-bend", "Curve", format!("x^{:.1}", now.bend), now.bend, (1.0, 4.0), 0.1));
    let (limit, b) = slide(ui, knob("fx-limit", "Volume limit", percent(now.limit), now.limit, (0.2, 1.0), 0.01));
    if flip {
        page.set(CURVE, "on", !now.on);
    }
    if let Some(v) = chosen.map(|i| BENDS[i].1).or(a) {
        page.set(CURVE, "bend", v);
    }
    if let Some(v) = b {
        page.set(CURVE, "limit", v);
    }
    let sliders = panel().child(bend).child(limit).child(note("Gives you finer control when the volume is low. The limit caps how loud Vinyl ever plays."));
    let inside = options().child(line).child(sliders);
    card().child(stage(pictures::volume(ui, &now, level, page.beat))).child(head.margin(10.0, 0.0, 0.0, 0.0)).child_opt(fold(ui, id("fx-curve"), now.on, 230.0, inside))
}

fn sound_now(settings: &AppSettings) -> Value {
    let lab = &settings.prefs["audioLab"];
    let mut kept = json!({ "speed": speed_of(settings) });
    for part in PARTS {
        if let Some(value) = lab.get(part).filter(|v| !v.is_null()) {
            kept[part] = value.clone();
        }
    }
    kept
}

fn use_sound(settings: &mut AppSettings, sound: &Value) {
    for part in PARTS {
        set_pref(settings, &["audioLab", part], sound.get(part).cloned().unwrap_or(Value::Null));
    }
    set_pref(settings, &["playback", "speed"], sound.get("speed").cloned().unwrap_or(json!(1.0)));
}

fn saved(settings: &AppSettings) -> Vec<Value> {
    settings.prefs.pointer("/audioLab/fxPresets").and_then(Value::as_array).cloned().unwrap_or_default()
}

fn keep_saved(settings: &mut AppSettings, all: Vec<Value>, picked: Option<u64>) {
    set_pref(settings, &["audioLab", "fxPresets"], Value::Array(all));
    set_pref(settings, &["audioLab", "fxPreset"], json!(picked));
}

fn picked_preset(settings: &AppSettings) -> Option<u64> {
    settings.prefs.pointer("/audioLab/fxPreset").and_then(Value::as_u64)
}

pub(super) fn follow_changes(settings: &mut AppSettings) {
    let Some(picked) = picked_preset(settings) else { return };
    let (mut all, sound) = (saved(settings), sound_now(settings));
    if let Some(one) = all.iter_mut().find(|p| p["id"].as_u64() == Some(picked)) {
        one["sound"] = sound;
        keep_saved(settings, all, Some(picked));
    }
}

fn presets<'a>(page: &mut Page<'_>, state: &mut EffectsUi, ui: &mut Ui) -> El<'a> {
    let mut all = saved(page.settings);
    let picked = picked_preset(page.settings);
    let at = all.iter().position(|p| p["id"].as_u64() == picked && picked.is_some());
    let mut head = row().w_full().h(34.0).no_shrink().align_center().child(text("Presets", bold(20.0, Color::WHITE)).grow(1.0));
    if let Some(i) = at {
        let (edit, open) = link(ui, id("fx-preset-edit"), "edit", "Edit", true);
        head = head.child(edit);
        if open {
            (state.editing, state.adding) = (!state.editing, false);
            state.name = all[i]["name"].as_str().unwrap_or_default().to_string();
        }
    } else {
        state.editing = false;
    }

    let add = id("fx-preset-add");
    let lit = hover(ui, add);
    if ui.clicked(add) {
        (state.adding, state.editing) = (!state.adding, false);
        state.name.clear();
    }
    let plus = row().id(add).size(36.0, 36.0).radius(18.0).center().no_shrink().bg(CHIP.lerp(Color::WHITE, 0.1 * lit)).child(icon("plus", 17.0, Color::WHITE));
    let mut line = row().w_full().no_shrink().wrap().gap(8.0).margin(10.0, 0.0, 0.0, 0.0).child(plus);
    for (i, one) in all.iter().enumerate() {
        let me = id_at("fx-preset", i);
        let on = at == Some(i);
        let name = one["name"].as_str().unwrap_or_default().to_string();
        line = line.child(chip(ui, me, text_raw(name, font(14.0, if on { Color::BLACK } else { Color::WHITE }).lines(1)), on));
        if ui.clicked(me) {
            state.editing = false;
            if on {
                set_pref(page.settings, &["audioLab", "fxPreset"], Value::Null);
            } else {
                use_sound(page.settings, &one["sound"]);
                set_pref(page.settings, &["audioLab", "fxPreset"], one["id"].clone());
            }
            page.changed = true;
        }
    }

    let mut part = col().w_full().no_shrink().child(head).child(line);
    if state.adding || state.editing {
        let opts = TextFieldOpts { placeholder: "Late night drive", max_len: 40, height: 44.0, radius: 16.0, clearable: true, ..TextFieldOpts::default() };
        let (field, _, entered) = text_field(ui, id("fx-preset-name"), &mut state.name, opts);
        let name = state.name.trim().to_string();
        let (save, clicked) = link(ui, id("fx-preset-save"), "check", "Save", !name.is_empty());
        let mut buttons = row().no_shrink().gap(4.0).align_center().child(save);
        if (clicked || entered) && !name.is_empty() {
            if let Some(i) = at.filter(|_| state.editing) {
                all[i]["name"] = json!(name);
                keep_saved(page.settings, all.clone(), picked);
            } else {
                let next = all.iter().filter_map(|p| p["id"].as_u64()).max().unwrap_or(0) + 1;
                all.push(json!({ "id": next, "name": name, "sound": sound_now(page.settings) }));
                keep_saved(page.settings, all.clone(), Some(next));
            }
            (state.adding, state.editing, page.changed) = (false, false, true);
            ui.blur();
        }
        if let Some(i) = at.filter(|_| state.editing) {
            let (delete, clicked) = link(ui, id("fx-preset-delete"), "close", "Delete", true);
            buttons = buttons.child(delete);
            if clicked {
                all.remove(i);
                keep_saved(page.settings, all, None);
                (state.editing, page.changed) = (false, true);
            }
        }
        let form = row().w_full().no_shrink().gap(10.0).align_center().margin(10.0, 0.0, 0.0, 0.0).child(div().grow(1.0).min_w(0.0).child(field)).child(buttons);
        part = part.child(form);
    }
    part
}

fn header<'a>(ui: &mut Ui, settings: &AppSettings, beat: Beat) -> El<'a> {
    let on = active(settings);
    let count = on.len();
    let face = |(i, (key, name)): (usize, &(&'static str, &'static str))| Face {
        key,
        label: tr_str(name).to_uppercase(),
        state: tr_str("ON").to_string(),
        place: format!("{} {} {}", i + 1, tr_str("of"), count),
    };
    let faces = on.iter().enumerate().map(face).collect();
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text_raw("Audio", bold(40.0, Color::hex(0x8a8a92)).line_height(1.1)))
        .child(text_raw("FX", bold(84.0, Color::WHITE).line_height(1.05)));
    let art = div().w(260.0).h(196.0).no_shrink().clip().child(pictures::cards(ui, faces, beat).w_full().h_full());
    row().w_full().h(196.0).no_shrink().px(4.0).child(words).child(art)
}

pub(super) fn listening(shell: &Shell) -> bool {
    shell.settings_ui.open && shell.settings_ui.category == super::settings_prefs::Category::AudioLab && matches!(shell.settings_ui.audio_lab_sub, None | Some("effects" | "stage" | "eq" | "mixer"))
}

pub(super) fn render_effects<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    ui.keep_moving();
    let beat = Beat::follow(ui, shell.player.theme_audio(), shell.playing() && shell.steer.is_none());
    let mixer = super::mixer::meters_card(shell, ui, dirty);
    let (level, pressed_db) = (shell.player.volume(), shell.player.pressed_db());
    let mut page = Page { settings: &mut shell.settings, changed: false, beat };
    let back = back_button(ui, id("alab-back"), "Audio Lab");
    let head = header(ui, page.settings, beat);
    let chosen = presets(&mut page, &mut shell.settings_ui.effects, ui);
    *dirty |= std::mem::take(&mut page.changed);
    let cards = [
        stage_card(&mut page, ui),
        mixer,
        reverb_card(&mut page, ui),
        orbit_card(&mut page, ui),
        loudness_card(&mut page, ui, pressed_db),
        spatial_card(&mut page, ui),
        mono_card(&mut page, ui),
        speed_card(&mut page, ui),
        volume_card(&mut page, ui, level),
    ];
    if page.changed {
        follow_changes(page.settings);
        *dirty = true;
    }
    col().w_full().child(back).child(head).child(chosen.margin(20.0, 0.0, 24.0, 0.0)).child(col().w_full().no_shrink().gap(14.0).children(cards))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_start_off_and_follow_the_chosen_space() {
        let mut s = AppSettings::default();
        let fx = build_fx(&s);
        assert!(fx == FxSettings::default() && build_curve(&s) == VolumeCurve::default() && active(&s).iter().all(|(key, _)| *key == "face-norm"));
        set_pref(&mut s, &["audioLab", REVERB], json!({ "on": true, "space": "stadium" }));
        set_pref(&mut s, &["audioLab", PITCH], json!(40));
        let fx = build_fx(&s);
        assert_eq!((fx.reverb.on, fx.reverb.room, fx.reverb.delay_ms, fx.semitones), (true, 0.9, 60.0, 12.0));
    }

    #[test]
    fn a_moved_slider_keeps_the_rest_of_the_room() {
        let mut s = AppSettings::default();
        set_pref(&mut s, &["audioLab", REVERB], json!({ "on": true, "space": "cathedral" }));
        let sound = Reverb { mix: 0.25, ..reverb_of(&s).0 };
        Page { settings: &mut s, changed: false, beat: Beat::default() }.own_reverb(sound);
        assert_eq!(reverb_of(&s), (Reverb { on: true, mix: 0.25, ..SPACES[5].sound }, "custom"));
    }

    #[test]
    fn a_saved_preset_brings_every_effect_back() {
        let mut s = AppSettings::default();
        set_pref(&mut s, &["audioLab", ORBIT], json!({ "on": true, "speed": 0.5 }));
        set_pref(&mut s, &["audioLab", CURVE], json!({ "on": true, "bend": 3.2 }));
        set_pref(&mut s, &["playback", "speed"], json!(0.85));
        let (sound, fx, curve) = (sound_now(&s), build_fx(&s), build_curve(&s));
        use_sound(&mut s, &json!({}));
        assert!(build_fx(&s) == FxSettings::default() && speed_of(&s) == 1.0);
        use_sound(&mut s, &sound);
        assert!(build_fx(&s) == fx && build_curve(&s) == curve && speed_of(&s) == 0.85);
    }

    #[test]
    fn the_picked_preset_follows_changes_and_others_stay() {
        let mut s = AppSettings::default();
        keep_saved(&mut s, vec![json!({ "id": 1, "sound": {} }), json!({ "id": 2, "sound": {} })], Some(2));
        set_pref(&mut s, &["audioLab", LOUD], json!({ "on": true }));
        follow_changes(&mut s);
        let all = saved(&s);
        assert!(all[0]["sound"] == json!({}) && all[1]["sound"][LOUD]["on"] == json!(true));
    }
}
