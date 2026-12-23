use crate::audio::fx::{Orbit, Reverb};
use crate::audio::loudness::{decibels, Loudness};
use crate::audio::spatial::Spatial;
use crate::audio::VolumeCurve;
use crate::gfx::{Color, Fill, Rect, Scene};
use crate::theme::{bold, font};
use crate::ui::{id, paint, sub, Curve, El, Id, Painter, Spring, Ui};
use std::f32::consts::{PI, TAU};

pub(super) const STAGE: Color = Color::hex(0x0e0e10);
pub(super) const STAGE_LINE: Color = Color::hex(0x2e2e32);
const BLUE: Color = Color::hex(0x6bbaf2);
const PINK: Color = Color::hex(0xf28ba8);

pub(super) type Point = (f32, f32);

#[derive(Clone, Copy, Default)]
pub(super) struct Beat {
    pub level: f32,
    pub punch: f32,
    pub live: bool,
    pub bands: [f32; 4],
    pub time: f32,
    pub dt: f32,
    slow: f32,
}

impl Beat {
    pub fn follow(ui: &mut Ui, bands: [f32; 4], live: bool) -> Self {
        let (time, dt) = (ui.time(), ui.dt().clamp(0.0, 0.05));
        let beat = ui.memory::<Beat>(id("fx-beat"));
        let now = if live { bands[3] / 3.0 } else { 0.0 };
        beat.level += (now - beat.level) * if now > beat.level { 0.5 } else { 0.12 };
        beat.slow += (now - beat.slow) * 0.03;
        let punch = ((now - beat.slow * 1.25) * 6.0).clamp(0.0, 1.0);
        beat.punch = if punch > beat.punch { punch } else { (beat.punch - dt * 3.0).max(0.0) };
        (beat.live, beat.bands, beat.time, beat.dt) = (live, bands, time, dt);
        *beat
    }
}

fn over(color: Color, alpha: f32) -> Color {
    STAGE.lerp(Color { a: 1.0, ..color }, alpha.clamp(0.0, 1.0))
}

fn white(alpha: f32) -> Color {
    Color::WHITE.with_alpha(alpha.clamp(0.0, 1.0))
}

pub(super) fn dot(scene: &mut Scene, at: Point, r: f32, color: Color) {
    scene.fill(Rect::new(at.0 - r, at.1 - r, r * 2.0, r * 2.0), r, color);
}

pub(super) fn ring(scene: &mut Scene, at: Point, r: f32, width: f32, color: Color) {
    let r = r + width * 0.5;
    scene.stroke(Rect::new(at.0 - r, at.1 - r, r * 2.0, r * 2.0), r, width, color);
}

pub(super) fn trace(scene: &mut Scene, points: &[Point], width: f32, color: Color) {
    for pair in points.windows(2) {
        scene.line(pair[0], pair[1], width, color);
    }
}

pub(super) fn dashes(scene: &mut Scene, from: Point, to: Point, (on, off): (f32, f32), width: f32, color: Color) {
    let long = (to.0 - from.0).hypot(to.1 - from.1).max(0.01);
    let at = |d: f32| (from.0 + (to.0 - from.0) * d / long, from.1 + (to.1 - from.1) * d / long);
    let mut d = 0.0;
    while d < long {
        scene.line(at(d), at((d + on).min(long)), width, color);
        d += on + off;
    }
}

pub(super) fn bend(a: Point, b: Point, c: Point, steps: usize) -> Vec<Point> {
    let mix = |t: f32, x: f32, y: f32, z: f32| (1.0 - t) * (1.0 - t) * x + 2.0 * (1.0 - t) * t * y + t * t * z;
    (0..=steps).map(|i| i as f32 / steps as f32).map(|t| (mix(t, a.0, b.0, c.0), mix(t, a.1, b.1, c.1))).collect()
}

fn spring(ui: &mut Ui, me: Id, target: f32, stiffness: f32, ratio: f32) -> f32 {
    let dt = ui.dt();
    let state = ui.memory::<Option<Spring>>(me);
    let spring = state.get_or_insert(Spring::at(target));
    spring.step(target, stiffness, ratio, dt);
    spring.x
}

fn lit(ui: &mut Ui, me: Id, on: bool) -> f32 {
    ui.anim(me, if on { 1.0 } else { 0.0 }, 0.4, Curve::FastOutSlowIn)
}

#[derive(Clone, Copy)]
struct Waves {
    born: [f32; 14],
    strength: [f32; 14],
    next: usize,
    due: f32,
    last: f32,
}

