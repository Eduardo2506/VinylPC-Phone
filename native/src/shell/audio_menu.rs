use super::effect_pictures::{bend, dot, ring, trace, Beat, Point};
use super::effects::active;
use super::settings_prefs::{pref_bool, pref_str};
use super::{equalizer, settings_sound, Shell};
use crate::gfx::{Color, Rect, Scene};
use crate::i18n::{tr, tr_str};
use crate::theme::{bold, font};
use crate::ui::{col, div, id, paint, row, sub, text, text_raw, Curve, El, Id, Painter, Spring, Ui};
use crate::widgets::{bounce, hover};

const CARD: Color = Color::hex(0x222224);
const SKETCH: Color = Color::hex(0x6a6a70);
const QUIET: Color = Color::hex(0x8a8a8e);
const GREEN: Color = Color::hex(0x8be07a);

fn frame<'a>(ui: &mut Ui, me: Id, radius: f32, sketch: El<'a>, words: El<'a>) -> El<'a> {
    let lit = hover(ui, me);
    let press = bounce(ui, me, 1.0, 0.985);
    div()
        .id(me)
        .w_full()
        .no_shrink()
        .radius(radius)
        .bg(CARD.lerp(Color::WHITE, 0.035 * lit))
        .clip()
        .scale(press)
        .child(sketch.absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0)))
        .child(words)
}

fn big<'a>(ui: &mut Ui, me: Id, title: &'static str, status: String, on: bool, sketch: El<'a>) -> El<'a> {
    let lit = ui.flag(sub(me, 5), on, 0.3);
    let mark = div().size(7.0, 7.0).radius(3.5).no_shrink().bg(Color::hex(0x5c5c63).lerp(GREEN, lit));
    let line = row().w_pct(0.6).gap(8.0).align_center().child(mark).child(text_raw(status.to_uppercase(), font(11.0, QUIET).mono().lines(1)).min_w(0.0));
    let words = col().w_full().h(134.0).pad(22.0, 24.0, 20.0, 24.0).justify_between().child(line).child(text(title, bold(30.0, Color::WHITE).tracking(-0.03).lines(1)));
    frame(ui, me, 26.0, sketch, words)
}

fn small<'a>(ui: &mut Ui, me: Id, title: &'static str, status: String, sketch: El<'a>) -> El<'a> {
    let status = text_raw(status.to_uppercase(), font(10.5, QUIET).mono().lines(1));
    let words = col().w_pct(0.7).h(76.0).justify_center().px(20.0).gap(5.0).child(text(title, bold(18.0, Color::WHITE).lines(1))).child(status);
    frame(ui, me, 20.0, sketch, words)
}

fn sliders<'a>(ui: &mut Ui, me: Id, gains: [f32; 3], on: bool, beat: Beat) -> El<'a> {
    let dt = ui.dt();
    let springs = ui.memory::<[Spring; 3]>(sub(me, 6));
    for (spring, gain) in springs.iter_mut().zip(gains) {
        spring.step(gain, 140.0, 0.6, dt);
    }
    let gains = springs.map(|s| s.x);
    let knob = SKETCH.lerp(Color::hex(0x9a9aa0), ui.flag(sub(me, 7), on, 0.3));
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let side = r.h * 1.05;
        let (x, y) = (r.right() - side * 0.78, r.y + r.h * 0.05);
        p.scene.push_turn(-14f32.to_radians(), (x + side / 2.0, y + side / 2.0));
        p.scene.stroke(Rect::new(x - 1.75, y - 1.75, side + 3.5, side + 3.5), side * 0.2, 3.5, SKETCH);
        let (top, bottom) = (y + side * 0.16, y + side * 0.84);
        for (i, gain) in gains.iter().enumerate() {
            let at = x + side * (0.25 + i as f32 * 0.22);
            let bob = if on { beat.punch * 4.0 * (beat.time * 9.0 + i as f32 * 2.0).sin() } else { 0.0 };
            let place = (at, (top + bottom) / 2.0 - gain / 12.0 * (bottom - top) / 2.0 + bob);
            p.scene.line((at, top), (at, bottom), 4.0, SKETCH);
            dot(p.scene, place, 11.0, CARD);
            ring(p.scene, place, 9.0, 4.0, knob);
        }
        p.scene.pop_turn();
    })
}

