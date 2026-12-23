use super::cover_fade;
use super::effect_pictures::{dot, trace, Point};
use super::floating::{sung_up_to, tidy};
use super::player::{clock, transport_row, Stage, LYRICS_FROM};
use super::settings_prefs::{pref_f32, set_pref};
use super::visualizer::{from_hue, hue, tones_of};
use super::{lyrics, Shell};
use crate::gfx::{Align, Color, Fill, GlyphLook, ImageId, Layer, Rect, Scene, TextSystem};
use crate::i18n::{long_date, wall_clock};
use crate::theme::{bold, font, TEXT};
use crate::ui::{col, div, id, row, text_raw, Curve, Ui};
use std::f32::consts::{PI, TAU};

const INK: Color = Color::rgba(0.945, 0.925, 0.925, 1.0);

pub(super) struct Poster {
    u: f32,
    h: f32,
}

impl Poster {
    pub fn new(w: f32, h: f32) -> Self {
        Self { u: (h * 1.02).min(w * 0.5), h }
    }

    fn middle(&self) -> Point {
        (self.u * 0.04, self.u * 0.3)
    }

    fn radius(&self) -> f32 {
        self.u * 0.953
    }

    fn rim(&self) -> f32 {
        self.radius() + 13.0
    }

    fn ends(&self) -> (f32, f32) {
        let turn = |y: f32| ((y - self.middle().1) / self.rim()).clamp(-0.98, 0.98).asin();
        (turn(16.0), turn(self.h - 188.0))
    }

    fn spot(&self, angle: f32, r: f32) -> Point {
        let (x, y) = self.middle();
        (x + angle.cos() * r, y + angle.sin() * r)
    }

    fn away(&self, p: Point) -> f32 {
        let (x, y) = self.middle();
        (p.0 - x).hypot(p.1 - y)
    }

    fn on_rim(&self, p: Point) -> bool {
        let (from, to) = self.ends();
        (self.away(p) - self.rim()).abs() < 20.0 && (from - 0.05..to + 0.05).contains(&self.angle(p))
    }

    fn angle(&self, p: Point) -> f32 {
        let (x, y) = self.middle();
        (p.1 - y).atan2(p.0 - x)
    }

    fn share(&self, p: Point) -> f32 {
        let (from, to) = self.ends();
        ((self.angle(p) - from) / (to - from)).clamp(0.0, 1.0)
    }

    pub fn near(&self, x: f32, y: f32) -> bool {
        self.away((x, y)) < self.rim() + 24.0 || (x < self.u && y > self.h - 200.0)
    }
}

#[derive(Clone, Copy, Default)]
struct Scrub {
    held: bool,
    landed: Option<(f32, f32)>,
}

fn landing(scrub: &mut Scrub, share: f32, now: f32) -> f32 {
    if scrub.landed.is_some_and(|(to, until)| now > until || (to - share).abs() < 0.004) {
        scrub.landed = None;
    }
    scrub.landed.map_or(share, |l| l.0)
}

