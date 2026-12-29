use crate::audio::Pulse;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const SEGMENTS: usize = 1536;
const TAU: f32 = std::f32::consts::TAU;

#[derive(Clone)]
pub(crate) struct Wish {
    pub playing: bool,
    pub tones: [[f32; 3]; 2],
    pub two: bool,
    pub sparks: bool,
    pub pulse: Option<Pulse>,
    pub strength: f32,
    pub reach: f32,
    pub every_screen: bool,
    pub calm: bool,
}

#[derive(Default)]
struct Feed {
    wish: Mutex<Option<Wish>>,
    over: AtomicBool,
}

pub(crate) struct Glow {
    feed: Arc<Feed>,
}

impl Glow {
    pub fn start(wish: Wish) -> Self {
        let feed = Arc::new(Feed { wish: Mutex::new(Some(wish)), over: AtomicBool::new(false) });
        #[cfg(windows)]
        {
            let feed = feed.clone();
            let _ = std::thread::Builder::new().name("vinyl-glow".into()).spawn(move || screens::run(&feed));
        }
        Self { feed }
    }

    pub fn tell(&self, wish: Wish) {
        if let Ok(mut slot) = self.feed.wish.lock() {
            *slot = Some(wish);
        }
    }
}

impl Drop for Glow {
    fn drop(&mut self) {
        self.feed.over.store(true, Ordering::Relaxed);
    }
}

fn pull(now: &mut f32, to: f32, up: f32, down: f32, dt: f32) {
    let rate = if to > *now { up } else { down };
    *now += (to - *now) * (1.0 - (-dt * rate).exp());
}

