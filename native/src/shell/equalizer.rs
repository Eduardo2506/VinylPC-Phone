use super::effect_pictures::{dashes, dot, ring, trace, Point, STAGE, STAGE_LINE};
use super::effects::{card, chip, knob, link, note, segments, slide, switch_row, CHIP, FAINT, ROW, SOFT};
use super::settings::{back_button, page_title};
use super::settings_prefs::{pref_bool, pref_f32, pref_str, set_pref};
use super::Shell;
use crate::audio::eq::{Band, BandKind, Coeffs, EqSettings};
use crate::audio::tap::{bar_hz, Spectrum, BARS};
use crate::gfx::{Color, Fill, Rect};
use crate::i18n::tr_str;
use crate::theme::{bold, font};
use crate::ui::{col, div, icon, id, id_at, paint, row, sub, text, text_raw, Curve, El, Id, Painter, Ui};
use crate::widgets::{hover, text_field, toggle_switch, TextFieldOpts};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use vinyl_core::library::AppSettings;

const RANGE: f32 = 12.0;
const MOST: usize = 16;
const RATE: f32 = 48_000.0;
const DOTS: usize = 200;
const HZ: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
const KINDS: [(&str, &str); 3] = [("LSC", "Low shelf"), ("PK", "Peak"), ("HSC", "High shelf")];
pub(super) const COLORS: [Color; 10] = [
    Color::hex(0xf28ba8),
    Color::hex(0xf2a46b),
    Color::hex(0xf2d46b),
    Color::hex(0x8fd98b),
    Color::hex(0x6bd9c4),
    Color::hex(0x6bbaf2),
    Color::hex(0x8c9ef2),
    Color::hex(0xb98cf2),
    Color::hex(0xe08cf2),
    Color::hex(0xf26b6b),
];

type Shape = (&'static str, &'static str, [f32; 10]);