pub(super) fn poster(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, stage: &Stage, poster: &Poster) {
    let Stage { w, h, url, song, anim, controls_vis, .. } = *stage;
    let (area, now, playing) = (id("fp-poster"), ui.time(), shell.playing());
    let duration = shell.duration();
    let share = if duration > 0.0 { (shell.position() / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let (origin, pointer) = (ui.gesture_origin(area), ui.input.pointer);
    let (dragging, let_go, clicked) = (ui.dragging(area), ui.released_from(area), ui.clicked(area));
    let mut scrub = *ui.memory::<Scrub>(id("fp-poster-scrub"));
    let mut shown = landing(&mut scrub, share, now);
    let grabbed = origin.is_some_and(|p| poster.on_rim(p)) && duration > 0.0;
    if let Some(p) = pointer.filter(|_| grabbed && (dragging || let_go || clicked)) {
        shown = poster.share(p);
        if let_go || clicked {
            scrub.landed = Some((shown, now + 1.2));
            shell.seek(f64::from(shown) * duration);
        }
    } else if clicked && origin.zip(pointer).is_some_and(|(a, b)| poster.away(a) < poster.radius() && poster.away(b) < poster.radius()) {
        shell.toggle_play();
    }
    scrub.held = dragging && grabbed;
    *ui.memory::<Scrub>(id("fp-poster-scrub")) = scrub;

    scene.fill(Rect::new(0.0, 0.0, w, h), 0.0, Color::BLACK.with_alpha(0.2));
    let ((x, y), r) = (poster.middle(), poster.radius());
    let disc = Rect::new(x - r, y - r, r * 2.0, r * 2.0);
    scene.soft(disc.translate(0.0, 14.0), r, 60.0, Color::BLACK.with_alpha(0.4));
    let side = poster.u.max(y + r);
    let still = cover_fade::cover(ui, id("fp-cover"), url, anim, |u| shell.images.get(&shell.backend, u, side, side, scene.scale()));
    let left = (x + r - side) * 0.5;
    let uv = [(disc.x - left) / side, disc.y / side, (disc.right() - left) / side, disc.bottom() / side];
    if still.gap() > 0.001 {
        scene.fill(disc, r, Color::hex(0x202226));
    }
    still.draw_uv(scene, disc, uv, r, 1.0);
    let live = shell.yt_video_image.or(shell.canvas_image);
    let live_fade = ui.flag(crate::ui::sub(id("fp-canvas-fade"), song), live.is_some(), if anim { 0.45 } else { 0.0 });
    if let Some(live) = live.filter(|_| live_fade > 0.001) {
        scene.image_uv(live, disc, uv, r, live_fade);
    }
    scene.fill(disc, r, Fill::Radial { center: (x, y), radius: (r, r), inner: Color::BLACK.with_alpha(0.0), outer: Color::BLACK.with_alpha(0.26), eased: true });
    let foot = h - 250.0;
    scene.fill(disc, r, Fill::Linear { from: (0.0, foot), to: (0.0, h), start: Color::BLACK.with_alpha(0.0), end: Color::BLACK.with_alpha(0.72) });

    shell.visual.hear(shell.player.tap().filter(|_| playing), shell.images.grid(url), ui.dt().min(0.05));
    if playing {
        ui.keep_moving();
    }
    let (from, to) = poster.ends();
    let count = ((to - from) * poster.rim() / 9.0) as usize;
    let tones = shell.visual.colours();
    for k in 0..count {
        let t = (k as f32 + 0.5) / count as f32;
        let angle = from + (to - from) * t;
        let level = shell.visual.level_at((1.0 - t) * 0.95);
        let reach = 9.0 + 4.0 + 42.0 * level;
        let ink = tones[0].lerp(tones[1], t).lerp(Color::WHITE, 0.35).with_alpha(0.16 + 0.5 * level);
        scene.line(poster.spot(angle, poster.rim() + 9.0), poster.spot(angle, poster.rim() + reach), 3.0, ink);
    }
    let arc = |a: f32, b: f32| -> Vec<Point> {
        let steps = (((b - a).abs() * poster.rim() / 7.0) as usize).max(1);
        (0..=steps).map(|k| poster.spot(a + (b - a) * k as f32 / steps as f32, poster.rim())).collect()
    };
    let near = pointer.is_some_and(|p| ui.hovered(area) && poster.on_rim(p));
    let lit = ui.anim(id("fp-poster-lit"), if near || scrub.held { 1.0 } else { 0.0 }, 0.2, Curve::Ios);
    let head = from + (to - from) * shown;
    scene.push_layer(Layer::new(Rect::new(0.0, 0.0, w, h)).opacity(0.26));
    trace(scene, &arc(from, to), 4.0 + 2.0 * lit, Color::WHITE);
    scene.pop_layer();
    trace(scene, &arc(from, head), 4.0 + 2.0 * lit, Color::WHITE);
    dot(scene, poster.spot(head, poster.rim()), 5.0 + 4.0 * lit, Color::WHITE);
    ui.render(scene, text_system, div().id(area).w_full().h_full(), Rect::new(0.0, 0.0, (r + x + 60.0).min(w * LYRICS_FROM), h));

    let (title, artist) = names(shell);
    let time = format!("{} / {}", clock(f64::from(shown) * duration), clock(duration));
    let keys = transport_row(shell, ui).opacity(controls_vis * controls_vis).offset(0.0, 12.0 * (1.0 - controls_vis));
    let words = col()
        .w_full()
        .gap(3.0)
        .offset(0.0, 62.0 * (1.0 - controls_vis))
        .child(super::module_theme::title_effect(shell, ui))
        .child(text_raw(title, bold(30.0, TEXT).tracking(-0.03).lines(1)))
        .child(text_raw(format!("{artist}   {time}"), font(15.0, Color::WHITE.with_alpha(0.72)).lines(1)))
        .child(row().margin(12.0, 0.0, 0.0, 0.0).child(keys));
    ui.render(scene, text_system, words, Rect::new(30.0, h - 158.0, poster.u - 40.0, 150.0));
}

fn names(shell: &Shell) -> (String, String) {
    shell.current.as_ref().map_or_else(
        || (crate::i18n::tr_str("Nothing playing").to_string(), crate::i18n::tr_str("Pick a song").to_string()),
        |s| (s.title.clone(), s.artist_names()),
    )
}

fn tone(seed: Color, light: f32) -> Color {
    let (h, s, v) = hue(seed);
    let l = v * (1.0 - s * 0.5);
    let own = if l <= 0.0 || l >= 1.0 { 0.0 } else { (v - l) / l.min(1.0 - l) };
    let sat = (own * 0.42).clamp(0.06, 0.24);
    let v = light + sat * light.min(1.0 - light);
    from_hue(h, 2.0 * (1.0 - light / v), v)
}

#[derive(Default)]
struct Turn {
    line: usize,
    song: crate::ui::Id,
    since: f32,
}

fn sung(shell: &Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, place: Rect, size: f32, align: Align, lines: usize) {
    let now = shell.lyrics_clock();
    let Some((line, at, _)) = lyrics::sung_and_coming(shell.shown_lyrics(), now) else { return };
    let shown = tidy(&line.text);
    let song = id(shell.current.as_ref().map_or("", |s| s.id.as_str()));
    let time = ui.time();
    let turn = ui.memory::<Turn>(id("fp-sung"));
    if turn.line != at || turn.song != song {
        *turn = Turn { line: at, song, since: time };
    }
    let t = Curve::Ios.at(((time - turn.since) / 0.45).clamp(0.0, 1.0));
    if t < 1.0 {
        ui.keep_moving();
    }
    let head = if now < line.time { Some(0.0) } else { sung_up_to(line, &shown, now) };
    let style = bold(size, INK).line_height(1.1).tracking(-0.04).wrap(place.w).lines(lines).align(align);
    let tall = text_system.layout(&shown, &style, scene.scale()).height;
    let y = place.y + (place.h - tall).max(0.0) * 0.5 + 22.0 * (1.0 - t);
    scene.push_opacity(t.max(0.002));
    scene.text_glyphs(text_system, &shown, place.x, y, &style, |g| {
        let lit = head.map_or(1.0, |head| ((head - g.start as f32) / 1.5).clamp(0.0, 1.0));
        GlyphLook::plain(INK.with_alpha(0.4 + 0.6 * lit))
    });
    scene.pop_opacity();
}

pub(super) fn timeline(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, stage: &Stage) {
    let Stage { w, h, url, anim, controls_vis, .. } = *stage;
    let area = id("fp-timeline");
    let now = ui.time();
    let duration = shell.duration();
    let share = if duration > 0.0 { (shell.position() / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let size = (w * 0.15).clamp(70.0, 240.0).min(h * 0.32);
    let style = bold(size, INK).line_height(1.0).tracking(-0.055).lines(1);
    let total = clock(duration);
    let wide = text_system.layout(&total, &style, scene.scale()).width;
    let (lo, hi) = (30.0 + wide + 14.0, w - 88.0 - wide - 14.0);
    let hi = hi.max(lo + 1.0);
    let mut scrub = *ui.memory::<Scrub>(id("fp-timeline-scrub"));
    let mut shown = landing(&mut scrub, share, now);
    let (dragging, done) = (ui.dragging(area), ui.released_from(area) || ui.clicked(area));
    if let Some((x, _)) = ui.input.pointer.filter(|_| duration > 0.0 && (dragging || done)) {
        shown = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
        if done {
            scrub.landed = Some((shown, now + 1.2));
            shell.seek(f64::from(shown) * duration);
        }
    }
    *ui.memory::<Scrub>(id("fp-timeline-scrub")) = scrub;
    let line = lo + (hi - lo) * shown;

    let seed = shell.images.grid(url).map_or(Color::hex(0x5b6470), |g| tones_of(g)[0]);
    let kept = ui.memory::<Option<Color>>(id("fp-timeline-seed"));
    let seed = kept.map_or(seed, |old| if anim { old.lerp(seed, 0.08) } else { seed });
    *kept = Some(seed);
    let full = Rect::new(0.0, 0.0, w, h);
    scene.fill(full, 0.0, tone(seed, 0.27));
    scene.fill(Rect::new(0.0, 0.0, line, h), 0.0, tone(seed, 0.43));
    scene.fill(full, 0.0, Fill::Radial { center: (w * 0.15, h * 0.05), radius: (w * 0.9, w * 0.9), inner: Color::WHITE.with_alpha(0.1), outer: Color::WHITE.with_alpha(0.0), eased: false });
    scene.fill(full, 0.0, Fill::Linear { from: (0.0, h * 0.55), to: (0.0, h), start: Color::BLACK.with_alpha(0.0), end: Color::BLACK.with_alpha(0.16) });
    scene.fill(Rect::new(line - 1.0, 0.0, 2.0, h), 0.0, INK.with_alpha(0.55));
    ui.render(scene, text_system, div().id(area).w_full().h_full(), full);

    let foot = h - 22.0 - size;
    let played = clock(f64::from(shown) * duration);
    let long = text_system.layout(&played, &style, scene.scale()).width;
    scene.text(text_system, &played, line - long - 14.0, foot, &style);
    let rest = bold(size, INK.with_alpha(0.72)).line_height(1.0).tracking(-0.055).lines(1);
    scene.text(text_system, &total, line + 14.0, foot, &rest);

    let art = cover_fade::cover(ui, id("fp-cover"), url, anim, |u| shell.images.get(&shell.backend, u, 84.0, 84.0, scene.scale()));
    let icon = Rect::new(30.0, 86.0, 84.0, 84.0);
    scene.fill(icon, 22.0, Color::WHITE.with_alpha(0.1));
    art.draw(scene, icon, 22.0, 1.0);
    let (title, artist) = names(shell);
    let words = col()
        .h_full()
        .justify_center()
        .gap(3.0)
        .child(text_raw(title, bold(22.0, INK).tracking(-0.02).lines(1)))
        .child(text_raw(artist, font(16.0, INK.with_alpha(0.66)).lines(1)));
    ui.render(scene, text_system, words, Rect::new(130.0, 86.0, w * 0.5, 84.0));
    let keys = row().w_full().justify_end().opacity(0.35 + 0.65 * controls_vis).child(transport_row(shell, ui));
    ui.render(scene, text_system, keys, Rect::new(w - 420.0, 102.0, 390.0, 54.0));
    let room = Rect::new(30.0, 190.0, w * 0.82, (foot - 200.0).max(60.0));
    sung(shell, ui, scene, text_system, room, (w * 0.044).clamp(28.0, 74.0), Align::Left, 3);
}

pub(super) const FACES: usize = 3;
const FACE: &[&str] = &["nowPlaying", "clockFace"];

pub(super) fn clock_face(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, stage: &Stage) {
    let Stage { w, h, url, anim, controls_vis, .. } = *stage;
    let area = id("fp-clock");
    let mut face = pref_f32(&shell.settings, FACE, 0.0) as usize % FACES;
    if ui.clicked(area) {
        face = (face + 1) % FACES;
        set_pref(&mut shell.settings, FACE, serde_json::json!(face));
        shell.backend.update_settings(shell.settings.clone());
    }
    let full = Rect::new(0.0, 0.0, w, h);
    scene.fill(full, 0.0, Color::BLACK);
    ui.render(scene, text_system, div().id(area).w_full().h_full(), full);
    let time = wall_clock();
    let date = long_date(&time);
    let seed = shell.images.grid(url).map_or(Color::WHITE, |g| tones_of(g)[0]);
    let main = seed.lerp(Color::WHITE, 0.82);
    let soft = seed.lerp(Color::WHITE, 0.6).with_alpha(0.62);
    let grain = scene.scale();
    let room = h - 170.0;
    let digits = |size: f32, ink: Color| bold(size, ink).line_height(1.0).tracking(-0.05).lines(1);
    match face {
        0 => {
            let size = (room * 0.62).min(w / 3.0);
            let shown = format!("{}:{:02}", time.shown_hour, time.minute);
            let wide = text_system.layout(&shown, &digits(size, main), grain).width;
            let (x, y) = ((w - wide) * 0.5, (room - size) * 0.5 + size * 0.1);
            scene.text(text_system, &shown, x, y, &digits(size, main));
            if let Some(half) = time.half {
                scene.text(text_system, half, x + wide + size * 0.05, y + size * 0.14, &bold(size * 0.12, soft).lines(1));
            }
            let label = bold((size * 0.115).max(17.0), soft).lines(1);
            let long = text_system.layout(&date, &label, grain).width;
            scene.text(text_system, &date, (w - long) * 0.5, y - size * 0.1, &label);
        }
        1 => {
            let size = room * 0.5;
            let (over, under) = (format!("{:02}", time.shown_hour), format!("{:02}", time.minute));
            let wide = text_system.layout("00", &digits(size, main), grain).width;
            let label = bold((size * 0.12).max(17.0), soft).lines(1);
            let long = text_system.layout(&date, &label, grain).width;
            let x = (w - wide - size * 0.24 - long) * 0.5;
            let y = (room - size * 1.76) * 0.5 + 20.0;
            scene.text(text_system, &over, x, y, &digits(size, main));
            scene.text(text_system, &under, x, y + size * 0.84, &digits(size, soft));
            scene.text(text_system, &date, x + wide + size * 0.24, y + size * 0.78, &label);
            if let Some(half) = time.half {
                scene.text(text_system, half, x + wide + size * 0.24, y + size * 0.96, &label);
            }
        }
        _ => {
            let r = room * 0.37;
            let label = bold((r * 0.13).max(17.0), soft).lines(1);
            let long = text_system.layout(&date, &label, grain).width;
            let c = ((w - long - r * 0.34) * 0.5, room * 0.5 + 14.0);
            let spot = |turn: f32, away: f32| (c.0 + (turn * TAU - PI * 0.5).cos() * away, c.1 + (turn * TAU - PI * 0.5).sin() * away);
            for i in 0..60 {
                let big = i % 5 == 0;
                let turn = i as f32 / 60.0;
                scene.line(spot(turn, r * if big { 0.84 } else { 0.92 }), spot(turn, r * 0.98), r * if big { 0.022 } else { 0.01 }, main.with_alpha(if big { 1.0 } else { 0.35 }));
            }
            let minute = (time.minute as f32 + time.second as f32 / 60.0) / 60.0;
            scene.line(c, spot((time.hour % 12) as f32 / 12.0 + minute / 12.0, r * 0.48), r * 0.055, main);
            scene.line(c, spot(minute, r * 0.74), r * 0.032, main);
            dot(scene, c, r * 0.045, main);
            dot(scene, c, r * 0.018, Color::BLACK);
            scene.text(text_system, &date, c.0 + r * 1.34, c.1 - r * 0.08, &label);
        }
    }
    let duration = shell.duration();
    let progress = if duration > 0.0 { (shell.position() / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let wide = (w - 480.0).clamp(260.0, 620.0);
    sung(shell, ui, scene, text_system, Rect::new((w - wide * 1.2) * 0.5, h - 188.0, wide * 1.2, 40.0), 21.0, Align::Center, 1);
    let art = cover_fade::cover(ui, id("fp-cover"), url, anim, |u| shell.images.get(&shell.backend, u, 58.0, 58.0, grain));
    let left = (w - wide) * 0.5;
    let icon = Rect::new(left, h - 118.0, 58.0, 58.0);
    scene.fill(icon, 13.0, Color::WHITE.with_alpha(0.08));
    art.draw(scene, icon, 13.0, 0.92);
    let (title, artist) = names(shell);
    let words = col()
        .h_full()
        .justify_center()
        .gap(2.0)
        .child(text_raw(title, bold(16.0, main).lines(1)))
        .child(text_raw(artist, font(14.0, soft).lines(1)));
    ui.render(scene, text_system, words, Rect::new(left + 72.0, h - 118.0, wide - 72.0 - 230.0 * controls_vis, 58.0));
    if controls_vis > 0.01 {
        let keys = row().w_full().h_full().align_center().justify_end().opacity(controls_vis * controls_vis).child(transport_row(shell, ui));
        ui.render(scene, text_system, keys, Rect::new(left + wide - 230.0, h - 118.0, 230.0, 58.0));
    }
    scene.fill(Rect::new(left, h - 44.0, wide, 3.0), 1.5, Color::WHITE.with_alpha(0.14));
    scene.fill(Rect::new(left, h - 44.0, wide * progress, 3.0), 1.5, main.with_alpha(0.85));
}

pub(super) fn poster_picture(scene: &mut Scene, r: Rect, cover: Option<ImageId>) {
    let side = r.h * 0.94;
    let disc = Rect::new(r.x + 8.0, r.y + (r.h - side) * 0.5, side, side);
    match cover {
        Some(c) => scene.image(c, disc, side * 0.5, 1.0),
        None => scene.fill(disc, side * 0.5, Color::hex(0x3a3a3a)),
    }
    scene.stroke(disc.outset(3.0), side * 0.5 + 3.0, 1.5, Color::WHITE.with_alpha(0.55));
}

pub(super) fn timeline_picture(scene: &mut Scene, text: &mut TextSystem, r: Rect, seed: Color) {
    scene.fill(r, 12.0, tone(seed, 0.27));
    scene.fill_corners(Rect::new(r.x, r.y, r.w * 0.52, r.h), [12.0, 0.0, 0.0, 12.0], tone(seed, 0.43));
    let style = bold(24.0, INK).tracking(-0.05).lines(1);
    let long = text.layout("1:42", &style, scene.scale()).width;
    scene.text(text, "1:42", r.x + r.w * 0.52 - long - 4.0, r.bottom() - 36.0, &style);
    scene.text(text, "3:27", r.x + r.w * 0.52 + 4.0, r.bottom() - 36.0, &bold(24.0, INK.with_alpha(0.7)).tracking(-0.05).lines(1));
    scene.fill(Rect::new(r.x + 12.0, r.y + 12.0, 18.0, 18.0), 5.0, INK.with_alpha(0.5));
}

pub(super) fn clock_picture(scene: &mut Scene, text: &mut TextSystem, r: Rect) {
    scene.fill(r, 12.0, Color::BLACK);
    let time = wall_clock();
    let shown = format!("{}:{:02}", time.shown_hour, time.minute);
    let style = bold(40.0, Color::WHITE).tracking(-0.05).line_height(1.0).lines(1);
    let wide = text.layout(&shown, &style, scene.scale()).width;
    scene.text(text, &shown, r.x + (r.w - wide) * 0.5, r.y + (r.h - 40.0) * 0.5 - 4.0, &style);
    scene.fill(Rect::new(r.x + r.w * 0.32, r.bottom() - 13.0, r.w * 0.36, 3.0), 1.5, Color::WHITE.with_alpha(0.3));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rim_goes_from_the_start_to_the_end_of_the_song() {
        for (w, h) in [(1280.0, 800.0), (1920.0, 1080.0), (1000.0, 640.0)] {
            let poster = Poster::new(w, h);
            let (from, to) = poster.ends();
            assert!(poster.radius() + poster.middle().0 < w * LYRICS_FROM, "{w}");
            for share in [0.0, 0.3, 0.8, 1.0] {
                let spot = poster.spot(from + (to - from) * share, poster.rim());
                assert!(poster.on_rim(spot) && (poster.share(spot) - share).abs() < 0.001);
                assert!(spot.1 > 0.0 && spot.1 < h);
            }
            assert!(!poster.on_rim(poster.middle()));
        }
    }

    #[test]
    fn quiet_tones_keep_their_lightness() {
        for seed in [0xff0000, 0x00ff80, 0x222222, 0xffffff, 0x000000] {
            let c = tone(Color::hex(seed), 0.3);
            let (top, low) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
            assert!(((top + low) * 0.5 - 0.3).abs() < 0.01, "{seed:x}");
        }
    }
}
