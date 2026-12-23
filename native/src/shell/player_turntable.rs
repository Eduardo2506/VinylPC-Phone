use super::cover_fade;
use super::effect_pictures::{dot, Point};
use super::player::{clock, mode_pill_button, Stage, LYRICS_FROM};
use super::Shell;
use crate::gfx::{Color, Fill, ImageId, Layer, Rect, Scene, TextSystem};
use crate::theme::{bold, font, TEXT};
use crate::transport::{play_glyph, skip_glyph};
use crate::ui::{col, div, icon, id, row, sub, text, Curve, El, Id, Spring, Ui};
use crate::widgets::{bounce, hover};

const PIVOT: Point = (0.895, 0.125);
const MIDDLE: Point = (0.162, 0.703);
const SIZE: f32 = 1.406;
const ART: f32 = 0.526;
const ARM: f32 = 0.876;
const BEND: f32 = 27.0;
const HEAD: f32 = 0.145;
const NEEDLE: f32 = 0.115;
const ARC: f32 = 1.03;
const TURN: f32 = 26.0;
const PEEK: f32 = 3.0;
const TOP: f32 = 70.0;
const SHADE: f32 = 0.5;

const METAL: [(f32, u32); 9] = [
    (0.0, 0x55585c),
    (0.1, 0x6f7277),
    (0.3, 0x8b8e93),
    (0.52, 0xa3a6aa),
    (0.66, 0xbdc0c3),
    (0.76, 0xd6d8db),
    (0.84, 0xc3c5c8),
    (0.93, 0x919498),
    (1.0, 0x606368),
];
const DARK: [(f32, u32); 6] = [(0.0, 0x09090a), (0.4, 0x161618), (0.68, 0x26272a), (0.8, 0x3a3b3f), (0.9, 0x242528), (1.0, 0x0f0f11)];
const MATTE: [u32; 3] = [0x2b2c2f, 0x18191b, 0x0c0c0e];
const CAP: [u32; 3] = [0x303135, 0x1b1c1e, 0x0d0d0f];
const SHELL: [u32; 3] = [0x34353a, 0x1f2023, 0x111113];

fn unit(degrees: f32) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (cos, sin)
}

fn needle() -> (f32, f32) {
    let (x, y) = (ARM + NEEDLE * unit(BEND).0, NEEDLE * unit(BEND).1);
    (x.hypot(y), y.atan2(x).to_degrees())
}

fn tube_for(share: f32) -> f32 {
    let (reach, lean) = needle();
    let (x, y) = (MIDDLE.0 - PIVOT.0, MIDDLE.1 - PIVOT.1);
    let far = x.hypot(y);
    let r = share * SIZE / 2.0;
    let turn = ((reach * reach + far * far - r * r) / (2.0 * reach * far)).clamp(-1.0, 1.0).acos();
    y.atan2(x).to_degrees() - turn.to_degrees() - lean
}

fn ends() -> (f32, f32) {
    (tube_for(0.94), tube_for(ART + 0.075))
}

pub(super) struct Deck {
    u: f32,
    top: f32,
    room: f32,
    h: f32,
}

impl Deck {
    pub fn new(w: f32, h: f32) -> Self {
        let u = (h / SIZE).min(w * 0.485);
        Self { u, top: (h - u * SIZE) / 2.0, room: w * LYRICS_FROM, h }
    }

    pub fn near(&self, x: f32) -> bool {
        x < self.room - 10.0
    }

    fn edge(&self) -> f32 {
        self.room - (self.room * 0.055).clamp(16.0, 48.0)
    }

    fn at(&self, p: Point) -> Point {
        (p.0 * self.u, self.top + p.1 * self.u)
    }

    fn radius(&self) -> f32 {
        self.u * SIZE / 2.0
    }

    fn on_disc(&self, p: Point) -> bool {
        let c = self.at(MIDDLE);
        (p.0 - c.0).hypot(p.1 - c.1) < self.radius()
    }