const SHAPES: [Shape; 21] = [
    ("flat", "Flat", [0.0; 10]),
    ("acoustic", "Acoustic", [4.5, 4.5, 3.5, 1.0, 1.5, 1.5, 3.0, 3.5, 3.0, 1.5]),
    ("bass_boost", "Bass booster", [5.5, 4.5, 3.5, 2.5, 1.2, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("bass_cut", "Bass reducer", [-5.5, -4.5, -3.5, -2.5, -1.2, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("classical", "Classical", [4.5, 3.5, 3.0, 2.5, -1.5, -1.5, 0.0, 2.0, 3.0, 3.5]),
    ("dance", "Dance", [3.5, 6.5, 5.0, 0.0, 2.0, 3.5, 5.0, 4.5, 3.5, 0.0]),
    ("deep", "Deep", [5.0, 3.5, 1.5, 1.0, 3.0, 2.5, 1.5, -2.0, -3.5, -4.5]),
    ("electronic", "Electronic", [4.5, 4.0, 1.5, 0.0, -2.0, 2.0, 1.0, 1.5, 4.5, 5.0]),
    ("hiphop", "Hip-Hop", [5.0, 4.0, 1.5, 3.0, -1.0, -1.0, 1.5, -0.5, 2.0, 3.0]),
    ("jazz", "Jazz", [4.0, 3.0, 1.5, 2.0, -1.5, -1.5, 0.0, 1.5, 3.0, 3.5]),
    ("loudness", "Loudness", [6.0, 4.0, 0.0, 0.0, -2.0, 0.0, -1.0, -5.0, 5.0, 1.0]),
    ("lounge", "Lounge", [-3.0, -1.5, -0.5, 1.5, 4.0, 2.5, 0.0, -1.5, 2.0, 1.0]),
    ("piano", "Piano", [3.0, 2.0, 0.0, 2.5, 3.0, 1.5, 3.5, 4.5, 3.0, 3.5]),
    ("pop", "Pop", [-1.5, -1.0, 0.0, 2.0, 4.0, 4.0, 2.0, 0.0, -1.0, -1.5]),
    ("rnb", "R&B", [2.5, 7.0, 5.5, 1.5, -2.5, -1.5, 2.5, 3.0, 3.0, 3.5]),
    ("rock", "Rock", [5.0, 4.0, 3.0, 1.5, -0.5, -1.0, 0.5, 2.5, 3.5, 4.5]),
    ("small_speakers", "Small speakers", [5.5, 4.0, 3.5, 2.5, 1.0, 0.0, -1.0, -2.0, -3.5, -4.0]),
    ("spoken", "Spoken word", [-3.5, -0.5, 0.0, 0.5, 3.5, 4.5, 5.0, 4.0, 2.5, 0.0]),
    ("treble_boost", "Treble booster", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.5, 3.5, 4.5, 5.5]),
    ("treble_cut", "Treble reducer", [0.0, 0.0, 0.0, 0.0, 0.0, -1.0, -2.5, -3.5, -4.5, -5.5]),
    ("vocal", "Vocal booster", [-1.5, -3.0, -3.0, 1.5, 3.5, 3.5, 3.0, 1.5, 0.0, -1.5]),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Node {
    #[serde(rename = "type")]
    kind: String,
    freq: f32,
    gain: f32,
    q: f32,
    enabled: bool,
}

impl Default for Node {
    fn default() -> Self {
        Self { kind: "PK".into(), freq: 1000.0, gain: 0.0, q: 1.41, enabled: true }
    }
}

impl Node {
    fn band(&self) -> Band {
        Band { kind: BandKind::parse(&self.kind), freq: self.freq, gain_db: self.gain, q: self.q, enabled: self.enabled }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Own {
    id: String,
    name: String,
    nodes: Vec<Node>,
    preamp: f32,
}

#[derive(Default)]
pub(crate) struct EqualizerUi {
    pub tab: usize,
    picked: usize,
    name: String,
    adding: bool,
    editing: bool,
}

fn nodes_from(gains: &[f32; 10]) -> Vec<Node> {
    HZ.iter().zip(gains).map(|(freq, gain)| Node { freq: *freq, gain: *gain, ..Node::default() }).collect()
}

fn nodes_of(settings: &AppSettings) -> Vec<Node> {
    let saved = settings.prefs.pointer("/audioLab/eq/nodes").and_then(|v| serde_json::from_value::<Vec<Node>>(v.clone()).ok());
    let mut nodes = saved.filter(|n| !n.is_empty()).unwrap_or_else(|| nodes_from(&SHAPES[0].2));
    nodes.truncate(MOST);
    for n in &mut nodes {
        (n.freq, n.gain, n.q) = (n.freq.clamp(20.0, 20_000.0), n.gain.clamp(-RANGE, RANGE), n.q.clamp(0.1, 10.0));
    }
    nodes
}

fn owned(settings: &AppSettings) -> Vec<Own> {
    settings.prefs.pointer("/audioLab/eqPresets").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

fn headroom(nodes: &[Node]) -> f32 {
    let made: Vec<Coeffs> = nodes.iter().filter_map(|n| Coeffs::design(&n.band(), RATE)).collect();
    (0..64).map(|i| made.iter().map(|c| c.response_db(hz_at(i as f32 / 63.0), RATE)).sum::<f32>()).fold(0.0, f32::max)
}

pub(crate) fn build_eq_settings(settings: &AppSettings) -> EqSettings {
    let nodes = nodes_of(settings);
    let mut preamp = pref_f32(settings, &["audioLab", "eq", "preamp"], 0.0).clamp(-12.0, 12.0);
    if pref_bool(settings, &["audioLab", "eq", "autoPreamp"], true) {
        preamp = (preamp - headroom(&nodes)).clamp(-24.0, 12.0);
    }
    EqSettings { enabled: pref_bool(settings, &["audioLab", "eq", "enabled"], false), preamp_db: preamp, bands: nodes.iter().map(Node::band).collect() }
}

pub(crate) fn shape_name(settings: &AppSettings) -> String {
    let picked = pref_str(settings, &["audioLab", "eq", "presetId"], "flat");
    if let Some(shape) = SHAPES.iter().find(|s| s.0 == picked) {
        return tr_str(shape.1).to_string();
    }
    owned(settings).into_iter().find(|o| o.id == picked).map_or_else(|| tr_str("Custom").to_string(), |o| o.name)
}

pub(crate) fn thirds(settings: &AppSettings) -> [f32; 3] {
    if !pref_bool(settings, &["audioLab", "eq", "enabled"], false) {
        return [0.0; 3];
    }
    let nodes = nodes_of(settings);
    [(0.0, 250.0), (250.0, 4000.0), (4000.0, 30_000.0)].map(|(from, to)| {
        let near: Vec<f32> = nodes.iter().filter(|n| n.enabled && n.freq >= from && n.freq < to).map(|n| n.gain).collect();
        near.iter().sum::<f32>() / near.len().max(1) as f32
    })
}

fn hz_at(share: f32) -> f32 {
    20.0 * 1000f32.powf(share.clamp(0.0, 1.0))
}

fn share_of(hz: f32) -> f32 {
    ((hz / 20.0).ln() / 1000f32.ln()).clamp(0.0, 1.0)
}

fn hz_label(hz: f32) -> String {
    if hz >= 10_000.0 {
        format!("{}k", (hz / 1000.0) as i32)
    } else if hz >= 1000.0 {
        format!("{:.1}k", hz / 1000.0)
    } else {
        format!("{} Hz", hz as i32)
    }
}

fn gain_label(db: f32) -> String {
    let sign = if db > 0.04 { "+" } else if db < -0.04 { "−" } else { "" };
    format!("{sign}{:.1} dB", db.abs())
}

fn snap(db: f32) -> f32 {
    let near = (db * 10.0).round() / 10.0;
    if near.abs() < 0.35 { 0.0 } else { near.clamp(-RANGE, RANGE) }
}

struct Sound<'s> {
    settings: &'s mut AppSettings,
    changed: bool,
}

impl Sound<'_> {
    fn set(&mut self, key: &str, value: Value) {
        set_pref(self.settings, &["audioLab", "eq", key], value);
        self.changed = true;
    }

    fn own(&self) -> Option<String> {
        let picked = pref_str(self.settings, &["audioLab", "eq", "presetId"], "flat");
        owned(self.settings).into_iter().find(|o| o.id == picked).map(|o| o.id)
    }

    fn keep(&mut self) {
        let Some(picked) = self.own() else { return };
        let (nodes, preamp) = (nodes_of(self.settings), pref_f32(self.settings, &["audioLab", "eq", "preamp"], 0.0));
        let mut all = owned(self.settings);
        for one in all.iter_mut().filter(|o| o.id == picked) {
            (one.nodes, one.preamp) = (nodes.clone(), preamp);
        }
        set_pref(self.settings, &["audioLab", "eqPresets"], json!(all));
    }

    fn shape(&mut self, nodes: &[Node]) {
        self.set("nodes", json!(nodes));
        if self.own().is_none() {
            self.set("presetId", json!("custom"));
        }
        self.keep();
    }
}

#[derive(Clone, Copy)]
struct Plot(Rect);

impl Plot {
    fn new(r: Rect) -> Self {
        Self(Rect::from_edges(r.x + 34.0, r.y + 14.0, r.right() - 14.0, r.bottom() - 26.0))
    }

    fn x(&self, hz: f32) -> f32 {
        self.0.x + share_of(hz) * self.0.w
    }

    fn y(&self, db: f32) -> f32 {
        self.0.y + (RANGE - db) / (2.0 * RANGE) * self.0.h
    }

    fn at(&self, n: &Node) -> Point {
        (self.x(n.freq), self.y(n.gain))
    }

    fn hz(&self, x: f32) -> f32 {
        hz_at((x - self.0.x) / self.0.w).round()
    }

    fn db(&self, y: f32) -> f32 {
        RANGE - ((y - self.0.y) / self.0.h).clamp(0.0, 1.0) * 2.0 * RANGE
    }

    fn nearest(&self, nodes: &[Node], to: Point, reach: f32) -> Option<usize> {
        let far = |n: &Node| (self.at(n).0 - to.0).hypot(self.at(n).1 - to.1);
        nodes.iter().map(far).enumerate().filter(|(_, d)| *d < reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }
}

fn paint_grid(p: &mut Painter<'_>, plot: Plot) {
    let style = font(10.0, FAINT);
    for db in [12.0f32, 6.0, 0.0, -6.0, -12.0] {
        let y = plot.y(db);
        p.scene.fill(Rect::new(plot.0.x, y, plot.0.w, 1.0), 0.0, Color::WHITE.with_alpha(if db == 0.0 { 0.16 } else { 0.06 }));
        let words = if db > 0.0 { format!("+{db}") } else { format!("{db}") };
        let (w, h) = p.text.measure(&words, &style);
        p.scene.text(p.text, &words, plot.0.x - w - 7.0, y - h / 2.0, &style);
    }
    for (hz, words) in [(20.0, "20"), (50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1e3, "1k"), (2e3, "2k"), (5e3, "5k"), (1e4, "10k"), (2e4, "20k")] {
        let x = plot.x(hz);
        p.scene.fill(Rect::new(x, plot.0.y, 1.0, plot.0.h), 0.0, Color::WHITE.with_alpha(0.06));
        let (w, _) = p.text.measure(words, &style);
        p.scene.text(p.text, words, (x - w / 2.0).clamp(plot.0.x - 4.0, plot.0.right() - w), plot.0.bottom() + 7.0, &style);
    }
}

fn paint_spectrum(p: &mut Painter<'_>, plot: Plot, levels: &[f32; BARS]) {
    let tall = plot.0.h * 0.55;
    let points: Vec<Point> =
        levels.iter().enumerate().map(|(i, db)| (plot.x(bar_hz(i)), plot.0.bottom() - ((db + 78.0) / 66.0).clamp(0.0, 1.0) * tall)).collect();
    if points.iter().all(|at| plot.0.bottom() - at.1 < 0.5) {
        return;
    }
    for pair in points.windows(2) {
        let steps = ((pair[1].0 - pair[0].0) / 2.0).ceil().max(1.0);
        let wide = (pair[1].0 - pair[0].0) / steps;
        for s in 0..steps as usize {
            let t = (s as f32 + 0.5) / steps;
            let (x, y) = (pair[0].0 + wide * s as f32, pair[0].1 + (pair[1].1 - pair[0].1) * t);
            let shade = Fill::Linear { from: (x, plot.0.bottom() - tall), to: (x, plot.0.bottom()), start: Color::WHITE.with_alpha(0.13), end: Color::WHITE.with_alpha(0.01) };
            p.scene.fill(Rect::new(x, y, wide, plot.0.bottom() - y), 0.0, shade);
        }
    }
    trace(p.scene, &points, 1.0, STAGE.lerp(Color::WHITE, 0.16));
}

fn response(bands: &[Coeffs]) -> [f32; DOTS] {
    std::array::from_fn(|i| bands.iter().map(|c| c.response_db(hz_at(i as f32 / (DOTS - 1) as f32), RATE)).sum())
}

fn paint_curve(p: &mut Painter<'_>, plot: Plot, line: &[f32; DOTS], color: Color, fill: f32, width: f32) {
    let step = plot.0.w / (DOTS - 1) as f32;
    let zero = plot.y(0.0);
    let points: Vec<Point> = line.iter().enumerate().map(|(i, db)| (plot.0.x + i as f32 * step, plot.y(db.clamp(-14.0, 14.0)))).collect();
    if fill > 0.0 {
        for (x, y) in &points {
            if (y - zero).abs() > 0.4 {
                p.scene.fill(Rect::new(x - step / 2.0, y.min(zero), step, (y - zero).abs()), 0.0, color.with_alpha(fill));
            }
        }
    }
    trace(p.scene, &points, width, color);
}

#[derive(Clone, Copy, Default)]
struct Grab {
    held: bool,
    hit: Option<usize>,
    away: Point,
    last: (usize, f32),
    tapped: Option<(f32, Point)>,
}

fn graph<'a>(sound: &mut Sound<'_>, state: &mut EqualizerUi, ui: &mut Ui, nodes: &mut Vec<Node>, levels: [f32; BARS]) -> El<'a> {
    let me = id("eq-graph");
    let (dragging, clicked, origin, pointer, time) = (ui.dragging(me), ui.clicked(me), ui.gesture_origin(me), ui.input.pointer, ui.time());
    let rect = ui.rect(me);
    let grab = ui.memory::<Grab>(sub(me, 1));
    if let (Some(r), Some(now)) = (rect, pointer) {
        let plot = Plot::new(r);
        if dragging {
            if !grab.held {
                let start = origin.unwrap_or(now);
                let hit = plot.nearest(nodes, start, 30.0);
                let away = hit.map(|i| plot.at(&nodes[i])).map_or((0.0, 0.0), |at| (at.0 - start.0, at.1 - start.1));
                (grab.held, grab.hit, grab.away) = (true, hit, away);
                state.picked = hit.unwrap_or(state.picked);
            }
            if let Some(node) = grab.hit.and_then(|i| nodes.get_mut(i)) {
                let (freq, gain) = (plot.hz(now.0 + grab.away.0), snap(plot.db(now.1 + grab.away.1)));
                if origin.is_some_and(|o| (o.0 - now.0).hypot(o.1 - now.1) > 2.0) && (node.freq, node.gain) != (freq, gain) {
                    (node.freq, node.gain) = (freq, gain);
                    sound.shape(nodes);
                }
            }
        } else if clicked && grab.hit.is_none() {
            let twice = grab.tapped.is_some_and(|(at, spot)| time - at < 0.45 && (spot.0 - now.0).hypot(spot.1 - now.1) < 14.0);
            grab.tapped = (!twice).then_some((time, now));
            if twice && nodes.len() < MOST {
                nodes.push(Node { freq: plot.hz(now.0), gain: snap(plot.db(now.1)), q: 1.0, ..Node::default() });
                state.picked = nodes.len() - 1;
                sound.shape(nodes);
            }
        }
    }
    if !dragging {
        (grab.held, grab.hit) = (false, None);
    }
    let pulse = ui.anim(sub(me, 2), if dragging { 1.0 } else { 0.0 }, 0.25, Curve::Ios);
    let (nodes, picked) = (nodes.clone(), state.picked);
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let plot = Plot::new(r);
        paint_grid(p, plot);
        paint_spectrum(p, plot, &levels);
        p.scene.push_clip(plot.0, 0.0);
        let made: Vec<(usize, Coeffs)> = nodes.iter().enumerate().filter_map(|(i, n)| Some((i, Coeffs::design(&n.band(), RATE)?))).collect();
        for (i, one) in &made {
            let strong = if *i == picked { 1.0 } else { 0.55 };
            let color = COLORS[i % 10];
            let line = response(std::slice::from_ref(one));
            paint_curve(p, plot, &line, STAGE.lerp(color, 0.75 * strong), 0.18 * strong, 1.2);
        }
        let all: Vec<Coeffs> = made.into_iter().map(|(_, c)| c).collect();
        paint_curve(p, plot, &response(&all), Color::WHITE, 0.0, 2.6);
        p.scene.pop_clip();
        for (i, n) in nodes.iter().enumerate() {
            let color = if n.enabled { COLORS[i % 10] } else { FAINT };
            let (at, on) = (plot.at(n), i == picked);
            let radius = if on { 8.5 + 3.0 * pulse } else { 6.5 };
            if on {
                dot(p.scene, at, radius * 2.1, color.with_alpha(0.18 + 0.1 * pulse));
            }
            dot(p.scene, at, radius + 2.0, Color::BLACK);
            dot(p.scene, at, radius, color);
            if on {
                ring(p.scene, at, radius + 2.0, 1.5, Color::WHITE);
            }
        }
    })
    .id(me)
}

fn section<'a>(words: &'static str) -> El<'a> {
    text(crate::i18n::tr(words.into()).to_uppercase(), font(12.0, SOFT).tracking(0.11)).grow(1.0).min_w(0.0)
}