impl Default for Waves {
    fn default() -> Self {
        Self { born: [-100.0; 14], strength: [0.0; 14], next: 0, due: 0.0, last: -10.0 }
    }
}

pub(super) fn reverb<'a>(ui: &mut Ui, set: &Reverb, beat: Beat) -> El<'a> {
    let me = id("pic-reverb");
    let set = *set;
    let room = spring(ui, sub(me, 1), set.room, 120.0, 0.8);
    let on = lit(ui, sub(me, 2), set.on);
    let t = beat.time;
    let waves = ui.memory::<Waves>(sub(me, 3));
    if t >= waves.due || (beat.live && beat.punch > 0.55 && t - waves.last > 0.28) {
        let i = waves.next;
        waves.born[i] = t;
        waves.strength[i] = if beat.live { 0.55 + 0.45 * (beat.level * 3.0 + beat.punch).min(1.0) } else { 0.75 };
        waves.next = (i + 1) % waves.born.len();
        waves.last = t;
        waves.due = t + if beat.live { 0.9 } else { 1.3 };
    }
    let waves = *waves;
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let (w, h, cy) = (r.w, r.h, r.y + r.h * 0.5);
        let (speaker, back, wall) = (w * 0.15, w * 0.05, w * (0.52 + 0.4 * room));
        let bounce = (0.35 + 0.55 * set.room) * (1.0 - 0.55 * set.damping);
        let echo = on * (0.35 + 0.65 * set.wet) * (0.4 + 0.6 * set.mix);
        let (first, span) = (wall - speaker, wall - back);
        let mut flash = 0.0f32;
        for (born, strength) in waves.born.iter().zip(waves.strength) {
            let age = t - born;
            if !(0.0..=8.0).contains(&age) {
                continue;
            }
            let d = age * w * 0.3;
            if d <= first || on < 0.01 {
                let x = speaker + d;
                let alpha = strength * (-d / (w * 1.6)).exp() * if d > first { 1.0 - on } else { 1.0 };
                if x < w + 20.0 {
                    wave(p.scene, r.x + x, cy, h, d, alpha, true, 0.0);
                }
                continue;
            }
            let past = d - first;
            let bounces = 1 + (past / span) as i32;
            let along = past % span;
            let right = bounces % 2 == 0;
            let x = if right { back + along } else { wall - along };
            let alpha = strength * bounce.powi(bounces) * (-d / (w * 2.2)).exp() * echo;
            if alpha < 0.02 {
                continue;
            }
            if along < span * 0.08 && !right {
                flash = flash.max(alpha * (1.0 - along / (span * 0.08)));
            }
            wave(p.scene, r.x + x, cy, h, d, alpha, right, set.damping);
        }
        let tall = h * 0.62;
        p.scene.fill(Rect::new(r.x + wall, cy - tall * 0.5, 5.0, tall), 2.5, over(Color::WHITE, 0.18 + 0.55 * on + 0.6 * flash));
        let s = 9.0 * (1.0 + beat.punch * 0.12);
        let at = |x: f32, y: f32| (r.x + speaker + s * x, cy + s * y);
        let body = [at(-1.1, -0.45), at(-0.4, -0.45), at(0.5, -1.1), at(0.5, 1.1), at(-0.4, 0.45), at(-1.1, 0.45), at(-1.1, -0.45)];
        trace(p.scene, &body, 1.6, over(Color::WHITE, 0.92));
    })
}

#[allow(clippy::too_many_arguments)]
fn wave(scene: &mut Scene, x: f32, cy: f32, h: f32, travelled: f32, alpha: f32, right: bool, soft: f32) {
    if alpha <= 0.005 {
        return;
    }
    let reach = (h * 0.42).min(14.0 + travelled * 0.18);
    let bulge = reach * if right { 0.42 } else { -0.42 };
    let points = bend((x - bulge * 0.2, cy - reach), (x + bulge, cy), (x - bulge * 0.2, cy + reach), 14);
    if soft > 0.15 {
        trace(scene, &points, 7.0 * soft, over(Color::WHITE, alpha * 0.22 * soft));
    }
    trace(scene, &points, 2.2 - soft, over(Color::WHITE, alpha));
}

