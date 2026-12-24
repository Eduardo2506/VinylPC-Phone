use super::steps::{self, Places};
use crate::gfx::{Align, Color, Fill, Rect, Scene, TextStyle, TextSystem};
use crate::theme::{bold, font, BORDER_SUBTLE, SURFACE, SURFACE_HOVER, TEXT, TEXT_SECONDARY, TEXT_TERTIARY};
use crate::ui::{col, icon, id, row, text, text_raw, Curve, El, Ui};
use crate::widgets::{bounce, hover, toggle_switch};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

pub const WIDE: f32 = 440.0;
pub const HIGH: f32 = 650.0;
const EDGE: f32 = 32.0;
const MIDDLE: (f32, f32) = (WIDE / 2.0, 188.0);
const DISC: f32 = 112.0;
const RING: f32 = 130.0;
const RED: Color = Color::hex(0xff5a5f);
const INK: Color = Color::hex(0x0b0b0d);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Install,
    Remove,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Stage {
    Ask,
    Working,
    Done,
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Close,
    Open,
}

#[derive(Default)]
struct Work {
    share: AtomicU32,
    ended: Mutex<Option<Result<(), String>>>,
}

pub struct Screen {
    pub job: Job,
    pub stage: Stage,
    pub places: Places,
    pub source: PathBuf,
    pub had: Option<String>,
    pub desktop: bool,
    pub erase: bool,
    pub turn: f32,
    pub shown: f32,
    speed: f32,
    work: Option<Arc<Work>>,
}

impl Screen {
    pub fn new(job: Job, places: Places, source: PathBuf) -> Self {
        let had = places.present();
        let desktop = had.is_none() || places.has_desktop_link();
        Self { job, stage: Stage::Ask, places, source, had, desktop, erase: false, turn: 0.0, shown: 0.0, speed: 18.0, work: None }
    }

    fn start(&mut self) {
        let work = Arc::new(Work::default());
        let (job, places, source, desktop, erase, told) = (self.job, self.places.clone(), self.source.clone(), self.desktop, self.erase, work.clone());
        (self.work, self.stage, self.shown) = (Some(work), Stage::Working, 0.0);
        std::thread::spawn(move || {
            let step = |share: f32| told.share.store((share * 1000.0) as u32, Ordering::Relaxed);
            let ended = match job {
                Job::Install => steps::install(&places, &source, desktop, step),
                Job::Remove => steps::remove(&places, erase, step),
            };
            if let Ok(mut slot) = told.ended.lock() {
                *slot = Some(ended);
            }
        });
    }

    fn advance(&mut self, dt: f32) {
        let hurry = if self.stage == Stage::Working { 230.0 } else { 18.0 };
        self.speed += (hurry - self.speed) * (dt * 3.0).min(1.0);
        self.turn = (self.turn + self.speed * dt) % 360.0;
        let Some(work) = self.work.as_ref().filter(|_| self.stage == Stage::Working) else { return };
        let goal = work.share.load(Ordering::Relaxed) as f32 / 1000.0;
        self.shown = (self.shown + dt * 0.62).min(goal.max(self.shown));
        let ended = work.ended.lock().ok().and_then(|mut slot| if matches!(*slot, Some(Err(_))) || self.shown >= 0.999 { slot.take() } else { None });
        match ended {
            Some(Ok(())) => self.stage = Stage::Done,
            Some(Err(why)) => self.stage = Stage::Failed(why),
            None => {}
        }
    }

    pub fn moving(&self) -> bool {
        self.job == Job::Install || self.stage != Stage::Done
    }

    pub fn draw(&mut self, ui: &mut Ui, scene: &mut Scene, system: &mut TextSystem) -> Option<Wish> {
        self.advance(ui.dt());
        let mut wish = None;
        let busy = self.stage == Stage::Working;
        let (go, stay, shut) = (id("setup-go"), id("setup-stay"), id("setup-close"));
        if !busy && (ui.clicked(shut) || ui.clicked(stay)) {
            wish = Some(Wish::Close);
        }
        if ui.clicked(id("setup-desktop")) {
            self.desktop = !self.desktop;
        }
        if ui.clicked(id("setup-erase")) {
            self.erase = !self.erase;
        }
        if ui.clicked(go) {
            match (&self.stage, self.job) {
                (Stage::Ask | Stage::Failed(_), _) => self.start(),
                (Stage::Done, Job::Install) => wish = Some(Wish::Open),
                (Stage::Done, Job::Remove) => wish = Some(Wish::Close),
                (Stage::Working, _) => {}
            }
        }

        scene.fill(Rect::new(0.0, 0.0, WIDE, HIGH), 0.0, Fill::Linear { from: (0.0, 0.0), to: (0.0, HIGH), start: Color::hex(0x151517), end: Color::hex(0x060607) });
        let left = ui.flag(id("setup-left"), self.job == Job::Remove && self.stage == Stage::Done, 0.7);
        self.record(ui, scene, left);

        let lit = hover(ui, shut);
        let cross = row()
            .id(shut)
            .size(30.0, 30.0)
            .radius(15.0)
            .center()
            .bg(SURFACE_HOVER.with_alpha(lit))
            .opacity(if busy { 0.25 } else { 1.0 })
            .child(icon("close", 13.0, TEXT_SECONDARY.lerp(TEXT, lit)));
        ui.render(scene, system, cross, Rect::new(WIDE - 44.0, 14.0, 30.0, 30.0));

        let words = self.words();
        let page = self.page(ui, words);
        ui.render(scene, system, page, Rect::new(EDGE, 344.0, WIDE - EDGE * 2.0, HIGH - 344.0 - 26.0));
        wish
    }