fn heading<'a>(words: &'static str) -> El<'a> {
    row().w_full().h(30.0).no_shrink().align_center().child(section(words))
}

fn graph_part<'a>(sound: &mut Sound<'_>, state: &mut EqualizerUi, ui: &mut Ui, levels: [f32; BARS]) -> El<'a> {
    let mut nodes = nodes_of(sound.settings);
    state.picked = state.picked.min(nodes.len() - 1);
    let picture = graph(sound, state, ui, &mut nodes, levels);
    let now = &nodes[state.picked];
    let value = text_raw(format!("{}  {}", hz_label(now.freq), gain_label(now.gain)), bold(12.0, COLORS[state.picked % 10])).no_shrink();
    let head = row().w_full().px(6.0).align_center().child(section("Frequency response")).child(value);
    let stage = div().w_full().h(300.0).no_shrink().radius(18.0).bg(STAGE).stroke(1.0, STAGE_LINE).clip().child(picture.w_full().h_full());
    let hint = note("Drag a dot to shape the sound. Double-click to add one.").margin(0.0, 0.0, 0.0, 6.0);

    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by(|a, b| nodes[*a].freq.total_cmp(&nodes[*b].freq));
    let mut line = row().w_full().no_shrink().wrap().gap(8.0);
    for i in order {
        let me = id_at("eq-node", i);
        if ui.clicked(me) {
            state.picked = i;
        }
        let on = state.picked == i;
        let mark = div().size(8.0, 8.0).radius(4.0).no_shrink().bg(COLORS[i % 10]);
        let words = text_raw(hz_label(nodes[i].freq), font(14.0, if on { Color::BLACK } else { Color::WHITE }));
        line = line.child(chip(ui, me, row().gap(8.0).align_center().child(mark).child(words), on));
    }
    if nodes.len() < MOST {
        let me = id("eq-node-add");
        let lit = hover(ui, me);
        line = line.child(row().id(me).size(36.0, 36.0).radius(18.0).center().no_shrink().bg(CHIP.lerp(Color::WHITE, 0.1 * lit)).child(icon("plus", 17.0, Color::WHITE)));
        if ui.clicked(me) {
            nodes.push(Node { freq: free_hz(&nodes), q: 1.0, ..Node::default() });
            state.picked = nodes.len() - 1;
            sound.shape(&nodes);
        }
    }
    let detail = node_card(sound, state, ui, &mut nodes);
    col().w_full().no_shrink().gap(12.0).child(card().p(12.0).gap(10.0).child(head).child(stage).child(hint)).child(line).child(detail)
}

