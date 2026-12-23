use super::effect_pictures::Point;
use super::settings_prefs::{animations_enabled, pref_f32, set_pref};
use super::{Shell, WindowRequest};
use crate::audio::tap::{bar_hz, Spectrum, Tap, BARS};
use crate::gfx::{Color, Fill, Rect, RuntimeShader, Scene, TextSystem};
use crate::theme::{bold, font, TEXT};
use crate::ui::{col, div, icon, id, id_at, row, text, text_raw, Curve, El, Id, Ui};
use crate::widgets::{bounce, hover};
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

pub(crate) const STYLES: [&str; 6] = ["Ring", "Bars", "Waves", "Dots", "Stars", "Aurora"];
const REST: f32 = 2.8;
const NAMED: f32 = 7.0;
const REACH: f32 = 42.0;
const STARS: usize = 460;
const FIRST: usize = 3;
const LAST: usize = 52;
const TONES: [u32; 4] = [0x7a5cff, 0xff5c8a, 0x35c8ff, 0xffb14a];

#[derive(Clone, Copy)]
struct Star {
    x: f32,
    y: f32,
    z: f32,
    tone: usize,
}

pub(crate) struct Visual {
    pub open: bool,
    pub shown: f32,
    pub pinned: bool,
    style: usize,
    grew: bool,
    spectrum: Spectrum,
    owed: f32,
    ceiling: f32,
    levels: [f32; BARS],
    caps: [f32; BARS],
    low: f32,
    middle: f32,
    high: f32,
    usual: f32,
    beat: f32,
    spin: f32,
    time: f32,
    tones: [Color; 4],
    stars: Vec<Star>,
    sky: Option<Rc<RuntimeShader>>,
    pointer: Option<Point>,
    moved_at: f32,
    song: String,
    named_at: f32,
}

impl Default for Visual {
    fn default() -> Self {
        Self {
            open: false,
            shown: 0.0,
            pinned: false,
            style: 0,
            grew: false,
            spectrum: Spectrum::default(),
            owed: 0.0,
            ceiling: -20.0,
            levels: [0.0; BARS],
            caps: [0.0; BARS],
            low: 0.0,
            middle: 0.0,
            high: 0.0,
            usual: 0.0,
            beat: 0.0,
            spin: 0.0,
            time: 0.0,
            tones: TONES.map(Color::hex),
            stars: scatter(),
            sky: None,
            pointer: None,
            moved_at: 0.0,
            song: String::new(),
            named_at: 0.0,
        }
    }
}

fn chance(n: usize) -> f32 {
    let x = (n as u32).wrapping_mul(0x9E37_79B9).rotate_left(13).wrapping_mul(0x85EB_CA6B);
    (x ^ (x >> 15)) as f32 / u32::MAX as f32
}

fn scatter() -> Vec<Star> {
    (0..STARS)
        .map(|i| {
            let (angle, away) = (chance(i * 3) * TAU, 0.07 + chance(i * 3 + 1) * 0.75);
            Star { x: angle.cos() * away, y: angle.sin() * away, z: 0.05 + chance(i * 3 + 2) * 0.95, tone: i % 4 }
        })
        .collect()
}

pub(super) fn hue(c: Color) -> (f32, f32, f32) {
    let (top, bottom) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let span = top - bottom;
    if span < 1e-4 {
        return (0.0, 0.0, top);
    }
    let turn = if top == c.r {
        ((c.g - c.b) / span).rem_euclid(6.0)
    } else if top == c.g {
        (c.b - c.r) / span + 2.0
    } else {
        (c.r - c.g) / span + 4.0
    };
    (turn / 6.0, span / top, top)
}

