use super::effect_pictures::{dashes, dot, ring, trace, bend, Point, STAGE};
use super::stage::{Room, Thing, AMBIENCE, SUB, YOU};
use crate::gfx::{Color, Fill, Rect, Scene};
use crate::theme::font;
use crate::ui::Painter;

pub(super) const YAW: f32 = -28.0;
pub(super) const PITCH: f32 = 24.0;
const FAR: f32 = 3.4;
const HEAD: f32 = 0.085;

pub(super) const COLORS: [Color; 6] =
    [Color::hex(0xf2d46b), Color::hex(0xf2a46b), Color::hex(0x6bbaf2), Color::hex(0xf28ba8), Color::hex(0x6bd9c4), Color::hex(0xb98cf2)];

#[derive(Clone, Copy)]
pub(super) struct Seen {
    pub at: Point,
    depth: f32,
    scale: f32,
}

#[derive(Clone, Copy)]
pub(super) struct View {
    half: [f32; 3],
    yaw: (f32, f32),
    pitch: (f32, f32),
    middle: Point,
    focal: f32,
}

impl View {
    pub fn new(r: Rect, [w, d, h]: [f32; 3], yaw: f32, pitch: f32) -> Self {
        let unit = 2.0 / w.max(d).max(h);
        let half = [w / 2.0 * unit, h / 2.0 * unit, d / 2.0 * unit];
        let radius = half.iter().map(|x| x * x).sum::<f32>().sqrt();
        let focal = r.w.min(r.h) / 2.0 * 1.08 * (FAR * FAR - radius * radius).max(0.1).sqrt() / radius;
        Self { half, yaw: yaw.to_radians().sin_cos(), pitch: pitch.to_radians().sin_cos(), middle: (r.x + r.w / 2.0, r.y + r.h / 2.0), focal }
    }

    fn world(&self, at: [f32; 3]) -> [f32; 3] {
        [at[0] * self.half[0], (at[1] - 0.5) * 2.0 * self.half[1], at[2] * self.half[2]]
    }

    pub fn see(&self, at: [f32; 3]) -> Seen {
        self.see_world(self.world(at))
    }

    fn see_world(&self, [x, y, z]: [f32; 3]) -> Seen {
        let ((ys, yc), (ps, pc)) = (self.yaw, self.pitch);
        let (x1, z1) = (x * yc + z * ys, z * yc - x * ys);
        let (y2, z2) = (y * pc + z1 * ps, z1 * pc - y * ps);
        let depth = z2 + FAR;
        let k = self.focal / depth;
        Seen { at: (self.middle.0 + x1 * k, self.middle.1 - y2 * k), depth, scale: FAR / depth }
    }

    fn back(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let ((ys, yc), (ps, pc)) = (self.yaw, self.pitch);
        let (y1, z1) = (y * pc - z * ps, y * ps + z * pc);
        [x * yc - z1 * ys, y1, x * ys + z1 * yc]
    }

    pub fn on_level(&self, at: Point, y: f32) -> Option<(f32, f32)> {
        let level = self.world([0.0, y, 0.0])[1];
        let eye = self.back([0.0, 0.0, -FAR]);
        let ray = self.back([(at.0 - self.middle.0) / self.focal, (self.middle.1 - at.1) / self.focal, 1.0]);
        let t = (level - eye[1]) / ray[1];
        (ray[1].abs() > 1e-4 && t > 0.0).then(|| ((eye[0] + ray[0] * t) / self.half[0], (eye[2] + ray[2] * t) / self.half[2]))
    }

    pub fn tall(&self, at: [f32; 3]) -> f32 {
        let (a, b) = (self.see(at).at, self.see([at[0], at[1] + 0.5, at[2]]).at);
        ((a.0 - b.0).hypot(a.1 - b.1) * 2.0).max(1.0)
    }

    fn pixels(&self, seen: Seen, size: f32) -> f32 {
        self.focal * size / seen.depth
    }
}

pub(super) struct Look<'a> {
    pub picked: Option<i32>,
    pub on: f32,
    pub small: bool,
    pub levels: [f32; 6],
    pub names: &'a [String],
}

fn glow(scene: &mut Scene, at: Point, radius: (f32, f32), color: Color, alpha: f32) {
    let inner = color.with_alpha(alpha);
    let fill = Fill::Radial { center: at, radius, inner, outer: color.with_alpha(0.0), eased: false };
    scene.fill(Rect::new(at.0 - radius.0, at.1 - radius.1, radius.0 * 2.0, radius.1 * 2.0), 0.0, fill);
}