fn free_hz(nodes: &[Node]) -> f32 {
    let mut spots: Vec<f32> = nodes.iter().map(|n| share_of(n.freq)).chain([0.0, 1.0]).collect();
    spots.sort_by(f32::total_cmp);
    let gap = spots.windows(2).max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])));
    hz_at(gap.map_or(0.5, |g| (g[0] + g[1]) / 2.0)).round()
}

fn node_card<'a>(sound: &mut Sound<'_>, state: &mut EqualizerUi, ui: &mut Ui, nodes: &mut Vec<Node>) -> El<'a> {
    let i = state.picked;
    let now = nodes[i].clone();
    let mut next = now.clone();
    let kind = KINDS.iter().position(|k| k.0 == now.kind).unwrap_or(1);
    let on = id("eq-node-on");
    if ui.clicked(on) {
        next.enabled = !now.enabled;
    }
    let about = format!("{} · Q {:.1} · {}", tr_str(KINDS[kind].1).to_lowercase(), now.q, gain_label(now.gain));
    let words = col().grow(1.0).min_w(0.0).gap(2.0).child(text_raw(hz_label(now.freq), bold(20.0, Color::WHITE))).child(text_raw(about, font(13.0, SOFT)));
    let head = row()
        .w_full()
        .gap(10.0)
        .align_center()
        .child(div().size(10.0, 10.0).radius(5.0).no_shrink().bg(COLORS[i % 10]))
        .child(words)
        .child(row().id(on).no_shrink().child(toggle_switch(ui, on, now.enabled)));
    let mut types = row().w_full().no_shrink().gap(10.0);
    for (k, (key, name)) in KINDS.iter().enumerate() {
        let me = id_at("eq-kind", k);
        let picked = k == kind;
        let lit = hover(ui, me);
        let back = if picked { Color::hex(0xd1d1d6) } else { Color::BLACK.lerp(Color::WHITE, 0.08 * lit) };
        let words = text(*name, font(14.0, if picked { Color::BLACK } else { Color::WHITE }).lines(1));
        types = types.child(row().id(me).h(46.0).grow(1.0).w(0.0).min_w(0.0).radius(14.0).center().bg(back).stroke(1.0, STAGE_LINE).child(words));
        if ui.clicked(me) && !picked {
            next.kind = key.to_string();
            next.q = if *key == "PK" { 1.41 } else { 0.7 };
        }
    }
    let (gain, a) = slide(ui, knob("eq-gain", "Gain", gain_label(now.gain), now.gain, (-RANGE, RANGE), 0.1));
    let hz = if now.freq >= 1000.0 { format!("{:.2} kHz", now.freq / 1000.0) } else { format!("{:.0} Hz", now.freq) };
    let (freq, b) = slide(ui, knob("eq-freq", "Frequency", hz, share_of(now.freq), (0.0, 1.0), 0.0));
    let (q, c) = slide(ui, knob("eq-q", "Q", format!("{:.2}", now.q), now.q.log10(), (-1.0, 1.0), 0.0));
    next.gain = a.map_or(next.gain, snap);
    next.freq = b.map_or(next.freq, |v| hz_at(v).round());
    next.q = c.map_or(next.q, |v| (10f32.powf(v) * 100.0).round() / 100.0);
    if next != now {
        nodes[i] = next;
        sound.shape(nodes);
    }
    let mut body = card().p(18.0).gap(16.0).child(head).child(types).child(col().w_full().gap(10.0).child(gain).child(freq).child(q));
    if nodes.len() > 1 {
        let me = id("eq-node-remove");
        let lit = hover(ui, me);
        let remove = text("Remove this dot", font(14.0, Color::hex(0xff8a80)));
        body = body.child(row().id(me).w_full().h(44.0).no_shrink().radius(14.0).center().bg(ROW.lerp(Color::WHITE, 0.06 * lit)).child(remove));
        if ui.clicked(me) {
            nodes.remove(i);
            state.picked = i.saturating_sub(1);
            sound.shape(nodes);
        }
    }
    body
}