pub(super) fn orbit<'a>(ui: &mut Ui, set: &Orbit, beat: Beat) -> El<'a> {
    let me = id("pic-orbit");
    let set = *set;
    let depth = ui.anim(sub(me, 1), set.depth, 0.25, Curve::Ease);
    let on = lit(ui, sub(me, 2), set.on);
    let angle = ui.memory::<f32>(sub(me, 3));
    *angle = if set.on { (*angle + beat.dt * TAU * set.speed) % TAU } else { 0.0 };
    let angle = *angle;
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let c = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        let radius = (r.w * 0.34).min(r.h * 0.43);
        for i in 1..=3 {
            ring(p.scene, c, radius * i as f32 / 3.0, 1.0, STAGE_LINE);
        }
        p.scene.fill(Rect::new(c.0 - radius, c.1 - 0.5, radius * 2.0, 1.0), 0.0, STAGE_LINE);
        p.scene.fill(Rect::new(c.0 - 0.5, c.1 - radius, 1.0, radius * 2.0), 0.0, STAGE_LINE);
        let far = radius * (0.25 + depth * 0.75);
        let source = (c.0 + angle.sin() * far, c.1 - angle.cos() * far);
        p.scene.line(c, source, 1.0, white(0.12 + 0.2 * on));
        dot(p.scene, source, 5.0 + 1.5 * beat.punch * on, white(0.35 + 0.65 * on));
        let head = radius * 0.22;
        let band: Vec<Point> = (0..=16).map(|i| (200.0 + 140.0 * i as f32 / 16.0).to_radians()).map(|a| (c.0 + a.cos() * head, c.1 + a.sin() * head)).collect();
        trace(p.scene, &band, 3.0, Color::WHITE);
        p.scene.fill(Rect::new(c.0 - head, c.1 - 2.0, 5.0, 13.0), 1.0, Color::WHITE);
        p.scene.fill(Rect::new(c.0 + head - 5.0, c.1 - 2.0, 5.0, 13.0), 1.0, Color::WHITE);
    })
}

const BARS: usize = 84;

struct History {
    values: [f32; BARS],
    head: usize,
    waited: f32,
}

impl Default for History {
    fn default() -> Self {
        let calm = |i: usize| idle(i as f32 / 24.0);
        Self { values: std::array::from_fn(calm), head: 0, waited: 0.0 }
    }
}

fn idle(t: f32) -> f32 {
    (0.18 + 0.12 * (t * 2.1).sin() + 0.1 * (t * 5.3 + 1.0).sin() + 0.06 * (t * 11.0).sin()).clamp(0.005, 1.4)
}

pub(super) fn loudness<'a>(ui: &mut Ui, set: &Loudness, beat: Beat, pressed_db: f32) -> El<'a> {
    let me = id("pic-loud");
    let on = lit(ui, sub(me, 1), set.on);
    let (from, slope, makeup) = set.curve();
    let boost = set.boost;
    let past = ui.memory::<History>(sub(me, 2));
    past.waited += beat.dt;
    if past.waited > 1.0 / 24.0 {
        past.waited = 0.0;
        past.values[past.head] = if beat.live { (beat.level * 2.6).clamp(0.005, 1.4) } else { idle(beat.time) };
        past.head = (past.head + 1) % BARS;
    }
    let values: Vec<f32> = (0..BARS).map(|k| past.values[(past.head + k) % BARS]).collect();
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let (top, bottom) = (r.y + 18.0, r.bottom() - 18.0);
        let middle = (top + bottom) * 0.5;
        let half = |db: f32| ((db + 42.0) / 42.0).clamp(0.0, 1.0) * (bottom - top) * 0.5;
        let step = (r.w - 28.0) / BARS as f32;
        let wide = step * 0.62;
        for (k, value) in values.iter().enumerate() {
            let came = decibels(*value);
            let cut = if came > from { (from - came) * slope } else { 0.0 };
            let goes = (came + (boost + makeup + cut) * on).min(-0.5);
            let x = r.x + 14.0 + k as f32 * step;
            let (a, b) = (half(came.min(0.0)), half(goes));
            p.scene.fill(Rect::new(x, middle - a, wide, a * 2.0), wide * 0.5, white(0.12));
            let held = on > 0.5 && goes >= -0.6;
            p.scene.fill(Rect::new(x, middle - b, wide, b * 2.0), wide * 0.5, white(if held { 1.0 } else { 0.72 }));
        }
        let edge = half(-0.5);
        for y in [middle - edge, middle + edge] {
            dashes(p.scene, (r.x + 12.0, y), (r.right() - 12.0, y), (4.0, 5.0), 1.0, white(0.08 + 0.3 * on));
        }
        let work = (-pressed_db).clamp(0.0, 12.0) / 12.0 * on;
        if work > 0.01 {
            p.scene.fill(Rect::new(r.right() - 7.0, top, 3.0, (bottom - top) * work), 1.5, white(0.85));
        }
    })
}