    fn on_arm(&self, p: Point, degrees: f32) -> bool {
        let (pivot, along) = (self.at(PIVOT), unit(degrees));
        let bent = unit(degrees + BEND);
        let half = HEAD * self.u * 0.5;
        let head = (pivot.0 + along.0 * ARM * self.u + bent.0 * half, pivot.1 + along.1 * ARM * self.u + bent.1 * half);
        if (p.0 - head.0).hypot(p.1 - head.1) < half + 13.0 {
            return true;
        }
        let from = (p.0 - pivot.0, p.1 - pivot.1);
        let down = from.0 * along.0 + from.1 * along.1;
        (self.u * 0.12..self.u * ARM).contains(&down) && (from.1 * along.0 - from.0 * along.1).abs() < 24.0
    }

    fn degrees(&self, p: Point) -> f32 {
        let pivot = self.at(PIVOT);
        (p.1 - pivot.1).atan2(p.0 - pivot.0).to_degrees()
    }
}

fn share_at(degrees: f32) -> f32 {
    let (start, end) = ends();
    ((degrees - start) / (end - start)).clamp(0.0, 1.0)
}

fn swung(deck: &Deck, away: f32, to: Point) -> f32 {
    let (first, last) = ends();
    ((deck.degrees(to) + away - first + 180.0).rem_euclid(360.0) - 180.0 + first).clamp(first, last)
}

fn degrees_at(share: f32) -> f32 {
    let (start, end) = ends();
    start + (end - start) * share.clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Default)]
struct Arm {
    ready: bool,
    swing: Spring,
    spin: f32,
    speed: f32,
    song: Id,
    playing: bool,
    peeked: f32,
    held: Option<(bool, f32)>,
    landed: Option<(f32, f32)>,
}