fn sweep(nodes: &mut [Node], order: &[usize], from: (usize, f32), to: (usize, f32)) {
    let (low, high) = (from.0.min(to.0), from.0.max(to.0));
    for c in low..=high {
        let t = if from.0 == to.0 { 1.0 } else { (c as f32 - from.0 as f32) / (to.0 as f32 - from.0 as f32) };
        nodes[order[c]].gain = ((from.1 + (to.1 - from.1) * t) * 2.0).round() / 2.0;
    }
}

fn bands_part<'a>(sound: &mut Sound<'_>, ui: &mut Ui) -> El<'a> {
    const EDGE: f32 = 32.0;
    let me = id("eq-bands");
    let mut nodes = nodes_of(sound.settings);
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by(|a, b| nodes[*a].freq.total_cmp(&nodes[*b].freq));
    let (dragging, pointer, rect) = (ui.dragging(me), ui.input.pointer, ui.rect(me));
    let grab = ui.memory::<Grab>(sub(me, 1));
    let mut active = None;
    if let (true, Some(r), Some(now)) = (dragging, rect, pointer) {
        let column = (((now.0 - r.x) / r.w * order.len() as f32).max(0.0) as usize).min(order.len() - 1);
        let db = RANGE - ((now.1 - r.y - EDGE) / (r.h - EDGE * 2.0)).clamp(0.0, 1.0) * 2.0 * RANGE;
        let db = (db * 2.0).round() / 2.0;
        let to = (column, if db.abs() < 0.6 { 0.0 } else { db });
        let from = if grab.held { grab.last } else { to };
        (grab.held, grab.last, active) = (true, to, Some(column));
        let before = nodes.clone();
        sweep(&mut nodes, &order, from, to);
        if nodes != before {
            sound.shape(&nodes);
        }
    } else {
        grab.held = false;
    }
    let shown: Vec<(usize, Node)> = order.iter().map(|i| (*i, nodes[*i].clone())).collect();
    let picture = paint(move |p: &mut Painter<'_>, r: Rect| {
        let (top, bottom) = (r.y + EDGE, r.bottom() - EDGE);
        let wide = r.w / shown.len() as f32;
        let y = |db: f32| top + (RANGE - db) / (2.0 * RANGE) * (bottom - top);
        let zero = y(0.0);
        dashes(p.scene, (r.x + 12.0, zero), (r.right() - 12.0, zero), (6.0, 7.0), 1.0, Color::WHITE.with_alpha(0.14));
        let spots: Vec<Point> = shown.iter().enumerate().map(|(c, (_, n))| (r.x + wide * (c as f32 + 0.5), y(n.gain))).collect();
        trace(p.scene, &smooth(&spots), 2.0, STAGE.lerp(Color::WHITE, 0.28));
        for (c, (i, n)) in shown.iter().enumerate() {
            let (x, at) = spots[c];
            let on = active == Some(c);
            let color = if n.enabled { COLORS[i % 10].with_alpha(0.9) } else { FAINT.with_alpha(0.4) };
            p.scene.fill(Rect::new(x - 2.0, top, 4.0, bottom - top), 2.0, Color::WHITE.with_alpha(0.08));
            p.scene.fill(Rect::new(x - 2.0, at.min(zero), 4.0, (at - zero).abs()), 2.0, color);
            let (w, h) = if on { (28.0, 14.0) } else { (24.0, 12.0) };
            p.scene.fill(Rect::new(x - w / 2.0, at - h / 2.0, w, h), h / 2.0, Color::WHITE);
            let sign = if n.gain > 0.0 { "+" } else { "" };
            for (words, y, ink) in [(format!("{sign}{}", n.gain), top - 21.0, if on { Color::WHITE } else { SOFT }), (hz_label(n.freq).replace(" Hz", ""), bottom + 10.0, FAINT)] {
                let style = font(10.5, ink);
                let (w, _) = p.text.measure(&words, &style);
                p.scene.text(p.text, &words, x - w / 2.0, y, &style);
            }
        }
    });
    let stage = div().w_full().h(290.0).no_shrink().radius(18.0).bg(STAGE).stroke(1.0, STAGE_LINE).clip().child(picture.id(me).w_full().h_full());
    card().p(12.0).gap(10.0).child(stage).child(note("Sweep across the sliders to draw a curve.").margin(0.0, 0.0, 0.0, 6.0))
}