pub(super) fn spatial<'a>(ui: &mut Ui, set: &Spatial, beat: Beat) -> El<'a> {
    let me = id("pic-spatial");
    let on = ui.anim(sub(me, 1), if set.on { set.amount } else { 0.0 }, 0.4, Curve::FastOutSlowIn);
    let speakers = ui.anim(sub(me, 2), if set.speakers { 1.0 } else { 0.0 }, 0.5, Curve::FastOutSlowIn);
    let angle = spring(ui, sub(me, 3), set.angle, 140.0, 0.8);
    let feed = ui.anim(sub(me, 4), set.feed, 0.3, Curve::FastOutSlowIn);
    let t = beat.time;
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let scene = &mut *p.scene;
        let head = (r.x + r.w * 0.5, r.y + r.h * 0.66);
        let size = 17.0;
        let ears = [(head.0 - size, head.1), (head.0 + size, head.1)];
        let pulse = 5.0 + 2.0 * beat.punch;
        ring(scene, head, size, 1.6, over(Color::WHITE, 0.9));
        trace(scene, &[(head.0 - 4.0, head.1 - size + 1.0), (head.0, head.1 - size - 6.0), (head.0 + 4.0, head.1 - size + 1.0)], 1.6, over(Color::WHITE, 0.9));
        ears.iter().for_each(|ear| dot(scene, *ear, 3.0, Color::WHITE));
        let sides = [(-1.0f32, BLUE), (1.0, PINK)];
        for (side, color) in sides {
            dot(scene, (head.0 + side * size * 0.45, head.1), pulse, color.with_alpha(0.7 * (1.0 - on)));
        }
        let far = (r.w * 0.36).min(r.h * 0.55);
        let front = on * speakers;
        if front > 0.01 {
            let turn = angle.to_radians();
            for (i, (side, color)) in sides.into_iter().enumerate() {
                let at = (head.0 + side * turn.sin() * far, head.1 - turn.cos() * far);
                flow(scene, at, ears[i], color, 0.8 * front, t, 1.0);
                flow(scene, at, ears[1 - i], color, 0.32 * front, t - 0.08, 0.6);
                scene.fill(Rect::new(at.0 - 6.0, at.1 - 8.0, 12.0, 16.0), 3.0, color.with_alpha(front));
            }
        }
        let around = on * (1.0 - speakers);
        if around > 0.01 {
            let strength = (1.0 - (feed - 1.0) / 14.0).clamp(0.2, 1.0);
            for (i, (side, color)) in sides.into_iter().enumerate() {
                let (from, to) = (ears[i], ears[1 - i]);
                let lift = size * (2.2 + 0.5 * i as f32);
                let run = (t * 0.9).fract() / 9.0;
                for k in 0..9 {
                    let at = |u: f32| {
                        let v = 1.0 - u;
                        let x = (v * v * v + 3.0 * v * v * u) * from.0 + (3.0 * v * u * u + u * u * u) * to.0;
                        (x, from.1 - 4.0 - 3.0 * v * u * lift)
                    };
                    let u = k as f32 / 9.0 + run;
                    scene.line(at(u.min(1.0)), at((u + 0.05).min(1.0)), 1.8, color.with_alpha(0.6 * around * strength));
                }
                dot(scene, (from.0 + side * 10.0, from.1), pulse, color.with_alpha(0.8 * around));
            }
        }
    })
}

fn flow(scene: &mut Scene, from: Point, to: Point, color: Color, alpha: f32, t: f32, weight: f32) {
    scene.line(from, to, 1.2 * weight, color.with_alpha(alpha * 0.35));
    for k in 0..3 {
        let u = (t * 0.9 + k as f32 / 3.0).rem_euclid(1.0);
        dot(scene, (from.0 + (to.0 - from.0) * u, from.1 + (to.1 - from.1) * u), 2.2 * weight, color.with_alpha(alpha));
    }
}

#[derive(Clone, Copy, Default)]
struct Spin {
    angle: f32,
    phase: f32,
}