pub(super) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, stage: &Stage, deck: &Deck) {
    let Stage { w, h, url, song, anim, controls_vis, .. } = *stage;
    scene.fill(Rect::new(0.0, 0.0, w, h), 0.0, Color::BLACK.with_alpha(SHADE));

    let area = id("fp-deck");
    let (time, dt) = (ui.time(), ui.dt().min(0.05));
    let (playing, duration) = (shell.playing(), shell.duration());
    let share = if duration > 0.0 { (shell.position() / duration) as f32 } else { 0.0 };
    let (dragging, let_go, clicked, origin, pointer) =
        (ui.dragging(area), ui.released_from(area), ui.clicked(area), ui.gesture_origin(area), ui.input.pointer);
    let mut arm = *ui.memory::<Arm>(id("fp-arm"));
    let mut jump = None;
    let mut toggle = false;

    if let (Some(start), Some(now)) = (origin, pointer) {
        if dragging && arm.held.is_none() {
            let grabbed = duration > 0.0 && deck.on_arm(start, arm.swing.x);
            arm.held = Some((grabbed, arm.swing.x - deck.degrees(start)));
        }
        if let Some((true, away)) = arm.held {
            arm.swing = Spring::at(swung(deck, away, now));
            if let_go {
                let to = share_at(arm.swing.x);
                jump = Some(f64::from(to) * duration);
                arm.landed = Some((to, time + 1.2));
            }
        } else if clicked && deck.on_disc(start) && deck.on_disc(now) {
            toggle = true;
        }
    }
    if !dragging {
        arm.held = None;
    }
    let holding = matches!(arm.held, Some((true, _)));
    if arm.landed.is_some_and(|(to, until)| time > until || (to - share).abs() < 0.004) {
        arm.landed = None;
    }
    let target = degrees_at(arm.landed.map_or(share, |l| l.0));
    if !arm.ready || !anim {
        if !holding {
            arm.swing = Spring::at(target);
        }
    } else if !holding {
        if (target - arm.swing.x).abs() > 1.2 || arm.swing.v.abs() > 0.5 {
            arm.swing.step(target, 120.0, 0.9, dt);
            ui.keep_moving();
        } else {
            arm.swing = Spring::at(target);
        }
    }
    if playing && (!arm.playing || arm.song != song) {
        arm.peeked = time;
    }
    (arm.ready, arm.playing, arm.song) = (true, playing, song);
    let wanted = if playing { 1.0 } else { 0.0 };
    arm.speed += (wanted - arm.speed) * (1.0 - (-dt * if playing { 3.0 } else { 2.2 }).exp());
    if (wanted - arm.speed).abs() < 0.004 {
        arm.speed = wanted;
    }
    if anim {
        arm.spin = (arm.spin + dt * TURN * arm.speed) % 360.0;
        if arm.speed > 0.0 {
            ui.keep_moving();
        }
    }
    *ui.memory::<Arm>(id("fp-arm")) = arm;

    let near = pointer.is_some_and(|p| ui.hovered(area) && deck.on_arm(p, arm.swing.x));
    let lift = ui.anim(sub(area, 1), if holding { 1.0 } else { 0.0 }, 0.22, Curve::Ios);
    let peeking = playing && time - arm.peeked < PEEK;
    let lit = ui.anim(sub(area, 2), if holding || near || peeking || !playing { 1.0 } else { 0.0 }, 0.3, Curve::Ease);
    if peeking {
        ui.keep_moving();
    }

    let (u, centre, radius) = (deck.u, deck.at(MIDDLE), deck.radius());
    let label = radius * ART;
    let side = label * 2.0;
    let still = cover_fade::cover(ui, id("fp-cover"), url, anim, |u| shell.images.get(&shell.backend, u, side, side, scene.scale()));
    let live = shell.yt_video_image.or(shell.canvas_image);
    let live_fade = ui.flag(sub(id("fp-canvas-fade"), song), live.is_some(), if anim { 0.45 } else { 0.0 });

    slab(scene, deck);
    if let Some(vinyl) = shell.vinyl.as_ref() {
        let (half, s) = (radius * 1.14, scene.scale());
        let effect = vinyl.effect().float2("resolution", half * 2.0 * s, half * 2.0 * s).float("radius", radius * s).float("label", ART).float("unit", s);
        scene.shader(Rect::new(centre.0 - half, centre.1 - half, half * 2.0, half * 2.0), effect);
    } else {
        dot(scene, centre, radius, Color::hex(0x0b0b0d));
    }
    let round = Rect::new(centre.0 - label, centre.1 - label, side, side);
    let calm = ui.anim(sub(area, 3), if playing { 1.0 } else { 0.35 }, 0.6, Curve::Ease);
    if calm < 0.999 {
        scene.push_layer(Layer::new(round.outset(2.0)).saturation(calm));
    }
    dot(scene, centre, label, Color::hex(0x27303b));
    let turn = arm.spin.to_radians();
    let mut paper = |image: ImageId, alpha: f32| scene.image_spun(image, round, label, turn, alpha);
    if live_fade < 0.999 {
        [still.under, still.over].into_iter().flatten().for_each(|(image, alpha)| paper(image, alpha));
    }
    if let Some(live) = live.filter(|_| live_fade > 0.001) {
        paper(live, live_fade);
    }
    if calm < 0.999 {
        scene.pop_layer();
    }
    let shine = (centre.0 - label * 0.35, centre.1 - label * 0.45);
    let gloss = Fill::Radial { center: shine, radius: (label * 1.1, label * 1.1), inner: Color::WHITE.with_alpha(0.1), outer: Color::WHITE.with_alpha(0.0), eased: false };
    scene.fill(round, label, gloss);
    for i in 1..=9 {
        scene.stroke(round, label, label * 0.014 * i as f32, Color::BLACK.with_alpha(0.045));
    }

    let pivot = deck.at(PIVOT);
    let shift = u * (0.012 + 0.024 * lift);
    tonearm(scene, (pivot.0 + shift * 0.55, pivot.1 + shift * 1.1), arm.swing.x, u, Some(0.5 - 0.14 * lift));
    scene.push_transform(1.0 + 0.012 * lift, pivot, (0.0, 0.0));
    tonearm(scene, pivot, arm.swing.x, u, None);
    scene.pop_transform();
    if lit > 0.005 && duration > 0.0 {
        times(scene, text_system, deck, arm.swing.x, lit, duration);
    }

    ui.render(scene, text_system, div().id(area).w_full().h_full(), Rect::new(0.0, TOP, u, h - TOP));
    let k = (h / 800.0).clamp(0.82, 1.3);
    let pills = pills(shell, ui, k, controls_vis);
    let foot = 24.0 * k + title_tall(k);
    let wide = 60.0 * k;
    ui.render(scene, text_system, pills, Rect::new(deck.edge() - wide, 0.0, wide, h - foot - 14.0 * k));
    let title_top = h - foot;
    let dy = (title_top - centre.1).clamp(-radius, radius);
    let left = centre.0 + (radius * radius - dy * dy).sqrt() + 18.0;
    let info = info(shell, ui, k);
    ui.render(scene, text_system, info, Rect::new(left, title_top, (deck.edge() - left).max(120.0), title_tall(k)));

    if toggle {
        shell.toggle_play();
    }
    if let Some(to) = jump {
        shell.seek(to);
    }
}