fn smooth(points: &[Point]) -> Vec<Point> {
    let mut line = Vec::new();
    for k in 0..points.len().saturating_sub(1) {
        let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
        let [a, b, c, d] = [-1, 0, 1, 2].map(|i| at(k as isize + i));
        for s in 0..12 {
            let t = s as f32 / 12.0;
            let mix = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t)
            };
            line.push((mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1)));
        }
    }
    line.extend(points.last());
    line
}

fn presets_part<'a>(sound: &mut Sound<'_>, state: &mut EqualizerUi, ui: &mut Ui) -> El<'a> {
    let mut all = owned(sound.settings);
    let picked = pref_str(sound.settings, &["audioLab", "eq", "presetId"], "flat").to_string();
    let mine = all.iter().position(|o| o.id == picked);
    let mut head = heading("Presets");
    let (reset, again) = link(ui, id("eq-reset"), "update", "Reset", true);
    head = head.child(reset);
    if let Some(i) = mine {
        let (edit, open) = link(ui, id("eq-edit"), "edit", "Edit", true);
        head = head.child(edit);
        if open {
            (state.editing, state.adding) = (!state.editing, false);
            state.name = all[i].name.clone();
        }
    } else {
        state.editing = false;
    }
    let (add, open) = link(ui, id("eq-save"), "plus", "Save", true);
    head = head.child(add);
    if open {
        (state.adding, state.editing) = (!state.adding, false);
        state.name.clear();
    }

    let known = SHAPES.iter().position(|s| s.0 == picked);
    let mut line = row().w_full().no_shrink().wrap().gap(8.0);
    if known.is_none() && mine.is_none() {
        line = line.child(chip(ui, id("eq-custom"), text("Custom", font(14.0, Color::BLACK)), true));
    }
    for (i, one) in all.iter().enumerate() {
        let me = id_at("eq-own", i);
        let on = mine == Some(i);
        let mark = div().size(7.0, 7.0).radius(3.5).no_shrink().bg(if on { Color::BLACK } else { Color::WHITE });
        let words = text_raw(one.name.clone(), font(14.0, if on { Color::BLACK } else { Color::WHITE }).lines(1));
        line = line.child(chip(ui, me, row().gap(8.0).align_center().child(mark).child(words), on));
        if ui.clicked(me) {
            sound.set("nodes", json!(one.nodes));
            sound.set("preamp", json!(one.preamp));
            sound.set("presetId", json!(one.id));
            sound.set("enabled", json!(true));
        }
    }
    let names = SHAPES.map(|s| s.1);
    for (i, name) in names.iter().enumerate() {
        let me = id_at("eq-shape", i);
        let on = known == Some(i);
        line = line.child(chip(ui, me, text(*name, font(14.0, if on { Color::BLACK } else { Color::WHITE })), on));
        if ui.clicked(me) {
            sound.set("nodes", json!(nodes_from(&SHAPES[i].2)));
            sound.set("presetId", json!(SHAPES[i].0));
            sound.set("enabled", json!(true));
        }
    }
    if again {
        sound.set("nodes", json!(nodes_from(&SHAPES[0].2)));
        sound.set("presetId", json!("flat"));
        sound.set("preamp", json!(0.0));
    }

    let mut part = col().w_full().no_shrink().gap(8.0).child(head);
    if state.adding || state.editing {
        let opts = TextFieldOpts { placeholder: "My headphones", max_len: 40, height: 44.0, radius: 16.0, clearable: true, ..TextFieldOpts::default() };
        let (field, _, entered) = text_field(ui, id("eq-name"), &mut state.name, opts);
        let name = state.name.trim().to_string();
        let (save, clicked) = link(ui, id("eq-name-save"), "check", "Save", !name.is_empty());
        let mut buttons = row().no_shrink().gap(4.0).align_center().child(save);
        if (clicked || entered) && !name.is_empty() {
            if let Some(i) = mine.filter(|_| state.editing) {
                all[i].name = name;
            } else {
                let next = all.iter().filter_map(|o| o.id.strip_prefix("own:")?.parse::<u64>().ok()).max().unwrap_or(0) + 1;
                let one = Own { id: format!("own:{next}"), name, nodes: nodes_of(sound.settings), preamp: pref_f32(sound.settings, &["audioLab", "eq", "preamp"], 0.0) };
                sound.set("presetId", json!(one.id));
                all.push(one);
            }
            set_pref(sound.settings, &["audioLab", "eqPresets"], json!(all));
            (state.adding, state.editing, sound.changed) = (false, false, true);
            ui.blur();
        } else if let Some(i) = mine.filter(|_| state.editing) {
            let (delete, clicked) = link(ui, id("eq-name-delete"), "close", "Delete", true);
            buttons = buttons.child(delete);
            if clicked {
                all.remove(i);
                set_pref(sound.settings, &["audioLab", "eqPresets"], json!(all));
                sound.set("presetId", json!("custom"));
                state.editing = false;
            }
        }
        part = part.child(row().w_full().no_shrink().gap(10.0).align_center().child(div().grow(1.0).min_w(0.0).child(field)).child(buttons));
    }
    part.child(line)
}