pub(super) fn from_hue(h: f32, s: f32, v: f32) -> Color {
    let part = |n: f32| {
        let k = (n + h * 6.0).rem_euclid(6.0);
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    Color::rgba(part(5.0), part(3.0), part(1.0), 1.0)
}

pub(super) fn tones_of(grid: &[f32]) -> [Color; 4] {
    let mut seen: Vec<(f32, f32, f32)> = grid.chunks_exact(4).map(|c| hue(Color::rgba(c[0], c[1], c[2], 1.0))).collect();
    seen.sort_by(|a, b| (b.1 * b.2).total_cmp(&(a.1 * a.2)));
    let Some(first) = seen.first().copied().filter(|c| c.1 * c.2 > 0.1) else {
        return [0xffffff, 0xb9c4d6, 0x8f9bb3, 0xdfe5ef].map(Color::hex);
    };
    let apart = |a: f32, b: f32| ((a - b).abs()).min(1.0 - (a - b).abs());
    let mut hues = vec![first];
    while hues.len() < 4 {
        let far = |c: &(f32, f32, f32)| hues.iter().map(|h| apart(h.0, c.0)).fold(1.0, f32::min);
        let next = seen.iter().filter(|c| c.1 * c.2 > 0.08 && far(c) > 0.09).max_by(|a, b| (far(a) * a.1).total_cmp(&(far(b) * b.1))).copied();
        let k = hues.len() as f32;
        hues.push(next.unwrap_or(((first.0 + 0.12 * k).fract(), first.1 * 0.9, first.2)));
    }
    [0, 1, 2, 3].map(|i| from_hue(hues[i].0, hues[i].1.clamp(0.45, 0.82), hues[i].2.max(0.92)))
}

fn follow(now: &mut f32, to: f32, up: f32, down: f32, dt: f32) {
    let pull = if to > *now { up } else { down };
    *now += (to - *now) * (1.0 - (-dt * pull).exp());
}

impl Visual {
    pub fn wants_sky(&self) -> bool {
        self.open && self.sky.is_none()
    }

    pub fn give_sky(&mut self, sky: Rc<RuntimeShader>) {
        self.sky = Some(sky);
    }

    pub fn awake(&self) -> bool {
        self.time - self.moved_at < REST
    }

    pub fn hides_pointer(&self) -> bool {
        self.open && self.shown > 0.9 && !self.awake()
    }

    pub fn covers(&self) -> bool {
        self.open && self.shown > 0.999
    }

    fn step(&mut self, sound: Option<(&Tap, u32)>, dt: f32) {
        self.time += dt;
        self.owed = (self.owed + dt).min(0.05);
        while self.owed >= 1.0 / 62.0 {
            self.owed -= 1.0 / 62.0;
            self.spectrum.listen(sound);
        }
        let playing = sound.is_some();
        let tilted = |i: usize| self.spectrum.levels[i] + 3.2 * (bar_hz(i) / 1000.0).log2();
        let top = (0..BARS).map(tilted).fold(-90.0f32, f32::max);
        let mut wanted = [0.0; BARS];
        for (i, want) in wanted.iter_mut().enumerate() {
            let wave = 0.10 + 0.05 * (self.time * 1.3 + i as f32 * 0.42).sin() + 0.03 * (self.time * 2.1 - i as f32 * 0.9).sin();
            *want = if playing && top > -70.0 { ((tilted(i) - self.ceiling + REACH) / REACH).clamp(0.0, 1.0).powf(1.8) } else { wave };
        }
        self.ceiling = if top > self.ceiling { self.ceiling + (top - self.ceiling) * (1.0 - (-dt * 9.0).exp()) } else { self.ceiling - 1.6 * dt }.max(-44.0);
        for i in 0..BARS {
            let near = |k: isize| wanted[(i as isize + k).clamp(0, BARS as isize - 1) as usize];
            let smooth = (near(-2) + 2.0 * near(-1) + 4.0 * near(0) + 2.0 * near(1) + near(2)) / 10.0;
            follow(&mut self.levels[i], smooth, 26.0, 9.0, dt);
            self.caps[i] = self.levels[i].max(self.caps[i] - 0.38 * dt);
        }
        let mean = |from: f32, to: f32| {
            let picked = (0..BARS).filter(|i| (from..to).contains(&bar_hz(*i)));
            let count = picked.clone().count().max(1) as f32;
            picked.map(|i| wanted[i]).sum::<f32>() / count
        };
        let (low, middle, high) = (mean(38.0, 160.0), mean(300.0, 2500.0), mean(4000.0, 14_000.0));
        if playing && low > 0.32 && low > self.usual * 1.16 && low > self.low + 0.04 {
            self.beat = 1.0;
        }
        follow(&mut self.usual, low, 1.6, 1.6, dt);
        follow(&mut self.low, low, 22.0, 6.0, dt);
        follow(&mut self.middle, middle, 16.0, 6.0, dt);
        follow(&mut self.high, high, 20.0, 8.0, dt);
        self.beat *= (-dt * 5.0).exp();
        self.spin = (self.spin + dt * if playing { 0.32 } else { 0.05 }) % TAU;
        let speed = dt * (0.05 + 0.42 * self.low + 0.5 * self.beat);
        for (i, star) in self.stars.iter_mut().enumerate() {
            star.z -= speed;
            if star.z <= 0.05 {
                let seed = i * 7 + (self.time * 60.0) as usize;
                let (angle, away) = (chance(seed) * TAU, 0.07 + chance(seed + 1) * 0.75);
                *star = Star { x: angle.cos() * away, y: angle.sin() * away, z: 1.0, tone: star.tone };
            }
        }
    }

    fn rounded(&self) -> [f32; BARS] {
        std::array::from_fn(|i| {
            let x = i as f32 / (BARS - 1) as f32;
            let (sum, heft) = (-4..=4).fold((0.0, 0.0), |(sum, heft), k: i32| {
                let weight = (-(k * k) as f32 / 7.0).exp();
                (sum + weight * self.at(x + k as f32 / (BARS - 1) as f32), heft + weight)
            });
            sum / heft * 1.12
        })
    }

    pub fn level_at(&self, x: f32) -> f32 {
        self.at(x)
    }

    pub fn colours(&self) -> [Color; 4] {
        self.tones
    }

    pub fn hear(&mut self, sound: Option<(&Tap, u32)>, grid: Option<&[f32]>, dt: f32) {
        self.step(sound, dt);
        if let Some(wanted) = grid.map(tones_of) {
            for (now, want) in self.tones.iter_mut().zip(wanted) {
                *now = now.lerp(want, 1.0 - (-dt * 2.4).exp());
            }
        }
    }

    fn at(&self, x: f32) -> f32 {
        sampled(&self.levels, x)
    }

    fn tone(&self, x: f32) -> Color {
        let x = x.clamp(0.0, 1.0) * 3.0;
        let i = (x as usize).min(2);
        self.tones[i].lerp(self.tones[i + 1], x - i as f32)
    }

    fn sky(&self, scene: &mut Scene, w: f32, h: f32) {
        let full = Rect::new(0.0, 0.0, w, h);
        let Some(sky) = &self.sky else {
            scene.fill(full, 0.0, self.tones[0].lerp(Color::BLACK, 0.82));
            return;
        };
        let waves = self.style == 2;
        let share = if waves { 1.0 } else { 0.5 };
        let grain = scene.scale() * share;
        let mut effect = sky.effect().float2("resolution", w * grain, h * grain).float("time", self.time);
        for (name, c) in ["one", "two", "three", "four"].into_iter().zip(self.tones) {
            effect = effect.float4(name, c.r, c.g, c.b, 1.0);
        }
        effect = effect
            .float4("sound", self.low, self.middle, self.high, self.beat)
            .float("aurora", if self.style == 5 { 1.0 } else { 0.0 })
            .float("waves", if waves { 1.0 } else { 0.0 })
            .floats("levels", &self.rounded());
        scene.shader_scaled(full, effect, share);
    }

    fn ring(&self, scene: &mut Scene, w: f32, h: f32) -> (Point, f32) {
        const SPOKES: usize = 88;
        let centre = (w * 0.5, h * 0.48);
        let r = w.min(h) * 0.205 * (1.0 + 0.045 * self.beat + 0.03 * self.low);
        let glow = r * (1.5 + 0.5 * self.low);
        scene.soft(Rect::new(centre.0 - glow, centre.1 - glow, glow * 2.0, glow * 2.0), glow, r * 0.9, self.tones[0].with_alpha(0.2 + 0.25 * self.beat));
        let wide = (TAU * r * 1.08 / (SPOKES * 2) as f32 * 0.56).max(2.0);
        for side in [-1.0, 1.0] {
            for k in 0..SPOKES {
                let x = (k as f32 + 0.5) / SPOKES as f32;
                let angle = PI * 0.5 + side * x * PI + self.spin * 0.25;
                let (sin, cos) = angle.sin_cos();
                let long = r * (0.03 + 0.78 * self.at(x * 0.94));
                let (from, to) = (r * 1.09, r * 1.09 + long);
                let ink = self.tone(x);
                scene.line((centre.0 + cos * from, centre.1 + sin * from), (centre.0 + cos * to, centre.1 + sin * to), wide, ink);
            }
        }
        (centre, r)
    }

    fn bars(&self, scene: &mut Scene, w: f32, h: f32) {
        let count = ((w / 21.0) as usize).clamp(28, 96);
        let left = w * 0.06;
        let slot = (w - left * 2.0) / count as f32;
        let (wide, floor, tall) = (slot * 0.62, h * 0.72, h * 0.54);
        for i in 0..count {
            let x = i as f32 / (count - 1) as f32;
            let at = left + i as f32 * slot + (slot - wide) * 0.5;
            let high = (self.at(x) * tall).max(wide);
            let (ink, tip) = (self.tone(x), self.tone(x).lerp(Color::WHITE, 0.35));
            scene.fill(Rect::new(at, floor - high, wide, high), wide * 0.5, Fill::Linear { from: (0.0, floor - high), to: (0.0, floor), start: tip, end: ink.with_alpha(0.75) });
            let cap = floor - (sampled(&self.caps, x) * tall).max(wide) - wide * 0.9;
            scene.fill(Rect::new(at, cap, wide, (wide * 0.3).max(2.0)), 1.5, Color::WHITE.with_alpha(0.55));
            let echo = high * 0.36;
            scene.fill(Rect::new(at, floor + 7.0, wide, echo), wide * 0.5, Fill::Linear { from: (0.0, floor + 7.0), to: (0.0, floor + 7.0 + echo), start: ink.with_alpha(0.26), end: ink.with_alpha(0.0) });
        }
    }

    fn dots(&self, scene: &mut Scene, w: f32, h: f32) {
        let gap = (w / 58.0).clamp(18.0, 40.0);
        let (across, half) = ((w / gap) as usize, (h * 0.5 / gap) as usize);
        let left = (w - (across as f32 - 1.0) * gap) * 0.5;
        for i in 0..across {
            let side = (i as f32 / (across - 1).max(1) as f32 * 2.0 - 1.0).abs();
            let reach = self.at(side * 0.9) * half as f32 * 0.94;
            for k in 0..half {
                let lit = (reach - k as f32 + 0.6).clamp(0.0, 1.0);
                let r = gap * (0.055 + 0.23 * lit + 0.05 * lit * self.beat);
                let ink = if lit > 0.01 { self.tone(k as f32 / half as f32 * 0.7 + side * 0.3).with_alpha(0.2 + 0.8 * lit) } else { Color::WHITE.with_alpha(0.09) };
                let x = left + i as f32 * gap;
                for y in [h * 0.5 - (k as f32 + 0.5) * gap, h * 0.5 + (k as f32 + 0.5) * gap] {
                    scene.fill(Rect::new(x - r, y - r, r * 2.0, r * 2.0), r, ink);
                }
            }
        }
    }

    fn flight(&self, scene: &mut Scene, w: f32, h: f32) -> (Point, f32) {
        let centre = (w * 0.5, h * 0.48);
        let zoom = w.max(h) * 0.42;
        let trail = 0.012 + 0.05 * self.low + 0.06 * self.beat;
        for star in &self.stars {
            let place = |z: f32| (centre.0 + star.x / z * zoom, centre.1 + star.y / z * zoom);
            let (head, tail) = (place(star.z), place(star.z + trail));
            if head.0 < -60.0 || head.1 < -60.0 || head.0 > w + 60.0 || head.1 > h + 60.0 {
                continue;
            }
            let near = (1.0 - star.z).clamp(0.0, 1.0);
            let ink = self.tones[star.tone].lerp(Color::WHITE, 0.35);
            scene.line(tail, head, 1.4 + 4.4 * near * near, ink.with_alpha((0.3 + near) * (star.z * 9.0 - 0.4).clamp(0.0, 1.0)));
        }
        let r = w.min(h) * 0.13 * (1.0 + 0.16 * self.beat + 0.08 * self.low);
        for k in 0..3 {
            let away = r * (1.16 + 0.24 * k as f32 + 0.5 * self.at(0.08 + 0.2 * k as f32));
            scene.stroke(Rect::new(centre.0 - away, centre.1 - away, away * 2.0, away * 2.0), away, 2.5, self.tones[k].with_alpha(0.75 - 0.2 * k as f32));
        }
        (centre, r)
    }
}

fn sampled(values: &[f32; BARS], x: f32) -> f32 {
    let at = FIRST as f32 + x.clamp(0.0, 1.0) * (LAST - FIRST) as f32;
    let i = (at as usize).min(LAST - 1);
    let u = at - i as f32;
    let u = u * u * (3.0 - 2.0 * u);
    values[i] + (values[i + 1] - values[i]) * u
}

fn disc<'a>(ui: &mut Ui, me: Id, glyph: &'static str, size: f32) -> El<'a> {
    let (lit, press) = (hover(ui, me), bounce(ui, me, 1.05, 0.9));
    row().id(me).size(size, size).radius(size * 0.5).center().no_shrink().bg(Color::BLACK.with_alpha(0.34 + 0.2 * lit)).scale(press).child(icon(glyph, size * 0.37, Color::WHITE))
}