fn title_tall(k: f32) -> f32 {
    64.0 * k
}

fn info<'a>(shell: &mut Shell, ui: &mut Ui, k: f32) -> El<'a> {
    let (title, from) = match &shell.current {
        Some(s) => (s.title.clone(), s.artist_names()),
        None => (crate::i18n::tr_str("Nothing playing").to_string(), crate::i18n::tr_str("Pick a song").to_string()),
    };
    let me = id("fp-song-info");
    let on = shell.current.is_some();
    let lit = if on { hover(ui, me) } else { 0.0 };
    let press = if on { bounce(ui, me, 1.0, 0.985) } else { 1.0 };
    col()
        .id(me)
        .w_full()
        .h_full()
        .justify_center()
        .px(10.0)
        .gap(2.0)
        .radius(14.0)
        .bg(Color::WHITE.with_alpha(0.08 * lit))
        .scale(press)
        .child(super::module_theme::title_effect(shell, ui))
        .child(text(title, bold(25.0 * k, TEXT).tracking(-0.035).lines(1)).w_full())
        .child(text(from, font(16.0 * k, Color::WHITE.with_alpha(0.6)).lines(1)).w_full())
}

fn pills<'a>(shell: &Shell, ui: &mut Ui, k: f32, shown: f32) -> El<'a> {
    let (like, prev, play, next) = (id("theme-fp-like"), id("fp-prev"), id("fp-play"), id("fp-next"));
    let (back, on) = (ui.clicked(prev), ui.clicked(next));
    let liked = shell.current_liked();
    let heart = icon(if liked { "heartFilled" } else { "heart" }, 19.0 * k, Color::WHITE.with_alpha(if liked { 1.0 } else { 0.85 }));
    let glyphs = [
        (like, heart),
        (prev, skip_glyph(ui, prev, true, back, (23.0 * k, 16.0 * k), Color::WHITE)),
        (play, play_glyph(ui, play, shell.playing(), (17.0 * k, 20.0 * k), Color::WHITE)),
        (next, skip_glyph(ui, next, false, on, (23.0 * k, 16.0 * k), Color::WHITE)),
    ];
    let shuffle = mode_pill_button(ui, id("fp-shuffle"), "shuffle", shell.shuffle);
    let repeat = mode_pill_button(ui, id("fp-repeat"), if shell.repeat == 1 { "repeatOne" } else { "repeat" }, shell.repeat != 0);
    let mut stack = col().w_full().h_full().justify_end().align_center().gap(10.0 * k).opacity(0.25 + 0.75 * shown).child(shuffle).child(repeat);
    for (me, glyph) in glyphs {
        let lit = hover(ui, me);
        let press = bounce(ui, me, 1.04, 0.9);
        stack = stack.child(row().id(me).size(59.0 * k, 42.0 * k).radius(21.0 * k).center().no_shrink().bg(Color::WHITE.with_alpha(0.1 + 0.09 * lit)).scale(press).child(glyph));
    }
    stack
}