const F: [Point; 11] =
    [(0.0, 0.0), (0.62, 0.0), (0.62, 0.09), (0.1, 0.09), (0.1, 0.45), (0.5, 0.45), (0.5, 0.54), (0.1, 0.54), (0.1, 1.0), (0.0, 1.0), (0.0, 0.0)];
const X: [Point; 13] = [
    (0.0, 0.0),
    (0.12, 0.0),
    (0.38, 0.41),
    (0.64, 0.0),
    (0.76, 0.0),
    (0.44, 0.5),
    (0.76, 1.0),
    (0.64, 1.0),
    (0.38, 0.59),
    (0.12, 1.0),
    (0.0, 1.0),
    (0.32, 0.5),
    (0.0, 0.0),
];

fn letters<'a>(ui: &mut Ui, me: Id, on: bool, time: f32) -> El<'a> {
    let lit = ui.flag(sub(me, 6), on, 0.5);
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let tall = r.h * 0.74;
        let (left, top) = (r.right() - tall * 1.42, r.y + r.h * 0.17);
        let sweep = left + tall * 1.5 * ((time * 0.35).fract() * 1.6 - 0.3);
        for (shape, start) in [(&F[..], 0.0), (&X[..], 0.76)] {
            for pair in shape.windows(2) {
                let place = |at: Point| (left + (start + at.0 + (1.0 - at.1) * 0.22) * tall, top + at.1 * tall);
                let (a, b) = (place(pair[0]), place(pair[1]));
                p.scene.line(a, b, 1.6, SKETCH);
                let parts = ((a.0 - b.0).hypot(a.1 - b.1) / 6.0).ceil().max(1.0) as usize;
                for i in 0..parts {
                    let at = |t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                    let (from, to) = (at(i as f32 / parts as f32), at((i + 1) as f32 / parts as f32));
                    let near = (1.0 - ((from.0 - sweep) / 60.0).abs()).max(0.0) * 0.85 * lit;
                    if near > 0.02 {
                        p.scene.line(from, to, 1.6, SKETCH.lerp(Color::WHITE, near));
                    }
                }
            }
        }
    })
}

fn at_right(r: Rect, wide: f32, inset: f32) -> Rect {
    Rect::new(r.right() - 20.0 - wide, r.y + inset, wide, r.h - inset * 2.0)
}