    fn words(&self) -> (String, String) {
        let say = |s: &'static str| crate::i18n::tr_str(s).to_string();
        match (&self.stage, self.job) {
            (Stage::Ask, Job::Install) => {
                let note = match self.had.as_deref() {
                    None => say("Your music, spinning on your PC"),
                    Some(had) if had == steps::VERSION => say("You already have this version. It will be installed again."),
                    Some("") => say("Vinyl is already here. It will be updated."),
                    Some(had) => say("You have version {old}. It will be updated to {new}.").replace("{old}", had).replace("{new}", steps::VERSION),
                };
                ("Vinyl".into(), note)
            }
            (Stage::Working, Job::Install) => (say("Putting the record on…"), say("This takes a moment")),
            (Stage::Done, Job::Install) if self.desktop => (say("All set"), say("You'll find Vinyl on your desktop and in the Start menu.")),
            (Stage::Done, Job::Install) => (say("All set"), say("You'll find Vinyl in the Start menu.")),
            (Stage::Failed(why), Job::Install) => (say("Vinyl couldn't be installed"), why.clone()),
            (Stage::Ask, Job::Remove) => (say("Remove Vinyl?"), say("The program and its shortcuts will be deleted.")),
            (Stage::Working, Job::Remove) => (say("Taking the record off…"), say("This takes a moment")),
            (Stage::Done, Job::Remove) if self.erase => (say("Vinyl was removed"), say("Your library was deleted too.")),
            (Stage::Done, Job::Remove) => (say("Vinyl was removed"), say("Your library is still saved in case you come back.")),
            (Stage::Failed(why), Job::Remove) => (say("Vinyl couldn't be removed"), why.clone()),
        }
    }

    fn page<'a>(&self, ui: &mut Ui, (title, note): (String, String)) -> El<'a> {
        let middle = |style: TextStyle| style.align(Align::Center);
        let asks = self.stage == Stage::Ask;
        let head = col()
            .w_full()
            .align_center()
            .gap(7.0)
            .child(text_raw(title, middle(bold(28.0, TEXT))).w_full())
            .child(text_raw(note, middle(font(14.0, TEXT_SECONDARY).line_height(1.35).lines(3))).w_full());
        let choice = match self.job {
            Job::Install => self.choice(ui, "setup-desktop", "Desktop shortcut", None, self.desktop),
            Job::Remove => {
                let note = if self.erase { ("Your likes, playlists, downloaded songs and settings will be deleted. This can't be undone.", RED) } else { ("Your likes, playlists, downloaded songs and settings stay on this PC.", TEXT_TERTIARY) };
                self.choice(ui, "setup-erase", "Also delete my library", Some(note), self.erase)
            }
        };
        let mut foot = col().w_full().gap(10.0);
        let label = match (&self.stage, self.job) {
            (Stage::Ask, Job::Install) => Some(match self.had.as_deref() {
                None => "Install",
                Some(had) if had == steps::VERSION => "Install again",
                Some(_) => "Update",
            }),
            (Stage::Ask, Job::Remove) => Some("Remove"),
            (Stage::Done, Job::Install) => Some("Open Vinyl"),
            (Stage::Done, Job::Remove) => Some("Close"),
            (Stage::Failed(_), _) => Some("Try again"),
            (Stage::Working, _) => None,
        };
        if let Some(label) = label {
            foot = foot.child(button(ui, "setup-go", label, true, asks && self.job == Job::Remove));
        }
        if asks && self.job == Job::Remove {
            foot = foot.child(button(ui, "setup-stay", "Keep Vinyl", false, false));
        }
        if asks && self.job == Job::Install {
            foot = foot.child(text("Just for you, without administrator permission", middle(font(11.5, TEXT_TERTIARY))).w_full());
        }
        col().w_full().h_full().justify_between().child(head).child(col().w_full().gap(14.0).child_if(asks, || choice).child(foot))
    }