fn times(scene: &mut Scene, text_system: &mut TextSystem, deck: &Deck, degrees: f32, alpha: f32, duration: f64) {
    let ((first, last), lean) = (ends(), needle().1);
    let (pivot, radius) = (deck.at(PIVOT), deck.u * ARC);
    let at = |d: f32, r: f32| (pivot.0 + unit(d + lean).0 * r, pivot.1 + unit(d + lean).1 * r);
    let bounds = Rect::new(0.0, deck.top, deck.room, deck.h - deck.top);
    let arc = |scene: &mut Scene, to: f32, strength: f32| {
        scene.push_layer(Layer::new(bounds).opacity(strength));
        let steps = ((to - first).abs() / 0.8).ceil().max(1.0) as usize;
        for i in 0..steps {
            let on = |i: usize| first + (to - first) * i as f32 / steps as f32;
            scene.line(at(on(i), radius), at(on(i + 1), radius), 5.0, Color::WHITE);
        }
        scene.pop_layer();
    };
    arc(scene, last, 0.32 * alpha);
    arc(scene, degrees.max(first + 0.01), alpha);
    let style = font(11.5, Color::WHITE.with_alpha(alpha));
    let ends = [(clock(f64::from(share_at(degrees)) * duration), first - 3.4, 0.0), (clock(duration), last + 1.6, 0.036 * deck.u)];
    for (words, place, away) in ends {
        let spot = at(place, radius + away);
        let (w, h) = text_system.measure(&words, &style);
        scene.push_turn((place + lean - 90.0).to_radians(), spot);
        scene.text(text_system, &words, spot.0 - w / 2.0, spot.1 - h / 2.0, &style);
        scene.pop_turn();
    }
}

fn slab(scene: &mut Scene, deck: &Deck) {
    let u = deck.u;
    let (left, top) = deck.at((0.785, 0.02));
    let r = Rect::new(left, top, 0.2 * u, 0.38 * u);
    scene.soft(r.translate(u * 0.01, u * 0.022), 0.1 * u, u * 0.045, Color::BLACK.with_alpha(0.42));
    let shade = Fill::Linear { from: (r.x, r.y), to: (r.right(), r.bottom()), start: Color::hex(0x1c1d20), end: Color::hex(0x0a0b0c) };
    scene.fill(r, 0.1 * u, shade);
    scene.stroke(r, 0.1 * u, (u * 0.0016).max(1.0), Color::WHITE.with_alpha(0.07));
}