fn output_part<'a>(sound: &mut Sound<'_>, ui: &mut Ui) -> El<'a> {
    let preamp = pref_f32(sound.settings, &["audioLab", "eq", "preamp"], 0.0);
    let auto = pref_bool(sound.settings, &["audioLab", "eq", "autoPreamp"], true);
    let (level, moved) = slide(ui, knob("eq-preamp", "Preamp", gain_label(preamp), preamp, (-12.0, 6.0), 0.5));
    if let Some(v) = moved {
        sound.set("preamp", json!(v));
        sound.keep();
    }
    let (switch, flip) = switch_row(ui, id("eq-auto"), "Auto-preamp", auto, false);
    if flip {
        sound.set("autoPreamp", json!(!auto));
    }
    let over = headroom(&nodes_of(sound.settings));
    let line = if !auto {
        text("Off: louder, but big boosts can distort on loud songs.", font(12.0, SOFT))
    } else if over > 0.05 {
        text_raw(format!("{} {over:.1} dB", tr_str("Lowering by")), font(12.0, SOFT))
    } else {
        text("Nothing to lower.", font(12.0, SOFT))
    };
    col().w_full().no_shrink().child(heading("Output")).child(card().p(16.0).gap(6.0).child(level).child(switch).child(line.margin(0.0, 0.0, 2.0, 6.0)))
}