    fn choice<'a>(&self, ui: &mut Ui, name: &'static str, label: &'static str, note: Option<(&'static str, Color)>, on: bool) -> El<'a> {
        let me = id(name);
        let lit = hover(ui, me);
        let switch = toggle_switch(ui, me, on);
        row()
            .id(me)
            .w_full()
            .min_h(52.0)
            .px(16.0)
            .py(11.0)
            .gap(14.0)
            .radius(16.0)
            .align_center()
            .bg(SURFACE.lerp(SURFACE_HOVER, lit))
            .stroke(1.0, BORDER_SUBTLE)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(3.0)
                    .child(text(label, bold(14.0, TEXT)))
                    .child_opt(note.map(|(words, color)| text(words, font(11.5, color).line_height(1.3).lines(2)))),
            )
            .child(switch)
    }

    fn record(&self, ui: &mut Ui, scene: &mut Scene, left: f32) {
        let working = ui.flag(id("setup-ring"), self.stage == Stage::Working, 0.35);
        let done = self.stage == Stage::Done && self.job == Job::Install;
        let badge = ui.anim(id("setup-badge"), if done { 1.0 } else { 0.0 }, 0.5, Curve::Ios);
        let (x, y) = MIDDLE;
        let disc = |scene: &mut Scene, r: f32, color: Color| scene.fill(Rect::new(x - r, y - r, r * 2.0, r * 2.0), r, color);
        scene.push_opacity(1.0 - left * 0.86);
        scene.push_transform(1.0 - left * 0.12, MIDDLE, (0.0, 0.0));
        scene.soft(Rect::new(x - DISC, y - DISC + 14.0, DISC * 2.0, DISC * 2.0), DISC, 44.0, Color::BLACK.with_alpha(0.7));
        disc(scene, DISC, Color::hex(0x2c2c30));
        disc(scene, DISC - 1.5, INK);
        for k in 0..13 {
            let r = DISC * (0.45 + k as f32 * 0.041);
            scene.stroke(Rect::new(x - r, y - r, r * 2.0, r * 2.0), r, 1.0, Color::WHITE.with_alpha(if k % 4 == 3 { 0.11 } else { 0.045 }));
        }
        for (from, wide) in [(-62.0, 34.0), (118.0, 34.0)] {
            for k in 0..24 {
                let r = DISC * (0.45 + k as f32 * 0.0225);
                let spread = wide * (0.72 + 0.28 * (k as f32 * 2.4).sin());
                arc(scene, MIDDLE, r, from + (wide - spread) / 2.0, spread, 1.1, Color::WHITE.with_alpha(0.1));
            }
        }
        let label = DISC * 0.4;
        disc(scene, label, Color::hex(0xf5f5f7));
        for from in [180.0, 0.0] {
            arc(scene, MIDDLE, label * 0.62, from + self.turn, 90.0, label * 0.17, INK);
        }
        disc(scene, label * 0.27, INK);
        disc(scene, label * 0.07, Color::hex(0xf5f5f7));
        scene.pop_transform();
        scene.pop_opacity();

        if working > 0.01 {
            scene.push_opacity(working);
            scene.stroke(Rect::new(x - RING, y - RING, RING * 2.0, RING * 2.0), RING, 4.0, Color::WHITE.with_alpha(0.08));
            let share = if self.job == Job::Remove { 1.0 - self.shown } else { self.shown };
            if share > 0.004 {
                arc(scene, MIDDLE, RING - 2.0, -90.0, 360.0 * share, 4.0, Color::WHITE);
            }
            scene.pop_opacity();
        }
        if badge > 0.01 {
            let at = (x + DISC * 0.7, y + DISC * 0.7);
            scene.push_transform(badge, at, (0.0, 0.0));
            scene.fill(Rect::new(at.0 - 25.0, at.1 - 25.0, 50.0, 50.0), 25.0, Color::hex(0x0e0e10));
            scene.fill(Rect::new(at.0 - 21.0, at.1 - 21.0, 42.0, 42.0), 21.0, Color::hex(0x35c759));
            let points = [(at.0 - 8.5, at.1 + 0.5), (at.0 - 2.5, at.1 + 6.5), (at.0 + 9.0, at.1 - 6.0)];
            trace(scene, &points, 3.6, Color::WHITE);
            scene.pop_transform();
        }
    }
}