fn sketch<'a>(ui: &mut Ui, me: Id, on: bool, draw: fn(&mut Scene, Rect, Color)) -> El<'a> {
    let lit = ui.anim(sub(me, 6), if on { 1.0 } else { 0.4 }, 0.4, Curve::Ease);
    paint(move |p: &mut Painter<'_>, r: Rect| draw(p.scene, r, CARD.lerp(SKETCH, lit)))
}

fn crossing(scene: &mut Scene, r: Rect, color: Color) {
    let r = at_right(r, 46.0, 20.0);
    for (from, to) in [(r.y, r.bottom()), (r.bottom(), r.y)] {
        let line: Vec<Point> = (0..=24)
            .map(|i| i as f32 / 24.0)
            .map(|t| {
                let u = 1.0 - t;
                (r.x + r.w * (1.5 * u * t * (u + t) + t * t * t), from + (to - from) * (3.0 * u * t * t + t * t * t))
            })
            .collect();
        trace(scene, &line, 2.0, color);
    }
}

fn earcups(scene: &mut Scene, r: Rect, color: Color) {
    let r = at_right(r, 44.0, 18.0);
    let (left, right, low) = (r.x + 4.0, r.right() - 4.0, r.y + r.h * 0.62);
    trace(scene, &bend((left, low), ((left + right) / 2.0, r.y - r.h * 0.62), (right, low), 18), 2.0, color);
    for x in [left - 4.0, right - 6.0] {
        scene.stroke(Rect::new(x, low - 3.0, 10.0, r.bottom() - low + 3.0), 4.0, 2.0, color);
    }
}

fn meter(scene: &mut Scene, r: Rect, color: Color) {
    let r = at_right(r, 44.0, 20.0);
    for (i, tall) in [0.35f32, 0.7, 1.0, 0.55, 0.8].into_iter().enumerate() {
        let x = r.x + 2.0 + i as f32 * 10.0;
        let half = r.h * tall / 2.0;
        scene.line((x, r.y + r.h / 2.0 - half), (x, r.y + r.h / 2.0 + half), 3.0, color);
    }
}

pub(super) fn render_menu<'a>(shell: &mut Shell, ui: &mut Ui) -> El<'a> {
    let live = shell.playing() && shell.steer.is_none();
    let beat = Beat::follow(ui, shell.player.theme_audio(), live);
    let settings = &shell.settings;
    let eq_on = pref_bool(settings, &["audioLab", "eq", "enabled"], false);
    let effects = active(settings);
    if (eq_on && live) || !effects.is_empty() {
        ui.keep_moving();
    }

    let eq = id("alab-open-eq");
    let eq_line = if eq_on { equalizer::shape_name(settings) } else { tr_str("Turned off").to_string() };
    let picture = sliders(ui, eq, equalizer::thirds(settings), eq_on, beat);
    let eq = big(ui, eq, "Equalizer", eq_line, eq_on, picture);

    let fx = id("alab-open-effects");
    let names: Vec<&str> = effects.iter().map(|(_, name)| tr_str(name)).collect();
    let fx_line = match names.len() {
        0 => tr_str("All off").to_string(),
        1 | 2 => names.join(", "),
        n => format!("{} {} {} {}", names[..2].join(", "), tr_str("and"), n - 2, tr_str("more")),
    };
    let picture = letters(ui, fx, !names.is_empty(), beat.time);
    let fx = big(ui, fx, "Audio effects", fx_line, !names.is_empty(), picture);

    let mix = id("alab-open-transition");
    let mode = pref_str(settings, &["playback", "transition"], "gapless");
    let mix_line = tr_str(match mode {
        "crossmix" => "CrossMix",
        "auto" => "Automatic",
        "crossfade" => "Manual",
        _ => "Off",
    });
    let picture = sketch(ui, mix, mix_line != tr_str("Off"), crossing);
    let mix = small(ui, mix, "Transition", mix_line.to_string(), picture);

    let ears = id("alab-open-headphones");
    let model = settings_sound::headphone_profile(settings).map(|p| p.name);
    let picture = sketch(ui, ears, model.is_some() && settings_sound::headphones_on(settings), earcups);
    let ears = small(ui, ears, "Headphones", model.unwrap_or_else(|| tr_str("Not chosen").to_string()), picture);

    let quality = id("alab-open-quality");
    let words = match settings.audio_quality.as_str() {
        "high" => "High",
        "low" => "Low",
        _ => "Auto",
    };
    let picture = sketch(ui, quality, true, meter);
    let quality = small(ui, quality, "Audio Quality", tr(words.into()).into_owned(), picture);

    let title = col()
        .margin(6.0, 0.0, 26.0, 4.0)
        .child(text_raw("Audio", bold(46.0, Color::WHITE).line_height(1.05)))
        .child(text_raw("Lab", bold(46.0, Color::WHITE).line_height(1.05)));
    col().w_full().child(title).child(col().w_full().no_shrink().gap(12.0).child(eq).child(fx).child(mix).child(ears).child(quality))
}