pub(super) fn render_equalizer<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    let live = shell.playing() && shell.steer.is_none();
    let spectrum = ui.memory::<Spectrum>(id("eq-spectrum"));
    spectrum.listen(shell.player.tap().filter(|_| live));
    let (levels, still) = (spectrum.levels, spectrum.settled());
    let mut state = std::mem::take(&mut shell.settings_ui.eq);
    if state.tab == 0 && !still {
        ui.keep_moving();
    }
    let on = pref_bool(&shell.settings, &["audioLab", "eq", "enabled"], false);
    let (switch, flip) = switch_row(ui, id("eq-master"), "Equalizer", on, true);
    if flip {
        set_pref(&mut shell.settings, &["audioLab", "eq", "enabled"], json!(!on));
        *dirty = true;
    }
    let status = if on { format!("{} · {}", tr_str("On"), shape_name(&shell.settings)) } else { tr_str("Off").to_string() };
    let master = card().p(10.0).child(switch).child(text_raw(status, font(12.0, SOFT)).margin(0.0, 0.0, 6.0, 38.0));
    let (tabs, chosen) = segments(ui, "eq-tab", &["Graph", "Bands", "AutoEQ"], state.tab);
    state.tab = chosen.unwrap_or(state.tab);

    let mut body = col().w_full().no_shrink().gap(18.0);
    if state.tab == 2 {
        body = body.child(super::settings_sound::headphones_tab(shell, ui, dirty));
    } else {
        let dim = ui.anim(id("eq-dim"), if on { 1.0 } else { 0.45 }, 0.22, Curve::Ease);
        let mut sound = Sound { settings: &mut shell.settings, changed: false };
        let presets = presets_part(&mut sound, &mut state, ui);
        let shape = if state.tab == 0 { graph_part(&mut sound, &mut state, ui, levels) } else { bands_part(&mut sound, ui) };
        let output = output_part(&mut sound, ui);
        *dirty |= sound.changed;
        body = body.child(presets.opacity(dim)).child(shape.opacity(dim)).child(output.opacity(dim));
    }
    shell.settings_ui.eq = state;
    let top = col().w_full().no_shrink().gap(14.0).margin(0.0, 0.0, 18.0, 0.0).child(master).child(tabs);
    col().w_full().child(back_button(ui, id("alab-back"), "Audio Lab")).child(page_title("Equalizer")).child(top).child(body)
}

pub(super) fn correction_picture<'a>(ui: &mut Ui, me: Id, bands: Vec<Band>, on: bool) -> El<'a> {
    let lit = ui.flag(me, on, 0.4);
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let plot = Plot::new(r);
        paint_grid(p, plot);
        let made: Vec<Coeffs> = bands.iter().filter_map(|b| Coeffs::design(b, RATE)).collect();
        p.scene.push_clip(plot.0, 0.0);
        paint_curve(p, plot, &response(&made), STAGE.lerp(COLORS[3], 0.4 + 0.6 * lit), 0.12 * lit, 2.2);
        p.scene.pop_clip();
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_preamp_makes_room_for_boosts() {
        let mut s = AppSettings::default();
        assert_eq!((build_eq_settings(&s).enabled, build_eq_settings(&s).bands.len()), (false, 10));
        set_pref(&mut s, &["audioLab", "eq", "nodes"], json!([{ "type": "LSC", "freq": 60.0, "gain": 6.0, "q": 0.71, "id": "b0" }]));
        set_pref(&mut s, &["audioLab", "eq", "enabled"], json!(true));
        let built = build_eq_settings(&s);
        assert!(built.enabled && built.bands.len() == 1 && built.preamp_db <= -5.4, "{}", built.preamp_db);
        assert!(thirds(&s)[0] > 5.0 && thirds(&s)[1] == 0.0);
        set_pref(&mut s, &["audioLab", "eq", "autoPreamp"], json!(false));
        assert_eq!(build_eq_settings(&s).preamp_db, 0.0);
    }

    #[test]
    fn editing_turns_a_built_in_shape_into_custom_and_keeps_own_ones() {
        let mut s = AppSettings::default();
        let mut nodes = nodes_of(&s);
        nodes[2].gain = 5.0;
        Sound { settings: &mut s, changed: false }.shape(&nodes);
        assert_eq!(pref_str(&s, &["audioLab", "eq", "presetId"], ""), "custom");
        let one = Own { id: "own:1".into(), name: "Uno".into(), nodes: nodes.clone(), preamp: 0.0 };
        set_pref(&mut s, &["audioLab", "eqPresets"], json!([one]));
        set_pref(&mut s, &["audioLab", "eq", "presetId"], json!("own:1"));
        nodes[0].gain = -3.0;
        Sound { settings: &mut s, changed: false }.shape(&nodes);
        assert!(shape_name(&s) == "Uno" && owned(&s)[0].nodes[0].gain == -3.0);
    }

    #[test]
    fn a_quick_sweep_fills_the_bands_it_jumps_over() {
        let mut nodes = nodes_from(&SHAPES[0].2);
        let order: Vec<usize> = (0..10).collect();
        sweep(&mut nodes, &order, (6, 6.0), (2, -2.0));
        assert_eq!(nodes.iter().map(|n| n.gain).collect::<Vec<_>>(), [0.0, 0.0, -2.0, 0.0, 2.0, 4.0, 6.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn the_graph_maps_there_and_back() {
        let plot = Plot::new(Rect::new(10.0, 20.0, 570.0, 300.0));
        let node = Node { freq: 1000.0, gain: 4.5, ..Node::default() };
        let at = plot.at(&node);
        assert!((plot.hz(at.0) - 1000.0).abs() < 8.0 && (plot.db(at.1) - 4.5).abs() < 0.01);
        assert_eq!(plot.nearest(&nodes_from(&SHAPES[0].2), (plot.x(2000.0) + 5.0, plot.y(0.0)), 30.0), Some(6));
    }
}