fn tonearm(scene: &mut Scene, pivot: Point, degrees: f32, u: f32, shadow: Option<f32>) {
    let hair = (u * 0.0014).max(1.0);
    let place = |l: f32, t: f32, r: f32, b: f32| Rect::from_edges(pivot.0 + l * u, pivot.1 + t * u, pivot.0 + r * u, pivot.1 + b * u);
    let mark = |scene: &mut Scene, x: f32, t: f32, b: f32, wide: f32, color: Color| {
        scene.fill(Rect::new(pivot.0 + x * u - wide / 2.0, pivot.1 + t * u, wide, (b - t) * u), 0.0, color);
    };
    let tube = |scene: &mut Scene, from: f32, to: f32, half: f32, stops: &[(f32, u32)], round: f32| {
        let whole = place(from, -half, to, half);
        if let Some(alpha) = shadow {
            scene.soft(whole, whole.h * 0.5, u * 0.012, Color::BLACK.with_alpha(alpha));
            return;
        }
        scene.fill(whole, round * u, Color::hex(stops[0].1));
        const STEPS: usize = 14;
        for i in 1..STEPS {
            let at = i as f32 / STEPS as f32;
            let next = stops.iter().position(|s| s.0 >= at).unwrap_or(stops.len() - 1).max(1);
            let (a, b) = (stops[next - 1], stops[next]);
            let color = Color::hex(a.1).lerp(Color::hex(b.1), (at - a.0) / (b.0 - a.0).max(0.001));
            scene.fill(Rect::from_edges(whole.x, whole.y + whole.h * at, whole.right(), whole.bottom()), 0.0, color);
        }
    };
    let block = |scene: &mut Scene, [l, t, r, b]: [f32; 4], corner: f32, deep: f32, finish: [u32; 3]| {
        let whole = place(l, t, r, b);
        if let Some(alpha) = shadow {
            scene.soft(whole, corner * u, u * 0.014, Color::BLACK.with_alpha(alpha));
            return;
        }
        scene.fill(whole, corner * u, Color::hex(finish[2]));
        let face = Rect::from_edges(whole.x, whole.y + deep * u, whole.right() - deep * u, whole.bottom());
        let shade = Fill::Linear { from: (face.x, face.bottom()), to: (face.right(), face.y), start: Color::hex(finish[0]), end: Color::hex(finish[1]) };
        scene.fill(face, corner * u, shade);
        scene.stroke(face, corner * u, hair, Color::WHITE.with_alpha(0.08));
    };
    let bare = shadow.is_none();

    scene.push_turn(degrees.to_radians(), pivot);
    tube(scene, 0.09, ARM - 0.05, 0.0145, &METAL, 0.0);
    if bare {
        for (x, step) in [(0.1, 0.0045), (ARM - 0.055, -0.0045)] {
            for i in 0..5 {
                let at = x + step * i as f32;
                let r = place(at.min(at + step), -0.0145, at.max(at + step), 0.0145);
                scene.fill(r, 0.0, Color::BLACK.with_alpha(0.5 - 0.1 * i as f32));
            }
        }
    }
    tube(scene, ARM - 0.055, ARM + 0.004, 0.0175, &DARK, 0.003);
    tube(scene, 0.034, 0.1, 0.0188, &DARK, 0.003);
    if bare {
        mark(scene, ARM - 0.055, -0.016, 0.017, hair, Color::WHITE.with_alpha(0.16));
        mark(scene, 0.1, -0.016, 0.017, hair, Color::WHITE.with_alpha(0.16));
    }
    block(scene, [-0.052, -0.058, 0.042, 0.088], 0.012, 0.011, MATTE);
    if bare {
        mark(scene, -0.006, -0.046, 0.086, hair * 1.4, Color::BLACK.with_alpha(0.55));
        mark(scene, -0.009, -0.046, 0.086, hair, Color::WHITE.with_alpha(0.07));
    }
    block(scene, [-0.1, -0.026, -0.04, 0.058], 0.01, 0.008, CAP);
    if bare {
        for k in 1..=3 {
            mark(scene, -0.092 + k as f32 * 0.012, -0.016, 0.054, hair, Color::BLACK.with_alpha(0.35));
        }
    }

    let joint = (pivot.0 + ARM * u, pivot.1);
    let head = |scene: &mut Scene, r: [f32; 4]| block(scene, [r[0] + ARM, r[1], r[2] + ARM, r[3]], 0.009, 0.008, SHELL);
    scene.push_turn(BEND.to_radians(), joint);
    let lift = [(0.112, -0.024), (0.127, -0.067)].map(|(x, y)| (joint.0 + x * u, joint.1 + y * u));
    scene.line(lift[0], lift[1], 0.0105 * u, shadow.map_or(Color::hex(0x8f9297), |a| Color::BLACK.with_alpha(a)));
    head(scene, [-0.014, -0.032, HEAD, 0.032]);
    if bare {
        mark(scene, ARM + 0.014, -0.022, 0.03, hair, Color::BLACK.with_alpha(0.5));
        mark(scene, ARM + 0.126, 0.008, 0.026, hair * 1.6, Color::BLACK.with_alpha(0.6));
    }
    scene.pop_turn();
    scene.pop_turn();
}