pub(super) fn draw(p: &mut Painter<'_>, view: &View, room: &Room, look: &Look<'_>) {
    walls(p.scene, view, look.on);
    let picked = look.picked.filter(|_| !look.small);
    if let Some((at, color)) = picked.and_then(|key| Some((room.spot(key)?, room.thing(key).map_or(Color::WHITE, |t| COLORS[t.kind])))) {
        let line = color.with_alpha(0.3);
        for (a, b) in [([-1.0, 0.0, at[2]], [1.0, 0.0, at[2]]), ([at[0], 0.0, -1.0], [at[0], 0.0, 1.0])] {
            dashes(p.scene, view.see(a).at, view.see(b).at, (4.0, 5.0), 1.0, line);
        }
    }
    facing(p.scene, view, room, look.on);
    let mut order: Vec<(f32, Option<usize>)> = room.things.iter().enumerate().map(|(i, t)| (view.see(t.at).depth, Some(i))).collect();
    order.push((view.see(room.you.at).depth, None));
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, which) in order {
        match which {
            Some(i) => thing(p.scene, view, room, &room.things[i], look),
            None => head(p.scene, view, room, picked == Some(YOU), look),
        }
    }
    names(p, view, room, look);
}

fn names(p: &mut Painter<'_>, view: &View, room: &Room, look: &Look<'_>) {
    let mut all: Vec<(&Thing, &String)> = room.things.iter().zip(look.names).collect();
    all.sort_by_key(|(it, _)| Some(it.id) != look.picked);
    let mut taken: Vec<Rect> = Vec::new();
    for (it, name) in all {
        let seen = view.see(it.at);
        let alpha = if room.silent(it) { 0.35 } else { 1.0 } * (0.55 + 0.45 * look.on);
        let style = font(11.0, Color::WHITE.with_alpha(0.85 * alpha));
        let (w, h) = p.text.measure(name, &style);
        let r = 7.0 * seen.scale;
        let spots = [r + 6.0, -r - 7.0 - h].map(|dy| Rect::new(seen.at.0 - w / 2.0, seen.at.1 + dy, w, h));
        let free = spots.into_iter().find(|s| taken.iter().all(|t| t.intersect(s).is_empty()));
        if let Some(spot) = free {
            p.scene.text(p.text, name, spot.x, spot.y, &style);
            taken.push(spot);
        }
    }
}

fn walls(scene: &mut Scene, view: &View, on: f32) {
    let grid = Color::WHITE.with_alpha(0.035 + 0.03 * on);
    for i in 0..5 {
        let t = i as f32 * 0.5 - 1.0;
        scene.line(view.see([t, 0.0, -1.0]).at, view.see([t, 0.0, 1.0]).at, 1.0, grid);
        scene.line(view.see([-1.0, 0.0, t]).at, view.see([1.0, 0.0, t]).at, 1.0, grid);
    }
    let side = |i: usize, bit: usize| if i & bit == 0 { -1.0 } else { 1.0 };
    let corners: [Seen; 8] = std::array::from_fn(|i| view.see([side(i, 1), if i & 4 == 0 { 0.0 } else { 1.0 }, side(i, 2)]));
    let last = corners.iter().map(|c| c.depth).fold(0.0, f32::max);
    for a in 0..8 {
        for bit in [1, 2, 4] {
            let b = a | bit;
            if a != b {
                let behind = corners[a].depth == last || corners[b].depth == last;
                let alpha = if behind { 0.18 } else { 0.34 } * (0.6 + 0.4 * on);
                scene.line(corners[a].at, corners[b].at, 1.0, Color::WHITE.with_alpha(alpha));
            }
        }
    }
}

fn facing(scene: &mut Scene, view: &View, room: &Room, on: f32) {
    let at = view.world([room.you.at[0], 0.0, room.you.at[2]]);
    let start = view.see_world(at);
    for step in -20..=20 {
        let angle = (room.you.yaw + step as f32 * 1.2).to_radians();
        for part in 1..=4 {
            let reach = 0.55 * part as f32 / 4.0;
            let end = view.see_world([at[0] + angle.sin() * reach, at[1], at[2] + angle.cos() * reach]);
            scene.line(start.at, end.at, 1.6, Color::WHITE.with_alpha(0.012 * (0.5 + 0.5 * on)));
        }
    }
}

fn stem(scene: &mut Scene, view: &View, at: [f32; 3], color: Color, alpha: f32) {
    let (top, floor) = (view.see(at), view.see([at[0], 0.0, at[2]]));
    let wide = 9.0 * floor.scale;
    glow(scene, floor.at, (wide, wide * (0.2 + 0.7 * view.pitch.0.abs())), color, 0.4 * alpha);
    dashes(scene, floor.at, top.at, (3.0, 4.0), 1.0, color.with_alpha(0.36 * alpha));
}