fn button<'a>(ui: &mut Ui, name: &'static str, label: &'static str, solid: bool, danger: bool) -> El<'a> {
    let me = id(name);
    let (lit, press) = (hover(ui, me), bounce(ui, me, 1.01, 0.97));
    let (bg, fg) = match (solid, danger) {
        (true, true) => (RED.lerp(Color::WHITE, 0.12 * lit), Color::WHITE),
        (true, false) => (Color::WHITE.lerp(Color::BLACK, 0.1 * lit), Color::BLACK),
        _ => (Color::WHITE.with_alpha(0.07 + 0.06 * lit), TEXT),
    };
    row().id(me).w_full().h(48.0).radius(24.0).center().no_shrink().bg(bg).scale(press).child(text(label, bold(15.0, fg)))
}

fn trace(scene: &mut Scene, points: &[(f32, f32)], width: f32, color: Color) {
    for pair in points.windows(2) {
        scene.line(pair[0], pair[1], width, color);
    }
    if color.a >= 0.99 {
        for p in points {
            scene.fill(Rect::new(p.0 - width / 2.0, p.1 - width / 2.0, width, width), width / 2.0, color);
        }
    }
}

fn arc(scene: &mut Scene, c: (f32, f32), r: f32, from: f32, sweep: f32, width: f32, color: Color) {
    let steps = (sweep.abs() / 5.0).ceil().max(1.0) as usize;
    let points: Vec<(f32, f32)> = (0..=steps)
        .map(|k| {
            let (sin, cos) = (from + sweep * k as f32 / steps as f32).to_radians().sin_cos();
            (c.0 + cos * r, c.1 + sin * r)
        })
        .collect();
    trace(scene, &points, width, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Hand {
        ui: Ui,
        scene: Scene,
        text: TextSystem,
        time: f32,
    }

    impl Hand {
        fn frame(&mut self, screen: &mut Screen) -> Option<Wish> {
            self.time += 0.05;
            self.scene.begin(WIDE, HIGH, 1.0);
            self.ui.begin(self.time, 0.05);
            let wish = screen.draw(&mut self.ui, &mut self.scene, &mut self.text);
            self.ui.end();
            wish
        }

        fn press(&mut self, screen: &mut Screen, name: &str) -> Option<Wish> {
            for _ in 0..12 {
                self.frame(screen);
            }
            let spot = self.ui.rect(id(name)).unwrap_or_else(|| panic!("{name}"));
            assert!(spot.y >= 0.0 && spot.bottom() <= HIGH && spot.x >= 0.0 && spot.right() <= WIDE, "{name} {spot:?}");
            self.ui.input.moved(spot.x + spot.w / 2.0, spot.y + spot.h / 2.0);
            self.frame(screen);
            self.ui.pointer_button(true);
            self.frame(screen);
            self.ui.pointer_button(false);
            self.frame(screen)
        }

        fn finish(&mut self, screen: &mut Screen) {
            for _ in 0..400 {
                if screen.stage != Stage::Working {
                    break;
                }
                self.frame(screen);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_eq!(screen.stage, Stage::Done);
        }
    }

    #[test]
    fn the_buttons_install_open_and_remove() {
        let root = std::env::temp_dir().join(format!("vinyl-setup-click-{}", std::process::id()));
        let places = Places::under(&root, &format!("Software\\VinylClic{}", std::process::id()));
        std::fs::create_dir_all(&places.data).unwrap();
        let source = root.join("nuevo.exe");
        std::fs::write(&source, b"uno").unwrap();
        let mut hand = Hand { ui: Ui::new(), scene: Scene::new(), text: TextSystem::new(), time: 0.0 };

        let mut screen = Screen::new(Job::Install, places.clone(), source.clone());
        hand.press(&mut screen, "setup-desktop");
        assert!(!screen.desktop);
        hand.press(&mut screen, "setup-go");
        assert_eq!(screen.stage, Stage::Working);
        assert!(hand.press(&mut screen, "setup-close").is_none());
        hand.finish(&mut screen);
        assert!(places.exe().exists() && !places.has_desktop_link());
        assert!(hand.press(&mut screen, "setup-go") == Some(Wish::Open));

        let mut screen = Screen::new(Job::Remove, places.clone(), source.clone());
        assert!(hand.press(&mut screen, "setup-stay") == Some(Wish::Close));
        assert!(places.exe().exists() && !screen.erase);
        hand.press(&mut screen, "setup-erase");
        assert!(screen.erase);
        hand.press(&mut screen, "setup-erase");
        hand.press(&mut screen, "setup-go");
        hand.finish(&mut screen);
        assert!(!places.exe().exists() && places.data.exists());
        steps::forget_shelf(&places);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