pub(super) fn small_picture(scene: &mut Scene, r: Rect, cover: Option<ImageId>) {
    scene.push_clip(r, 12.0);
    let u = r.h / SIZE;
    let deck = Deck { u, top: r.y, room: r.w, h: r.h };
    let shift = |p: Point| (p.0 + r.x + r.h * 0.14, p.1);
    let centre = shift(deck.at(MIDDLE));
    dot(scene, centre, deck.radius() * 0.96, Color::hex(0x050506));
    for share in [0.62, 0.74, 0.86] {
        let ring = deck.radius() * share;
        scene.stroke(Rect::new(centre.0 - ring, centre.1 - ring, ring * 2.0, ring * 2.0), ring, 1.0, Color::WHITE.with_alpha(0.09));
    }
    let label = deck.radius() * ART;
    let round = Rect::new(centre.0 - label, centre.1 - label, label * 2.0, label * 2.0);
    match cover {
        Some(image) => scene.image(image, round, label, 1.0),
        None => dot(scene, centre, label, Color::hex(0x3a3a3a)),
    }
    tonearm(scene, shift(deck.at(PIVOT)), degrees_at(0.35), u, None);
    scene.pop_clip();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn needle_at(deck: &Deck, share: f32) -> f32 {
        let (reach, lean) = needle();
        let (pivot, way, middle) = (deck.at(PIVOT), unit(degrees_at(share) + lean), deck.at(MIDDLE));
        let at = (pivot.0 + way.0 * reach * deck.u, pivot.1 + way.1 * reach * deck.u);
        (at.0 - middle.0).hypot(at.1 - middle.1) / deck.radius()
    }

    #[test]
    fn the_needle_goes_from_the_rim_to_the_label() {
        let deck = Deck::new(1240.0, 800.0);
        assert!((needle_at(&deck, 0.0) - 0.94).abs() < 0.002, "{}", needle_at(&deck, 0.0));
        assert!((needle_at(&deck, 1.0) - (ART + 0.075)).abs() < 0.002);
        assert!(needle_at(&deck, 0.5) < 0.9 && needle_at(&deck, 0.5) > 0.65);
        assert!((share_at(degrees_at(0.37)) - 0.37).abs() < 1e-4);
    }

    #[test]
    fn dragging_the_arm_follows_the_pointer_and_stops_at_the_ends() {
        let deck = Deck::new(1240.0, 800.0);
        let pivot = deck.at(PIVOT);
        let on = |degrees: f32| (pivot.0 + unit(degrees).0 * 400.0, pivot.1 + unit(degrees).1 * 400.0);
        let start = degrees_at(0.2);
        let away = start - deck.degrees(on(start + 2.0));
        assert!((share_at(swung(&deck, away, on(degrees_at(0.6) + 2.0))) - 0.6).abs() < 1e-3);
        assert_eq!(share_at(swung(&deck, away, on(start + 80.0))), 1.0);
        assert_eq!(share_at(swung(&deck, away, on(start - 80.0))), 0.0);
    }

    #[test]
    fn the_arm_can_be_grabbed_and_the_record_fits() {
        for (w, h) in [(1240.0, 800.0), (1920.0, 1080.0), (900.0, 900.0), (1100.0, 540.0)] {
            let deck = Deck::new(w, h);
            let (pivot, way) = (deck.at(PIVOT), unit(degrees_at(0.2)));
            let on = (pivot.0 + way.0 * deck.u * 0.5, pivot.1 + way.1 * deck.u * 0.5);
            assert!(deck.on_arm(on, degrees_at(0.2)) && !deck.on_arm((on.0 + 60.0, on.1), degrees_at(0.2)));
            assert!(deck.top >= -0.01 && deck.top + deck.u * SIZE <= h + 0.01 && deck.at((0.985, 0.0)).0 < deck.edge());
        }
    }
}