impl Shell {
    pub(crate) fn open_visual(&mut self) {
        if self.visual.open || self.current.is_none() {
            return;
        }
        self.visual.open = true;
        self.visual.style = (pref_f32(&self.settings, &["visualizer", "style"], 0.0) as usize).min(STYLES.len() - 1);
        self.visual.moved_at = self.visual.time;
        self.visual.named_at = self.visual.time;
        if !self.fullscreen && !crate::system::MOBILE {
            self.visual.grew = true;
            self.window_request = Some(WindowRequest::ToggleFullscreen);
        }
    }

    pub(crate) fn close_visual(&mut self) {
        self.visual.open = false;
        if std::mem::take(&mut self.visual.grew) && self.fullscreen {
            self.window_request = Some(WindowRequest::ExitFullscreen);
        }
    }

    pub(crate) fn show_visual(&mut self, style: usize) {
        self.visual.style = style % STYLES.len();
        self.visual.moved_at = self.visual.time;
        set_pref(&mut self.settings, &["visualizer", "style"], serde_json::json!(self.visual.style));
        self.backend.update_settings(self.settings.clone());
    }

    pub(crate) fn visual_key(&mut self, key: &str) -> bool {
        match key {
            "escape" | "v" => self.close_visual(),
            "right" => self.show_visual(self.visual.style + 1),
            "left" => self.show_visual(self.visual.style + STYLES.len() - 1),
            "f" => self.window_request = Some(WindowRequest::ToggleFullscreen),
            _ => return false,
        }
        true
    }