pub(super) fn speed<'a>(ui: &mut Ui, speed: f32, pitch: f32, beat: Beat) -> El<'a> {
    let me = id("pic-speed");
    let speed = spring(ui, sub(me, 1), speed, 80.0, 0.9);
    let pitch = spring(ui, sub(me, 2), pitch, 80.0, 0.9);
    let spin = ui.memory::<Spin>(sub(me, 3));
    spin.angle = (spin.angle + beat.dt * 200f32.to_radians() * speed) % TAU;
    spin.phase = (spin.phase + beat.dt * 2.4 * speed) % TAU;
    let spin = *spin;
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let disc = r.h * 0.38;
        let cy = r.y + r.h * 0.5;
        let c = (r.x + disc + 26.0, cy);
        dot(p.scene, c, disc, Color::hex(0x16161a));
        for shine in [0.0, PI] {
            for k in 0..40 {
                let along = k as f32 / 39.0;
                let a = spin.angle + shine + along * 1.2;
                let reach = disc - 1.5;
                let glow = Color::hex(0x16161a).lerp(Color::WHITE, 0.2 * (along * PI).sin());
                p.scene.line((c.0 + a.cos() * disc * 0.3, c.1 + a.sin() * disc * 0.3), (c.0 + a.cos() * reach, c.1 + a.sin() * reach), 2.4, glow);
            }
        }
        for g in 1..=6 {
            ring(p.scene, c, disc * (0.38 + g as f32 * 0.1), 1.0, Color::hex(0x26262b));
        }
        dot(p.scene, c, disc * 0.3, over(Color::WHITE, 0.9));
        dot(p.scene, (c.0 + spin.angle.cos() * disc * 0.16, c.1 + spin.angle.sin() * disc * 0.16), disc * 0.06, Color::BLACK);
        dot(p.scene, c, disc * 0.05, Color::BLACK);
        let (left, right) = (c.0 + disc + 30.0, r.right() - 24.0);
        let tall = r.h * (0.16 + 0.12 * (beat.level * 2.6).min(1.0));
        let count = ((right - left) / 2.5) as usize;
        let points: Vec<Point> = (0..=count)
            .map(|i| i as f32 / count.max(1) as f32)
            .map(|u| (left + (right - left) * u, cy + (u * 3.5 * pitch * TAU - spin.phase).sin() * tall * (u * PI).sin()))
            .collect();
        trace(p.scene, &points, 2.0, over(Color::WHITE, 0.9));
    })
}

pub(super) fn volume<'a>(ui: &mut Ui, set: &VolumeCurve, level: f32, beat: Beat) -> El<'a> {
    let me = id("pic-volume");
    let bent = spring(ui, sub(me, 1), if set.on { set.bend } else { 1.0 }, 160.0, 0.85);
    let limit = ui.anim(sub(me, 2), if set.on { set.limit } else { 1.0 }, 0.3, Curve::FastOutSlowIn);
    let level = ui.anim(sub(me, 3), level, 0.2, Curve::FastOutSlowIn);
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let plot = Rect::new(r.x + 20.0, r.y + 16.0, r.w - 40.0, r.h - 32.0);
        let at = |u: f32| (plot.x + u * plot.w, plot.bottom() - limit * u.powf(bent) * plot.h);
        for i in 0..plot.w as usize {
            let (x, y) = at(i as f32 / plot.w);
            let down = |alpha: f32| Fill::Linear { from: (x, plot.y), to: (x, plot.bottom()), start: white(alpha), end: white(0.0) };
            p.scene.fill(Rect::new(x, y, 1.0, plot.bottom() - y), 0.0, down(0.14));
        }
        dashes(p.scene, (plot.x, plot.bottom()), (plot.right(), plot.y), (4.0, 5.0), 1.0, white(0.16));
        if limit < 0.999 {
            let y = plot.bottom() - limit * plot.h;
            dashes(p.scene, (plot.x, y), (plot.right(), y), (2.0, 4.0), 1.0, white(0.3));
        }
        for i in 1..10 {
            let (x, y) = at(i as f32 / 10.0);
            p.scene.fill(Rect::new(x, y, 1.0, plot.bottom() - y), 0.0, white(0.25));
        }
        let points: Vec<Point> = (0..=60).map(|i| at(i as f32 / 60.0)).collect();
        trace(p.scene, &points, 2.4, Color::WHITE);
        let here = at(level.clamp(0.0, 1.0));
        dot(p.scene, here, 11.0, white(0.18 + 0.2 * beat.punch));
        dot(p.scene, here, 5.0, Color::WHITE);
    })
}

const CARD_W: f32 = 128.0;
const CARD_H: f32 = 186.0;
const INK: Color = Color::hex(0x7e7e84);