fn thing(scene: &mut Scene, view: &View, room: &Room, it: &Thing, look: &Look<'_>) {
    let color = COLORS[it.kind];
    let level = look.levels[it.kind] * look.on;
    let alpha = if room.silent(it) { 0.35 } else { 1.0 } * (0.55 + 0.45 * look.on);
    let seen = view.see(it.at);
    stem(scene, view, it.at, color, alpha);
    if it.kind == AMBIENCE {
        let wide = room.metres()[0];
        let spread = it.width * (wide * 0.35).min(3.0) / (wide / 2.0);
        let ends = [-spread, spread].map(|s| view.see([(it.at[0] + s).clamp(-1.0, 1.0), it.at[1], it.at[2]]).at);
        scene.line(ends[0], ends[1], 1.5, color.with_alpha(0.3 * alpha));
        ends.iter().for_each(|end| dot(scene, *end, 2.5 * seen.scale, color.with_alpha(0.5 * alpha)));
    }
    let r = if look.small { 4.0 } else { 7.0 } * seen.scale * (1.0 + 0.6 * level);
    let halo = r * (2.4 + 1.4 * level);
    glow(scene, seen.at, (halo, halo), color, 0.42 * alpha);
    let solid = STAGE.lerp(color, alpha);
    if it.kind == SUB {
        scene.fill(Rect::new(seen.at.0 - r, seen.at.1 - r, r * 2.0, r * 2.0), r * 0.4, solid);
    } else {
        dot(scene, seen.at, r, solid);
    }
    dot(scene, (seen.at.0 - r * 0.3, seen.at.1 - r * 0.3), r * 0.32, Color::WHITE.with_alpha(0.55 * alpha));
    if look.picked == Some(it.id) && !look.small {
        ring(scene, seen.at, r + 4.0, 1.5, Color::WHITE.with_alpha(0.9));
    }
}

fn head(scene: &mut Scene, view: &View, room: &Room, picked: bool, look: &Look<'_>) {
    let alpha = 0.7 + 0.3 * look.on;
    stem(scene, view, room.you.at, Color::WHITE, alpha);
    let at = view.world(room.you.at);
    let middle = view.see_world(at);
    let size = if look.small { HEAD * 0.8 } else { HEAD };
    let radius = view.pixels(middle, size).max(if look.small { 5.0 } else { 10.0 });
    let (sin, cos) = room.you.yaw.to_radians().sin_cos();
    let part = |front: f32, right: f32, up: f32| {
        view.see_world([at[0] + (sin * front + cos * right) * size, at[1] + up * size, at[2] + (cos * front - sin * right) * size])
    };
    let cup = STAGE.lerp(Color::hex(0xe5e5ea), alpha);
    let ink = Color::hex(0x1c1c1e);
    let mut parts = vec![(part(0.0, -1.02, 0.0), 0.36, cup), (part(0.0, 1.02, 0.0), 0.36, cup), (part(1.02, 0.0, -0.05), 0.2, STAGE.lerp(Color::hex(0xf2c6b4), alpha))];
    if !look.small {
        parts.extend([(part(0.86, -0.36, 0.22), 0.1, ink), (part(0.86, 0.36, 0.22), 0.1, ink)]);
    }
    let mut show = |scene: &mut Scene, behind: bool| {
        for (seen, share, color) in parts.iter().filter(|(seen, ..)| (seen.depth > middle.depth) == behind) {
            dot(scene, seen.at, radius * share, *color);
        }
    };
    show(scene, true);
    let light = (middle.at.0 - radius * 0.35, middle.at.1 - radius * 0.4);
    let (bright, dark) = (STAGE.lerp(Color::hex(0xf7f7f9), alpha), STAGE.lerp(Color::hex(0x8e8e96), alpha));
    let shade = Fill::Radial { center: light, radius: (radius * 1.7, radius * 1.7), inner: bright, outer: dark, eased: false };
    scene.fill(Rect::new(middle.at.0 - radius, middle.at.1 - radius, radius * 2.0, radius * 2.0), radius, shade);
    show(scene, false);
    let (left, right, top) = (part(0.0, -1.02, 0.25).at, part(0.0, 1.02, 0.25).at, part(0.0, 0.0, 1.25).at);
    let over = (top.0 * 2.0 - (left.0 + right.0) / 2.0, top.1 * 2.0 - (left.1 + right.1) / 2.0);
    trace(scene, &bend(left, over, right, 14), (radius * 0.16).max(1.5), STAGE.lerp(Color::WHITE, 0.9 * alpha));
    if picked {
        ring(scene, middle.at, radius + 6.0, 1.5, Color::WHITE.with_alpha(0.9));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_on_the_floor_comes_back_to_itself() {
        let view = View::new(Rect::new(10.0, 20.0, 572.0, 420.0), [5.0, 6.5, 3.0], -40.0, 30.0);
        for at in [[0.3, 0.0, -0.5], [-0.8, 0.4, 0.9]] {
            let (x, z) = view.on_level(view.see(at).at, at[1]).unwrap();
            assert!((x - at[0]).abs() < 1e-3 && (z - at[2]).abs() < 1e-3, "{x} {z}");
        }
        assert!(view.see([0.0, 0.0, 0.0]).at.1 > view.see([0.0, 1.0, 0.0]).at.1);
    }
}