fn ease(from: f32, to: f32, at: f32) -> f32 {
    let x = ((at - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[derive(Default)]
pub(crate) struct Ear {
    floor: f32,
    top: f32,
    since: f32,
    before: f32,
    crisp: f32,
}

impl Ear {
    pub fn hears(&mut self, low: f32, high: f32, dt: f32) -> (Option<f32>, bool) {
        self.since += dt;
        self.top = (self.top * (-dt * 0.16).exp()).max(low).max(0.1);
        self.floor = low.min(self.floor + dt * self.top * 0.55);
        let jump = (low - self.floor) / self.top;
        let rising = low > self.before;
        self.before = low;
        let hit = (jump > 0.26 && rising && self.since > 0.2).then(|| {
            self.since = 0.0;
            self.floor = low;
            (0.62 + jump * 0.5).min(1.0)
        });
        let tick = high > self.crisp * 1.35 + 0.02;
        self.crisp += (high - self.crisp) * (1.0 - (-dt * 9.0).exp());
        (hit, tick)
    }
}

struct Spark {
    at: f32,
    far: f32,
    speed: f32,
    age: f32,
    life: f32,
    size: f32,
}

pub(crate) struct Light {
    ear: Ear,
    pub lap: f32,
    push: f32,
    hold: f32,
    level: f32,
    rest: f32,
    shown: f32,
    waves: [f32; 2],
    tones: [[f32; 3]; 2],
    luck: u32,
    sparks: Vec<Spark>,
    glow: Vec<Glowing>,
    core: [f32; 256],
    body: [f32; 256],
    scale: f32,
    deepest: usize,
}

#[derive(Clone, Copy, Default)]
struct Glowing {
    core: f32,
    thin: f32,
    body: f32,
    wide: f32,
    tone: [f32; 3],
    light: f32,
    stop: f32,
}

const FLASH: f32 = 0.12;
const RUSH: f32 = 0.17;

impl Light {
    pub fn new() -> Self {
        Self {
            ear: Ear::default(),
            lap: 0.0,
            push: 0.0,
            hold: 0.0,
            level: 0.0,
            rest: 9.0,
            shown: 0.0,
            waves: [0.0, 0.37],
            tones: [[1.0; 3]; 2],
            luck: 0x9e37_79b9,
            sparks: Vec::new(),
            glow: vec![Glowing::default(); SEGMENTS],
            core: std::array::from_fn(|i| (-(i as f32) / 32.0).exp()),
            body: std::array::from_fn(|i| (-(i as f32 / 100.0).powi(2)).exp()),
            scale: 1.0,
            deepest: 0,
        }
    }

    pub fn dark(&self) -> bool {
        self.shown < 0.004
    }

    fn chance(&mut self) -> f32 {
        self.luck ^= self.luck << 13;
        self.luck ^= self.luck >> 17;
        self.luck ^= self.luck << 5;
        (self.luck >> 8) as f32 / 16_777_216.0
    }

    fn comet(&self, at: f32) -> (f32, f32) {
        let turn = ((at - self.lap).rem_euclid(1.0)) * 2.0;
        let place = turn.fract();
        let own = 0.5 + 0.5 * ease(0.0, 0.08, place).min(1.0 - ease(0.9, 1.0, place));
        let first = if turn < 1.0 { own } else { 1.0 - own };
        ((place / 0.87).min(1.0).powf(1.2) * (1.0 - ease(0.86, 0.995, place)), first)
    }

    pub fn step(&mut self, wish: &Wish, bands: [f32; 4], screen: [f32; 2], dt: f32) {
        let [across, down] = screen;
        pull(&mut self.shown, if wish.playing { 1.0 } else { 0.0 }, 3.0, 1.7, dt);
        let (hit, tick) = if wish.playing && dt > 0.0 { self.ear.hears(bands[0], bands[2], dt) } else { (None, false) };
        self.rest += dt;
        if let Some(force) = hit {
            self.rest = 0.0;
            self.level = self.level.max(force);
            self.push = force;
            self.hold = RUSH;
        } else if tick {
            self.level = self.level.max(0.6);
        }
        self.hold -= dt;
        if self.hold <= 0.0 {
            self.push *= (-dt / 0.12).exp();
        }
        let calm = 0.3 + 0.24 * bands[1].min(1.0);
        if self.rest > FLASH {
            pull(&mut self.level, calm, 3.0, 3.6, dt);
        }
        self.lap = (self.lap + dt * (0.085 + 0.56 * self.push)).rem_euclid(1.0);
        self.waves[0] = (self.waves[0] + dt * (0.022 + 0.12 * self.push)).rem_euclid(1.0);
        self.waves[1] = (self.waves[1] - dt * (0.013 - 0.05 * self.push)).rem_euclid(1.0);
        for (now, to) in self.tones.iter_mut().zip(wish.tones) {
            for (a, b) in now.iter_mut().zip(to) {
                pull(a, b, 1.8, 1.8, dt);
            }
        }
        if wish.sparks {
            self.scatter(hit, dt);
        } else {
            self.sparks.clear();
        }
        let strength = wish.strength.clamp(0.1, 1.0) / 0.75;
        self.scale = across.min(down) / 1080.0 * (0.55 + 0.64 * wish.reach.clamp(0.3, 1.0));
        let half = across + down;
        let quiet = 170.0 * self.scale;
        let mut widest = 0.0f32;
        for i in 0..SEGMENTS {
            let at = i as f32 / SEGMENTS as f32;
            let (comet, first) = self.comet(at);
            let first = if wish.two { first } else { 1.0 };
            let light = comet * self.level;
            let bump = 0.5 + 0.5 * (0.62 * ((at - self.waves[0]) * 15.0 * TAU).sin() + 0.38 * ((at - self.waves[1]) * 9.0 * TAU).sin());
            let along = (at * 2.0 * half) % half;
            let near = along.min((along - across).abs()).min(half - along);
            let bump = 0.32 + (bump - 0.32) * ease(quiet * 0.25, quiet, near);
            let wide = (10.0 + light * (9.0 + 27.0 * bump)) * self.scale;
            let power = self.shown * strength;
            self.glow[i] = Glowing {
                core: (0.2 + 3.7 * light * light.sqrt() * (0.8 + 0.4 * bump)) * power,
                thin: 32.0 / ((2.4 + 2.6 * light) * self.scale),
                body: (0.08 + 1.24 * light) * power,
                wide: 100.0 / wide,
                tone: std::array::from_fn(|c| self.tones[0][c] * first + self.tones[1][c] * (1.0 - first)),
                light,
                stop: wide * 2.56,
            };
            widest = widest.max(wide);
        }
        let high = self.sparks.iter().map(|s| s.far + 6.0).fold(0.0, f32::max) * self.scale;
        self.deepest = (widest * 2.56).max(high).ceil() as usize + 1;
    }

    fn scatter(&mut self, hit: Option<f32>, dt: f32) {
        for spark in &mut self.sparks {
            spark.age += dt;
            spark.far += spark.speed * dt;
            spark.speed = 5.0 + (spark.speed - 5.0) * (-dt * 2.6).exp();
        }
        self.sparks.retain(|s| s.age < s.life);
        let Some(force) = hit else { return };
        for _ in 0..(30.0 + 34.0 * force) as usize {
            if self.sparks.len() >= 170 {
                break;
            }
            let at = self.chance();
            if self.comet(at).0 < 0.6 * self.chance() {
                continue;
            }
            let spark = Spark { at, far: 1.0 + 7.0 * self.chance(), speed: 18.0 + 52.0 * self.chance(), age: 0.0, life: 1.1 + 1.6 * self.chance(), size: 1.0 + 0.9 * self.chance() };
            self.sparks.push(spark);
        }
    }

    fn energy(&self, segment: usize, far: f32) -> (f32, [f32; 3]) {
        let g = &self.glow[segment];
        let look = |table: &[f32; 256], at: f32| table.get(at as usize).copied().unwrap_or(0.0);
        (g.core * look(&self.core, far * g.thin) + g.body * look(&self.body, far * g.wide), g.tone)
    }

    fn burn(tone: [f32; 3], energy: f32) -> [f32; 3] {
        let white = ((energy - 1.0).max(0.0) * 0.2).min(0.62);
        tone.map(|c| (c * energy.min(1.0)) * (1.0 - white) + white)
    }

    #[inline]
    fn shade(&self, segment: usize, far: f32) -> u32 {
        if far >= self.glow[segment].stop {
            return 0;
        }
        let (energy, tone) = self.energy(segment, far);
        let alpha = (energy.min(1.0) * 255.0) as u32;
        if alpha == 0 {
            return 0;
        }
        let [r, g, b] = Self::burn(tone, energy).map(|c| (c * 255.0) as u32);
        alpha << 24 | r.min(alpha) << 16 | g.min(alpha) << 8 | b.min(alpha)
    }

    pub fn edge(&self, at: f32) -> ([[f32; 3]; 2], f32, f32) {
        let segment = ((at.rem_euclid(1.0) * SEGMENTS as f32) as usize).min(SEGMENTS - 1);
        let (energy, tone) = self.energy(segment, 1.5);
        ([Self::burn(tone, energy), tone], energy.min(1.0), 100.0 / self.glow[segment].wide)
    }

    fn lit_sparks(&self) -> impl Iterator<Item = (f32, f32, f32, [f32; 3], f32)> + '_ {
        self.sparks.iter().map(|s| {
            let near = &self.glow[((s.at * SEGMENTS as f32) as usize).min(SEGMENTS - 1)];
            let fade = ease(0.0, 0.06, s.age) * (1.0 - ease(s.life * 0.45, s.life, s.age));
            let light = (0.45 + 1.5 * near.light) * fade * self.shown;
            (s.at, s.far * self.scale, s.size * self.scale.sqrt(), near.tone.map(|c| 0.5 + 0.5 * c), light)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

pub(crate) struct Band {
    pub side: Side,
    pub wide: usize,
    pub tall: usize,
    corner: Vec<(u16, u16, u16)>,
    runs: Vec<(u16, u16)>,
    depth: usize,
    round: usize,
}

impl Band {
    pub fn of(side: Side, screen_w: usize, screen_h: usize, depth: usize) -> Self {
        let round = 2 * (screen_w + screen_h);
        let segment = |along: f32| ((along.rem_euclid(round as f32) * SEGMENTS as f32 / round as f32) as usize).min(SEGMENTS - 1) as u16;
        let flat = matches!(side, Side::Top | Side::Bottom);
        let (wide, tall) = if flat { (screen_w, depth) } else { (depth, screen_h - 2 * depth) };
        let along = |x: usize| match side {
            Side::Top => x as f32,
            Side::Right => (screen_w + depth + x) as f32,
            Side::Bottom => (screen_w + screen_h + (screen_w - 1 - x)) as f32,
            Side::Left => (2 * screen_w + screen_h + (screen_h - 1 - depth - x)) as f32,
        };
        let long = if flat { screen_w } else { tall };
        let mut runs: Vec<(u16, u16)> = Vec::new();
        for x in 0..long {
            let s = segment(along(x));
            match runs.last_mut() {
                Some((last, count)) if *last == s => *count += 1,
                _ => runs.push((s, 1)),
            }
        }
        let mut corner = Vec::new();
        if flat {
            let (deep, bend) = (depth as f32, (depth as f32 * 0.24).max(1.0));
            for y in 0..depth {
                for x in 0..depth {
                    let (dx, dy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let far = if dx < bend && dy < bend { bend - ((bend - dx).powi(2) + (bend - dy).powi(2)).sqrt() } else { dx.min(dy) };
                    let turn = if dx >= dy { dx - dy * (1.0 - dx / deep) } else { dx * (1.0 - dy / deep) - dy };
                    let (near, other) = if side == Side::Top { (turn, screen_w as f32 - turn) } else { ((2 * screen_w + screen_h) as f32 - turn, (screen_w + screen_h) as f32 + turn) };
                    corner.push((segment(near), segment(other), (far.max(0.0) * 256.0) as u16));
                }
            }
        }
        Self { side, wide, tall, corner, runs, depth, round }
    }

    pub fn touched(&self, reached: usize) -> (usize, usize, usize, usize) {
        match self.side {
            Side::Top | Side::Bottom => (0, 0, self.wide, self.tall),
            Side::Left => (0, 0, reached, self.tall),
            Side::Right => (self.wide - reached, 0, self.wide, self.tall),
        }
    }

    pub fn paint(&self, light: &Light, out: &mut [u32], shades: &mut Vec<u32>, reached: usize) {
        let deepest = light.deepest.min(self.depth);
        match self.side {
            Side::Top | Side::Bottom => {
                for y in 0..self.depth {
                    let far = if self.side == Side::Top { y } else { self.depth - 1 - y };
                    let row = &mut out[y * self.wide..(y + 1) * self.wide];
                    if far >= reached {
                    } else if far >= deepest {
                        row.fill(0);
                    } else {
                        let mut x = 0;
                        for (segment, count) in &self.runs {
                            let end = x + *count as usize;
                            row[x..end].fill(light.shade(*segment as usize, far as f32 + 0.5));
                            x = end;
                        }
                    }
                    for x in 0..if far < reached { self.depth } else { reached } {
                        let (near, other, far) = self.corner[far * self.depth + x];
                        row[x] = light.shade(near.into(), f32::from(far) / 256.0);
                        row[self.wide - 1 - x] = light.shade(other.into(), f32::from(far) / 256.0);
                    }
                }
            }
            Side::Left | Side::Right => {
                shades.resize(reached, 0);
                let from = if self.side == Side::Left { 0 } else { self.wide - reached };
                let mut y = 0;
                for (segment, count) in &self.runs {
                    for (x, slot) in shades.iter_mut().enumerate() {
                        let far = if self.side == Side::Left { x } else { reached - 1 - x };
                        *slot = if far >= deepest { 0 } else { light.shade(*segment as usize, far as f32 + 0.5) };
                    }
                    for _ in 0..*count {
                        out[y * self.wide + from..y * self.wide + from + reached].copy_from_slice(shades);
                        y += 1;
                    }
                }
            }
        }
        self.sprinkle(light, out);
    }

    fn sprinkle(&self, light: &Light, out: &mut [u32]) {
        let (screen_w, screen_h) = if matches!(self.side, Side::Top | Side::Bottom) { (self.wide, self.round / 2 - self.wide) } else { (self.round / 2 - self.tall - 2 * self.depth, self.tall + 2 * self.depth) };
        let (w, h, d) = (screen_w as f32, screen_h as f32, self.depth as f32);
        for (at, far, size, tint, glow) in light.lit_sparks() {
            let along = at * self.round as f32;
            let (x, y) = if along < w {
                (along, far)
            } else if along < w + h {
                (w - far, along - w)
            } else if along < 2.0 * w + h {
                (2.0 * w + h - along, h - far)
            } else {
                (far, 2.0 * (w + h) - along)
            };
            let (x, y) = match self.side {
                Side::Top => (x, y),
                Side::Bottom => (x, y - (h - d)),
                Side::Left => (x, y - d),
                Side::Right => (x - (w - d), y - d),
            };
            let span = (size * 3.2).ceil();
            let whole = |v: f32, most: usize| (v.max(0.0) as usize).min(most);
            for py in whole(y - span, self.tall)..whole(y + span + 1.0, self.tall) {
                for px in whole(x - span, self.wide)..whole(x + span + 1.0, self.wide) {
                    let away = ((px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2)).sqrt() / size;
                    let shine = (glow * ((-away * away).exp() + 0.2 * (-away * 1.1).exp())).min(1.0);
                    if shine < 0.012 {
                        continue;
                    }
                    let under = &mut out[py * self.wide + px];
                    let mix = |shift: u32, top: f32| ((*under >> shift & 255) as f32 * (1.0 - shine) + top * shine * 255.0) as u32;
                    *under = mix(24, 1.0) << 24 | mix(16, tint[0]) << 16 | mix(8, tint[1]) << 8 | mix(0, tint[2]);
                }
            }
        }
    }
}

#[cfg(windows)]
mod screens {
    use super::{Band, Feed, Light, Side, Wish};
    use crate::rhythm::Rhythm;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    use windows::core::w;
    use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EnumDisplayMonitors, GetMonitorInfoW, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, HMONITOR, MONITORINFO,
    };
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetAncestor, GetClassNameW, GetWindowLongPtrW, GetWindowRect, IsZoomed, PeekMessageW, RegisterClassW, SetPropW, SetWindowPos, ShowWindow, UpdateLayeredWindowIndirect, WindowFromPoint, GA_ROOT, GWL_STYLE, HWND_TOPMOST, MONITORINFOF_PRIMARY, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, UPDATELAYEREDWINDOWINFO, WNDCLASSW, WS_CAPTION, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    const DEPTH: f32 = 0.135;
    const LOOK: Duration = Duration::from_millis(1500);
    const SHARE: f64 = 0.9;

    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Screen {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    }

    unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(window, message, w, l) }
    }

    fn screens(every: bool) -> Vec<Screen> {
        unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> windows::core::BOOL {
            let list = unsafe { &mut *(list.0 as *mut Vec<(bool, Screen)>) };
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
                let r = info.rcMonitor;
                list.push((info.dwFlags & MONITORINFOF_PRIMARY != 0, Screen { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }));
            }
            true.into()
        }
        let mut found: Vec<(bool, Screen)> = Vec::new();
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut found as *mut _ as isize)) };
        found.into_iter().filter(|(main, s)| (*main || every) && s.w > 400 && s.h > 400).map(|(_, s)| s).collect()
    }

    struct Pane {
        window: HWND,
        canvas: HDC,
        bitmap: HBITMAP,
        before: HGDIOBJ,
        pixels: *mut u32,
        band: Band,
        at: POINT,
        before_deep: usize,
    }

    impl Pane {
        fn open(screen: Screen, side: Side, depth: usize) -> Option<Self> {
            let band = Band::of(side, screen.w as usize, screen.h as usize, depth);
            let (wide, tall, d) = (band.wide as i32, band.tall as i32, depth as i32);
            let at = match side {
                Side::Top => POINT { x: screen.x, y: screen.y },
                Side::Bottom => POINT { x: screen.x, y: screen.y + screen.h - d },
                Side::Left => POINT { x: screen.x, y: screen.y + d },
                Side::Right => POINT { x: screen.x + screen.w - d, y: screen.y + d },
            };
            unsafe {
                let look = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
                let window = CreateWindowExW(look, w!("VinylGlow"), w!("Vinyl"), WS_POPUP, at.x, at.y, wide, tall, None, None, None, None).ok()?;
                let _ = SetPropW(window, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
                let canvas = CreateCompatibleDC(None);
                let shape = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -tall, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
                    ..Default::default()
                };
                let mut pixels = std::ptr::null_mut();
                let Ok(bitmap) = CreateDIBSection(Some(canvas), &shape, DIB_RGB_COLORS, &mut pixels, None, 0) else {
                    let _ = DeleteDC(canvas);
                    let _ = DestroyWindow(window);
                    return None;
                };
                let before = SelectObject(canvas, bitmap.into());
                Some(Self { window, canvas, bitmap, before, pixels: pixels.cast(), band, at, before_deep: depth })
            }
        }

        fn draw(&mut self, light: &Light, shades: &mut Vec<u32>) {
            unsafe {
                let out = std::slice::from_raw_parts_mut(self.pixels, self.band.wide * self.band.tall);
                let deep = light.deepest.min(self.band.depth);
                let reached = deep.max(self.before_deep);
                self.before_deep = deep;
                self.band.paint(light, out, shades, reached);
                let changed = self.band.touched(reached);
                let changed = RECT { left: changed.0 as i32, top: changed.1 as i32, right: changed.2 as i32, bottom: changed.3 as i32 };
                let size = SIZE { cx: self.band.wide as i32, cy: self.band.tall as i32 };
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                let start = POINT::default();
                let news = UPDATELAYEREDWINDOWINFO {
                    cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                    pptDst: &self.at,
                    psize: &size,
                    hdcSrc: self.canvas,
                    pptSrc: &start,
                    pblend: &blend,
                    dwFlags: ULW_ALPHA,
                    prcDirty: &changed,
                    ..Default::default()
                };
                let _ = UpdateLayeredWindowIndirect(self.window, &news);
            }
        }

        fn show(&self, on: bool) {
            unsafe {
                let _ = ShowWindow(self.window, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
                if on {
                    let _ = SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
    }

    impl Drop for Pane {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.canvas, self.before);
                let _ = DeleteObject(self.bitmap.into());
                let _ = DeleteDC(self.canvas);
                let _ = DestroyWindow(self.window);
            }
        }
    }

    fn covered(screen: &Screen) -> bool {
        unsafe {
            let top = GetAncestor(WindowFromPoint(POINT { x: screen.x + screen.w / 2, y: screen.y + screen.h / 2 }), GA_ROOT);
            let mut name = [0u16; 40];
            let long = GetClassNameW(top, &mut name) as usize;
            let mut r = RECT::default();
            let framed = IsZoomed(top).as_bool() && GetWindowLongPtrW(top, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
            let whole = GetWindowRect(top, &mut r).is_ok() && r.left <= screen.x && r.top <= screen.y && r.right >= screen.x + screen.w && r.bottom >= screen.y + screen.h;
            whole && !framed && !matches!(String::from_utf16_lossy(&name[..long]).as_str(), "Progman" | "WorkerW")
        }
    }

    fn busy(screens: &[Screen]) -> bool {
        unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| match state {
            QUNS_BUSY => screens.iter().any(covered),
            _ => matches!(state, QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE),
        })
    }

    fn on_battery() -> bool {
        let mut power = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.ACLineStatus == 0
    }

    fn set_up(list: &[Screen]) -> Vec<([f32; 2], Vec<Pane>)> {
        list.iter()
            .map(|screen| {
                let depth = ((screen.w.min(screen.h) as f32 * DEPTH) as usize).clamp(40, 300);
                ([screen.w as f32, screen.h as f32], [Side::Top, Side::Right, Side::Bottom, Side::Left].into_iter().filter_map(|side| Pane::open(*screen, side, depth)).collect())
            })
            .collect()
    }

    pub(super) fn run(feed: &Feed) {
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(answer), lpszClassName: w!("VinylGlow"), ..Default::default() };
            RegisterClassW(&class);
        }
        let mut wish: Option<Wish> = None;
        let mut light = Light::new();
        let mut now: Vec<Screen> = Vec::new();
        let mut panes: Vec<([f32; 2], Vec<Pane>)> = Vec::new();
        let mut looked: Option<Instant> = None;
        let (mut away, mut saving, mut shown) = (false, false, false);
        let mut last = Instant::now();
        let mut rhythm = Rhythm::new(SHARE);
        let mut shades = Vec::new();
        while !feed.over.load(Ordering::Relaxed) {
            let mut message = MSG::default();
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&message) };
            }
            if let Some(fresh) = feed.wish.lock().ok().and_then(|mut w| w.take()) {
                if wish.as_ref().is_some_and(|w| w.every_screen != fresh.every_screen) {
                    looked = None;
                }
                wish = Some(fresh);
            }
            let Some(want) = wish.as_mut() else {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            if looked.is_none_or(|at| at.elapsed() > LOOK) {
                looked = Some(Instant::now());
                saving = on_battery();
                rhythm.listen();
                let list = screens(want.every_screen);
                away = busy(&list);
                if list != now {
                    panes.clear();
                    panes = set_up(&list);
                    now = list;
                    shown = false;
                }
                if shown {
                    panes.iter().flat_map(|(_, all)| all).for_each(|p| p.show(true));
                }
            }
            let dt = last.elapsed().as_secs_f32().min(0.1);
            last = Instant::now();
            let bands = want.pulse.as_ref().map_or([0.0; 4], |p| p.bands());
            let playing = want.playing && !away;
            let steady = Wish { playing, ..want.clone() };
            for (i, (size, all)) in panes.iter_mut().enumerate() {
                light.step(&steady, bands, *size, if i == 0 { dt } else { 0.0 });
                if light.dark() {
                    continue;
                }
                all.iter_mut().for_each(|p| p.draw(&light, &mut shades));
            }
            let visible = !light.dark() && !panes.is_empty();
            if visible != shown {
                panes.iter().flat_map(|(_, all)| all).for_each(|p| p.show(visible));
                shown = visible;
            }
            rhythm.spent(last.elapsed());
            rhythm.calm = want.calm;
            let next = match (visible || playing, saving) {
                (false, _) => last + Duration::from_millis(200),
                (_, true) => last + Duration::from_millis(45),
                _ => rhythm.next(last),
            };
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wish(playing: bool) -> Wish {
        Wish { playing, tones: [[0.88, 0.05, 0.24], [0.89, 0.71, 0.05]], two: true, sparks: true, pulse: None, strength: 0.75, reach: 0.7, every_screen: false, calm: false }
    }

    fn drum(t: f32) -> [f32; 4] {
        let kick = (-(t.rem_euclid(0.667)) * 9.0).exp();
        let hat = (-((t + 0.33).rem_euclid(0.667)) * 20.0).exp();
        [0.12 + 0.6 * kick, 0.25, 0.05 + 0.3 * hat, 0.4]
    }

    fn played(seconds: f32, bands: impl Fn(f32) -> [f32; 4]) -> Light {
        let mut light = Light::new();
        for i in 0..(seconds / 0.028) as usize {
            light.step(&wish(true), bands(i as f32 * 0.028), [1280.0, 720.0], 0.028);
        }
        light
    }

    fn painted(light: &Light, side: Side, reached: usize) -> (Band, Vec<u32>) {
        let band = Band::of(side, 1280, 720, 100);
        let mut out = vec![0u32; band.wide * band.tall];
        band.paint(light, &mut out, &mut Vec::new(), reached);
        (band, out)
    }

    #[test]
    fn every_kick_is_heard_once_and_hum_is_not_a_kick() {
        let mut ear = Ear::default();
        let hits = (0..360).filter(|i| { let b = drum(*i as f32 * 0.028); ear.hears(b[0], b[2], 0.028).0.is_some() }).count();
        assert!((14..=16).contains(&hits), "{hits}");
        let mut ear = Ear::default();
        let hum = (0..360).filter(|i| ear.hears(0.4 + 0.02 * (*i as f32 * 0.3).sin(), 0.1, 0.028).0.is_some()).count();
        assert!(hum <= 1, "{hum}");
    }

    #[test]
    fn faster_screens_hear_the_same_kicks_and_run_the_same_lap() {
        let run = |hz: f32| {
            let (mut light, mut ear, mut hits, mut far) = (Light::new(), Ear::default(), 0, 0.0);
            for i in 0..(10.0 * hz) as usize {
                let (bands, before) = (drum(i as f32 / hz), light.lap);
                hits += usize::from(ear.hears(bands[0], bands[2], 1.0 / hz).0.is_some());
                light.step(&wish(true), bands, [1280.0, 720.0], 1.0 / hz);
                far += (light.lap - before).rem_euclid(1.0);
            }
            (hits, far)
        };
        let (_, usual) = run(30.0);
        for hz in [60.0, 75.0, 144.0, 240.0] {
            let (hits, far) = run(hz);
            assert!((14..=16).contains(&hits), "{hz}: {hits}");
            assert!((far / usual - 1.0).abs() < 0.12, "{hz}: {far} {usual}");
        }
    }

    #[test]
    fn a_kick_sends_the_comets_running_and_they_slow_down() {
        let mut light = Light::new();
        let mut steps = Vec::new();
        for i in 0..240 {
            let before = light.lap;
            light.step(&wish(true), drum(i as f32 * 0.028), [1280.0, 720.0], 0.028);
            steps.push((light.lap - before).rem_euclid(1.0) / 0.028);
        }
        let late = &steps[120..];
        let (fast, slow) = (late.iter().copied().fold(0.0, f32::max), late.iter().copied().fold(9.0, f32::min));
        assert!(fast > 0.45 && slow < 0.14, "{fast} {slow}");
    }

    #[test]
    fn two_comets_stay_opposite_with_a_sharp_head_and_a_long_tail() {
        let light = played(3.0, drum);
        for i in 0..50 {
            let at = i as f32 / 50.0;
            assert!((light.comet(at).0 - light.comet((at + 0.5).fract()).0).abs() < 0.001);
        }
        let head = light.lap + 0.43;
        assert!(light.comet(head).0 > 0.95 && light.comet(head + 0.065).0 < 0.05 && light.comet(head - 0.2).0 > 0.3);
    }

    #[test]
    fn the_edge_burns_to_white_and_fades_through_its_own_colour() {
        let mut light = played(3.0, drum);
        light.level = 1.0;
        light.step(&wish(true), [0.0; 4], [1280.0, 720.0], 0.0);
        let segment = (0..SEGMENTS).max_by(|a, b| light.glow[*a].core.total_cmp(&light.glow[*b].core)).unwrap();
        let rgb = |far: f32| { let p = light.shade(segment, far); [p >> 16 & 255, p >> 8 & 255, p & 255] };
        assert!(rgb(0.5)[2] > 150, "{:?}", rgb(0.5));
        let far = (0..90).map(|d| rgb(d as f32)).find(|c| c[0] < 130 && c[0] > 60).unwrap();
        let tone = light.glow[segment].tone;
        for c in 1..3 {
            assert!((far[c] as f32 / far[0] as f32 - tone[c] / tone[0]).abs() < 0.03, "{far:?} {tone:?}");
        }
        assert_eq!(light.shade(segment, 99.0), 0);
    }

    #[test]
    fn the_two_colours_melt_into_each_other() {
        let light = played(3.0, drum);
        for i in 0..SEGMENTS {
            let (a, b) = (light.glow[i].tone, light.glow[(i + 1) % SEGMENTS].tone);
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.04), "{i}: {a:?} {b:?}");
        }
    }

    #[test]
    fn it_goes_dark_when_the_music_stops() {
        let mut light = played(3.0, drum);
        assert!(!light.dark());
        for _ in 0..180 {
            light.step(&wish(false), [0.0; 4], [1280.0, 720.0], 0.028);
        }
        assert!(light.dark());
    }

    #[test]
    fn only_the_lit_part_is_redrawn_and_pixels_stay_valid() {
        let light = played(4.0, drum);
        let reached = light.deepest.min(100);
        for side in [Side::Top, Side::Bottom, Side::Left, Side::Right] {
            let ((band, whole), (_, part)) = (painted(&light, side, 100), painted(&light, side, reached));
            assert_eq!(whole.iter().filter(|p| **p != 0).count(), part.iter().filter(|p| **p != 0).count(), "{side:?}");
            assert!(whole.iter().all(|p| [16, 8, 0].iter().all(|s| (p >> s & 255) <= (p >> 24) + 1)), "{side:?}");
            let (left, top, right, bottom) = band.touched(reached);
            assert!(right <= band.wide && bottom <= band.tall && left < right && top < bottom);
        }
    }

    #[test]
    fn neighbours_agree_where_two_sides_meet() {
        let mut light = played(3.0, drum);
        light.sparks.clear();
        let ((top, above), (_, beside)) = (painted(&light, Side::Top, 100), painted(&light, Side::Left, 100));
        let (right, other) = painted(&light, Side::Right, 100);
        for x in 0..100 {
            let (a, b) = (above[99 * top.wide + x] >> 24, beside[x] >> 24);
            assert!(a.abs_diff(b) <= 24, "{x}: {a} {b}");
            let (a, b) = (above[99 * top.wide + top.wide - 1 - x] >> 24, other[right.wide - 1 - x] >> 24);
            assert!(a.abs_diff(b) <= 24, "{x}: {a} {b}");
        }
    }

    #[test]
    #[ignore]
    fn draws_a_sample() {
        let (w, h, d) = (1920usize, 1080usize, 146usize);
        let mut light = Light::new();
        let folder = std::path::PathBuf::from(std::env::var("VINYL_SAMPLE").unwrap());
        let bands: Vec<Band> = [Side::Top, Side::Right, Side::Bottom, Side::Left].into_iter().map(|s| Band::of(s, w, h, d)).collect();
        let mut map = image::RgbImage::new(1500, 160);
        let (mut spent, mut shades) = (std::time::Duration::ZERO, Vec::new());
        for i in 0..260 {
            light.step(&wish(true), drum(i as f32 / 30.0), [1920.0, 1080.0], 1.0 / 30.0);
            if i < 100 {
                continue;
            }
            for x in 0..1500 {
                let p = light.shade((x * SEGMENTS / 1500 + SEGMENTS / 2 + SEGMENTS * 3 / 25) % SEGMENTS, 2.0);
                map.put_pixel(x as u32, i - 100, image::Rgb([(p >> 16) as u8, (p >> 8) as u8, p as u8]));
            }
            let keep = (i - 100) % 2 == 0 && i < 124;
            let mut full = keep.then(|| image::RgbaImage::from_pixel(w as u32, h as u32, image::Rgba([6, 8, 10, 255])));
            for band in &bands {
                let mut out = vec![0u32; band.wide * band.tall];
                let before = std::time::Instant::now();
                band.paint(&light, &mut out, &mut shades, light.deepest.min(d));
                spent += before.elapsed();
                let Some(full) = full.as_mut() else { continue };
                let (ox, oy) = match band.side {
                    Side::Top => (0, 0),
                    Side::Bottom => (0, h - d),
                    Side::Left => (0, d),
                    Side::Right => (w - d, d),
                };
                for (at, p) in out.iter().enumerate() {
                    let under = full.get_pixel_mut((ox + at % band.wide) as u32, (oy + at / band.wide) as u32);
                    let keep = 255 - (p >> 24);
                    for (c, shift) in [16, 8, 0].into_iter().enumerate() {
                        under[c] = ((p >> shift & 255) + u32::from(under[c]) * keep / 255).min(255) as u8;
                    }
                }
            }
            if let Some(full) = full {
                full.save(folder.join(format!("mia-{:02}.png", (i - 100) / 2))).unwrap();
            }
        }
        map.save(folder.join("mia-vuelta.png")).unwrap();
        println!("{:.2} ms por cuadro", spent.as_secs_f64() * 1000.0 / 160.0);
    }
}