pub(super) struct Face {
    pub key: &'static str,
    pub label: String,
    pub state: String,
    pub place: String,
}

pub(super) fn cards<'a>(ui: &mut Ui, faces: Vec<Face>, beat: Beat) -> El<'a> {
    let me = id("fx-cards");
    let count = faces.len().max(1);
    let clicked = ui.clicked(me);
    let state = ui.memory::<(usize, f32)>(sub(me, 1));
    if clicked || (count > 1 && beat.time - state.1 > 3.2) {
        *state = (state.0 + 1, beat.time);
    }
    let front = state.0;
    let mut shown: Vec<(f32, Face)> = Vec::new();
    for (i, face) in faces.into_iter().enumerate() {
        let depth = (i + count - front % count) % count;
        shown.push((spring(ui, sub(id(face.key), 77), depth as f32, 170.0, 0.82), face));
    }
    if shown.is_empty() {
        shown.push((0.0, Face { key: "idle", label: String::new(), state: String::new(), place: String::new() }));
    }
    shown.sort_by(|a, b| b.0.total_cmp(&a.0));
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let left = r.x + 14.0;
        let top = r.y + 34.0;
        for (place, face) in &shown {
            let place = *place;
            if place > 2.98 {
                continue;
            }
            let pivot = (left + CARD_W * 0.5, top + CARD_H * 0.5);
            p.scene.push_opacity((3.0 - place).clamp(0.0, 1.0));
            p.scene.push_transform(1.0 - 0.04 * place, pivot, (22.0 * place, -10.0 * place));
            p.scene.push_turn((-10.0 + 5.0 * place).to_radians(), pivot);
            card(p, Rect::new(left, top, CARD_W, CARD_H), place, face, beat);
            p.scene.pop_turn();
            p.scene.pop_transform();
            p.scene.pop_opacity();
        }
    })
    .id(me)
}

fn card(p: &mut Painter<'_>, r: Rect, place: f32, face: &Face, beat: Beat) {
    p.scene.fill(r, 26.0, Color::hex(0x1c1c1f));
    p.scene.stroke(r, 26.0, 1.5, Color::hex(0x36363c));
    let near = 1.0 - place.clamp(0.0, 1.0);
    let named = !face.label.is_empty();
    if near > 0.01 {
        p.scene.push_opacity(near);
        if named {
            let small = font(9.0, INK);
            p.scene.text(p.text, &face.state, r.x + 16.0, r.y + 14.0, &small);
            let (wide, _) = p.text.measure(&face.place, &small);
            p.scene.text(p.text, &face.place, r.right() - 16.0 - wide, r.y + 14.0, &small);
            let size = (20.0 * (7.0 / face.label.chars().count() as f32).min(1.0)).max(11.0);
            p.scene.text(p.text, &face.label, r.x + 16.0, r.y + 28.0, &font(size, Color::hex(0xa2a2a8)).lines(1));
        }
        let top = if named { 58.0 } else { 12.0 };
        let panel = Rect::new(r.x + 12.0, r.y + top, r.w - 24.0, r.h - top - 12.0);
        p.scene.fill(panel, 18.0, Color::hex(0x141416));
        let step = (panel.w - 20.0) / 10.0;
        for i in 0..10 {
            let at = i as f32 / 9.0 * 2.0;
            let (low, high) = (at as usize, (at as usize + 1).min(2));
            let band = beat.bands[low] + (beat.bands[high] - beat.bands[low]) * at.fract();
            let sway = 0.72 + 0.28 * (beat.time * (5.0 + i as f32 * 0.7) + i as f32 * 1.9).sin();
            let level = if beat.live { (band * 1.5).min(1.0) * sway } else { 0.0 };
            let tall = (panel.h - 16.0) * (0.05 + 0.9 * level.clamp(0.0, 1.0));
            p.scene.fill(Rect::new(panel.x + 10.0 + i as f32 * step + step * 0.29, panel.bottom() - tall, step * 0.42, tall), 2.0, Color::hex(0x5a5a60));
        }
        p.scene.pop_opacity();
    }
    if named && near < 0.99 {
        p.scene.push_opacity(1.0 - near);
        let at = (r.right() - 8.0, r.y + 22.0);
        p.scene.push_turn(PI * 0.5, at);
        p.scene.text(p.text, &face.label, at.0, at.1, &bold(9.0, INK).tracking(0.08));
        p.scene.pop_turn();
        p.scene.pop_opacity();
    }
}