    pub(crate) fn preview_visual(&mut self, style: usize) {
        self.visual.open = true;
        self.visual.pinned = true;
        self.visual.style = style % STYLES.len();
    }
}

pub(super) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, h: f32) {
    let anim = animations_enabled(&shell.settings);
    let shown = ui.flag(id("visual-open"), shell.visual.open, if anim { 0.45 } else { 0.0 });
    shell.visual.shown = shown;
    if shown <= 0.001 {
        return;
    }
    if shell.current.is_none() && shell.visual.open {
        shell.close_visual();
    }
    let (stage, close, grow, hold, prev, next) = (id("visual-stage"), id("visual-close"), id("visual-grow"), id("visual-play"), id("visual-prev"), id("visual-next"));
    if ui.clicked(close) {
        shell.close_visual();
    }
    if ui.clicked(grow) {
        shell.window_request = Some(WindowRequest::ToggleFullscreen);
    }
    if ui.clicked(hold) {
        shell.toggle_play();
    }
    if ui.clicked(prev) {
        shell.previous();
    }
    if ui.clicked(next) {
        shell.next();
    }
    if ui.clicked(stage) {
        shell.show_visual(shell.visual.style + 1);
    }
    if let Some(i) = (0..STYLES.len()).find(|i| ui.clicked(id_at("visual-style", *i))) {
        shell.show_visual(i);
    }

    let playing = shell.playing();
    let (name, artist, url, song) = shell.current.as_ref().map_or_else(Default::default, |s| (s.title.clone(), s.artist_names(), s.thumbnail.clone(), s.id.clone()));
    let dt = ui.dt().min(0.05);
    let pointer = ui.input.pointer;
    let visual = &mut shell.visual;
    if pointer != visual.pointer {
        visual.pointer = pointer;
        visual.moved_at = visual.time;
    }
    if visual.song != song {
        visual.song = song;
        visual.named_at = visual.time;
    }
    visual.hear(shell.player.tap().filter(|_| playing), shell.images.grid(&url), dt);
    ui.keep_moving();

    let full = Rect::new(0.0, 0.0, w, h);
    scene.push_opacity(shown);
    let visual = &shell.visual;
    visual.sky(scene, w, h);
    let round = match visual.style {
        0 => Some(visual.ring(scene, w, h)),
        1 => {
            visual.bars(scene, w, h);
            None
        }
        3 => {
            visual.dots(scene, w, h);
            None
        }
        4 => Some(visual.flight(scene, w, h)),
        _ => None,
    };
    let spin = visual.spin;
    let side = (w.min(h) * 0.42 / 60.0).ceil() * 60.0;
    let cover = if url.is_empty() { None } else { shell.images.get(&shell.backend, &url, side, side, scene.scale()) };
    if let Some(((x, y), r)) = round {
        let place = Rect::new(x - r, y - r, r * 2.0, r * 2.0);
        match cover {
            Some(cover) => scene.image_spun(cover, place, r, spin, 1.0),
            None => scene.fill(place, r, Color::hex(0x17171b)),
        }
        scene.stroke(place, r, 2.0, Color::WHITE.with_alpha(0.22));
    }
    ui.render(scene, text_system, div().id(stage).w_full().h_full(), full);

    let visual = &shell.visual;
    let awake = ui.anim(id("visual-awake"), if visual.awake() || visual.pinned { 1.0 } else { 0.0 }, 0.4, Curve::Ios);
    let told = if visual.awake() || visual.pinned || visual.time - visual.named_at < NAMED { 1.0 } else { 0.0 };
    let told = ui.anim(id("visual-told"), told, 0.7, Curve::Ios);
    let style = visual.style;
    if told > 0.004 {
        let art = if url.is_empty() { None } else { shell.images.get(&shell.backend, &url, 60.0, 60.0, scene.scale()) };
        let place = Rect::new(28.0, h - 88.0, 60.0, 60.0);
        scene.push_opacity(told);
        if let Some(art) = art {
            scene.image(art, place, 12.0, 1.0);
        }
        let words = col()
            .h_full()
            .justify_center()
            .gap(2.0)
            .child(text_raw(name, bold(18.0, TEXT).lines(1)).max_w(w * 0.24))
            .child(text_raw(artist, font(14.0, Color::WHITE.with_alpha(0.72)).lines(1)).max_w(w * 0.24));
        ui.render(scene, text_system, words, Rect::new(102.0, h - 88.0, w * 0.25, 60.0));
        scene.pop_opacity();
    }
    if awake > 0.004 {
        scene.push_opacity(awake);
        let corner = row().gap(10.0).child(disc(ui, close, "close", 38.0)).child(disc(ui, grow, "expand", 38.0));
        ui.render(scene, text_system, corner, Rect::new(20.0, 20.0, 90.0, 38.0));
        let mut strip = row().p(4.0).gap(2.0).radius(22.0).bg(Color::BLACK.with_alpha(0.42));
        for (i, label) in STYLES.into_iter().enumerate() {
            let me = id_at("visual-style", i);
            let (lit, press) = (hover(ui, me), bounce(ui, me, 1.0, 0.96));
            let on = i == style;
            let (back, ink) = if on { (Color::WHITE, Color::BLACK) } else { (Color::WHITE.with_alpha(0.12 * lit), Color::WHITE.with_alpha(0.86)) };
            strip = strip.child(row().id(me).h(34.0).px(15.0).radius(17.0).center().no_shrink().bg(back).scale(press).child(text(label, bold(13.5, ink).lines(1))));
        }
        let wide = w >= 1100.0;
        let bar = row().w_full().justify_center().child(strip);
        ui.render(scene, text_system, bar, Rect::new(0.0, h - if wide { 79.0 } else { 140.0 }, w, 42.0));
        let keys = row()
            .w_full()
            .h_full()
            .justify_end()
            .align_center()
            .gap(10.0)
            .child(disc(ui, prev, "prev", 40.0))
            .child(disc(ui, hold, if playing { "pause" } else { "play" }, 50.0))
            .child(disc(ui, next, "next", 40.0));
        ui.render(scene, text_system, keys, Rect::new(w - 200.0, h - 83.0, 172.0, 50.0));
        scene.pop_opacity();
    }
    scene.pop_opacity();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_trip_through_hue() {
        for hex in [0xff5c8a, 0x35c8ff, 0x7a5cff, 0x12a04b, 0xffb14a] {
            let c = Color::hex(hex);
            let (h, s, v) = hue(c);
            let back = from_hue(h, s, v);
            assert!((back.r - c.r).abs() + (back.g - c.g).abs() + (back.b - c.b).abs() < 0.01, "{hex:x}");
        }
    }

    #[test]
    fn a_grey_cover_gets_light_tones_and_a_bright_one_keeps_its_own() {
        let grey = [0.4, 0.4, 0.4, 1.0].repeat(16);
        assert!(tones_of(&grey).iter().all(|c| hue(*c).1 < 0.35));
        let red = [0.9, 0.1, 0.1, 1.0].repeat(16);
        let first = hue(tones_of(&red)[0]);
        assert!(first.0 < 0.03 || first.0 > 0.97);
    }

    #[test]
    fn a_kick_makes_a_beat_and_silence_calms_down() {
        let tap = Tap::default();
        let mut visual = Visual::default();
        for i in 0..4096 * 2 {
            tap.push((TAU * 70.0 * i as f32 / 48e3).sin() * 0.7);
        }
        let mut strongest = 0.0f32;
        for _ in 0..40 {
            visual.step(Some((&tap, 48_000)), 1.0 / 60.0);
            strongest = strongest.max(visual.beat);
        }
        assert!(strongest > 0.8 && visual.low > 0.3, "{strongest} {}", visual.low);
        for _ in 0..300 {
            visual.step(None, 1.0 / 60.0);
        }
        assert!(visual.beat < 0.01 && visual.levels.iter().all(|l| *l < 0.25));
    }

    #[test]
    fn stars_stay_in_front_of_you() {
        let mut visual = Visual::default();
        for _ in 0..2000 {
            visual.step(None, 1.0 / 30.0);
        }
        assert!(visual.stars.iter().all(|s| s.z > 0.0 && s.z <= 1.0 && s.x.hypot(s.y) > 0.06));
    }
}
