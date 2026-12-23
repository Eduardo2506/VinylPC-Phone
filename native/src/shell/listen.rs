use super::effect_pictures::{dot, ring, trace, Point};
use super::settings_prefs::{animations_enabled, blur_enabled, set_pref};
use super::{Shell, Tab};
use crate::audio::ear::Source;
use crate::backend::EarNews;
use crate::gfx::{Backdrop, Color, Rect, Scene, TextSystem};
use crate::i18n::tr_str;
use crate::theme::{bold, font, TEXT, TEXT_SECONDARY, TEXT_TERTIARY};
use crate::ui::{col, div, icon, id, id_at, image, row, text, text_raw, Curve, El, Id, Ui};
use crate::widgets::{bounce, filter_capsule, hover};
use serde_json::Value;
use std::f32::consts::PI;
use vinyl_core::recognize::Heard;
use vinyl_core::youtube::models::SongItem;

const KEPT: usize = 12;
const DISC: f32 = 74.0;
const COVER: f32 = 232.0;
const CARD: f32 = 208.0;

#[derive(Clone, Default)]
enum Stage {
    #[default]
    Opening,
    Listening,
    Named(Heard),
    Found(Heard, Option<SongItem>),
    Nothing,
    Silent,
    Deaf,
    Offline,
}

#[derive(Default)]
pub(crate) struct ListenUi {
    pub open: bool,
    source: Source,
    run: u64,
    stage: Stage,
    resume: bool,
    spin: f32,
    level: f32,
}

impl ListenUi {
    fn busy(&self) -> bool {
        matches!(self.stage, Stage::Opening | Stage::Listening)
    }

    fn heard(&self) -> Option<(&Heard, Option<&SongItem>)> {
        match &self.stage {
            Stage::Named(heard) => Some((heard, None)),
            Stage::Found(heard, song) => Some((heard, song.as_ref())),
            _ => None,
        }
    }
}

fn remembered(shell: &Shell) -> Vec<SongItem> {
    let list = shell.settings.prefs.pointer("/listen/recent").and_then(Value::as_array);
    list.into_iter().flatten().filter_map(|s| serde_json::from_value(s.clone()).ok()).collect()
}

fn with_newest(mut past: Vec<SongItem>, song: &SongItem) -> Vec<SongItem> {
    past.retain(|s| s.id != song.id);
    past.insert(0, song.clone());
    past.truncate(KEPT);
    past
}

impl Shell {
    pub(crate) fn open_listen(&mut self) {
        if self.listen.open {
            return;
        }
        self.listen.open = true;
        self.listen.resume = self.playing() && self.steer.is_none();
        if self.listen.resume {
            self.pause_playback();
        }
        self.listen_again();
    }

    fn listen_again(&mut self) {
        self.listen.stage = Stage::Opening;
        self.listen.run = self.backend.listen(self.listen.source);
    }

    pub(crate) fn close_listen(&mut self) {
        self.backend.stop_listening();
        self.listen.open = false;
        if std::mem::take(&mut self.listen.resume) {
            self.resume_or_retry();
        }
    }

    pub(crate) fn listen_key(&mut self, key: &str) -> bool {
        match key {
            "escape" => self.close_listen(),
            " " if !self.listen.busy() => self.listen_again(),
            " " => {}
            _ => return false,
        }
        true
    }

    pub(crate) fn accept_ear(&mut self, run: u64, news: EarNews) {
        if !self.listen.open || run != self.listen.run {
            return;
        }
        self.listen.stage = match news {
            EarNews::Listening => Stage::Listening,
            EarNews::Named(heard) => Stage::Named(heard),
            EarNews::Found { heard, song } => {
                if let Some(song) = &song {
                    let past = with_newest(remembered(self), song);
                    set_pref(&mut self.settings, &["listen", "recent"], serde_json::to_value(past).unwrap_or_default());
                    self.backend.update_settings(self.settings.clone());
                }
                Stage::Found(heard, song)
            }
            EarNews::Nothing => Stage::Nothing,
            EarNews::Silent => Stage::Silent,
            EarNews::Deaf => Stage::Deaf,
            EarNews::Offline => Stage::Offline,
        };
    }

    fn play_heard(&mut self, song: SongItem) {
        self.backend.stop_listening();
        self.listen.open = false;
        self.listen.resume = false;
        self.play_list(vec![song], 0);
    }

    pub(crate) fn listen_done(&self) -> bool {
        !matches!(self.listen.stage, Stage::Opening | Stage::Listening | Stage::Named(_))
    }
}

fn pill<'a>(ui: &mut Ui, me: Id, glyph: &'static str, words: &'static str, filled: bool) -> El<'a> {
    let (lit, press) = (hover(ui, me), bounce(ui, me, 1.03, 0.95));
    let (back, ink) = if filled { (Color::WHITE.lerp(Color::BLACK, 0.08 * lit), Color::BLACK) } else { (Color::WHITE.with_alpha(0.12 + 0.08 * lit), TEXT) };
    row().id(me).h(44.0).px(20.0).gap(9.0).radius(22.0).center().no_shrink().bg(back).scale(press).child(icon(glyph, 15.0, ink)).child(text(words, bold(14.5, ink).lines(1)))
}

fn record(scene: &mut Scene, (x, y): Point, r: f32, spin: f32) {
    let shade = Color::hex(0x1b1b1d);
    dot(scene, (x, y), r, Color::WHITE);
    for from in [PI, 0.0] {
        let arc: Vec<Point> = (0..=20).map(|k| (spin + from + k as f32 / 20.0 * PI * 0.5).sin_cos()).map(|(sin, cos)| (x + cos * r * 0.61, y + sin * r * 0.61)).collect();
        trace(scene, &arc, r * 0.19, shade);
    }
    dot(scene, (x, y), r * 0.25, shade);
    dot(scene, (x, y), r * 0.04, Color::WHITE);
}

fn past_card<'a>(shell: &mut Shell, ui: &mut Ui, i: usize, song: &SongItem, grain: f32) -> El<'a> {
    let me = id_at("listen-past", i);
    let (lit, press) = (hover(ui, me), bounce(ui, me, 1.0, 0.97));
    let cover = shell.images.get(&shell.backend, &song.thumbnail, 44.0, 44.0, grain);
    let art = match cover {
        Some(cover) => image(cover).size(44.0, 44.0).radius(9.0).no_shrink(),
        None => div().size(44.0, 44.0).radius(9.0).no_shrink().bg(Color::WHITE.with_alpha(0.08)),
    };
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(text_raw(song.title.clone(), bold(13.0, TEXT).lines(1)))
        .child(text_raw(song.artist_names(), font(12.0, TEXT_SECONDARY).lines(1)));
    row().id(me).w(CARD).p(8.0).gap(10.0).radius(15.0).align_center().no_shrink().bg(Color::WHITE.with_alpha(0.06 + 0.06 * lit)).scale(press).child(art).child(words)
}

pub(super) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, h: f32) {
    let anim = animations_enabled(&shell.settings);
    let shown = ui.flag(id("listen-open"), shell.listen.open, if anim { 0.36 } else { 0.0 });
    if shown <= 0.001 {
        return;
    }
    let past = remembered(shell);
    let (close, play, like, again, look) = (id("listen-close"), id("listen-play"), id("listen-like"), id("listen-again"), id("listen-look"));
    if ui.clicked(close) {
        shell.close_listen();
    }
    if ui.clicked(again) {
        shell.listen_again();
    }
    for (i, source) in [Source::Computer, Source::Microphone].into_iter().enumerate() {
        if ui.clicked(id_at("listen-source", i)) && (shell.listen.source != source || !shell.listen.busy()) {
            shell.listen.source = source;
            shell.listen_again();
        }
    }
    let found = shell.listen.heard().and_then(|(_, song)| song.cloned());
    if let Some(song) = found.clone() {
        if ui.clicked(play) {
            shell.play_heard(song);
        } else if ui.clicked(like) {
            if !shell.liked_ids.remove(&song.id) {
                shell.liked_ids.insert(song.id.clone());
            }
            shell.backend.toggle_like(song);
        }
    }
    if ui.clicked(look) {
        if let Some((heard, _)) = shell.listen.heard() {
            shell.search.query = format!("{} {}", heard.title, heard.artist);
            shell.close_listen();
            shell.close_route();
            shell.close_artist();
            shell.full_open = false;
            shell.tab = Tab::Search;
        }
    }
    let room = (((w - 80.0 + 12.0) / (CARD + 12.0)) as usize).clamp(1, 5);
    if let Some(song) = (0..past.len().min(room)).find(|i| ui.clicked(id_at("listen-past", *i))).map(|i| past[i].clone()) {
        shell.play_heard(song);
    }

    let busy = shell.listen.busy();
    let dt = ui.dt().min(0.05);
    let loud = if matches!(shell.listen.stage, Stage::Listening) { (shell.backend.ear_level() * 7.0).sqrt().min(1.0) } else { 0.0 };
    let pull = if loud > shell.listen.level { 18.0 } else { 5.0 };
    shell.listen.level += (loud - shell.listen.level) * (1.0 - (-dt * pull).exp());
    if busy && anim {
        shell.listen.spin = (shell.listen.spin + dt * (1.1 + 2.4 * shell.listen.level)) % (PI * 2.0);
    }
    if busy {
        ui.keep_moving();
    }

    let full = Rect::new(0.0, 0.0, w, h);
    if blur_enabled(&shell.settings) {
        scene.backdrop(Backdrop::blur(full, 46.0 * shown));
    }
    scene.push_opacity(shown);
    scene.fill(full, 0.0, Color::hex(0x0a0a0d).with_alpha(0.84));
    ui.render(scene, text_system, div().id(id("listen-stage")).w_full().h_full(), full);

    let named = shell.listen.heard().map(|(heard, song)| (heard.clone(), song.cloned()));
    let settled = matches!(shell.listen.stage, Stage::Found(..));
    let swap = ui.flag(id("listen-found"), named.is_some(), if anim { 0.5 } else { 0.0 });
    let middle = (w * 0.5, (h * 0.40).max(196.0));
    let level = shell.listen.level;
    if swap < 0.999 {
        scene.push_opacity(1.0 - swap);
        if busy {
            for k in 0..4 {
                let phase = (ui.time() * 0.34 + k as f32 / 4.0).fract();
                let r = DISC + (64.0 + 44.0 * level) * phase;
                ring(scene, middle, r, 2.0, Color::WHITE.with_alpha((1.0 - phase).powi(2) * (0.16 + 0.5 * level)));
            }
        }
        record(scene, middle, DISC * (1.0 + 0.14 * level) * (1.0 - 0.25 * swap), shell.listen.spin);
        scene.pop_opacity();
        let mic = shell.listen.source == Source::Microphone;
        let (title, under) = match shell.listen.stage {
            Stage::Opening | Stage::Listening if mic => ("Listening…", "Bring the music close to the microphone."),
            Stage::Opening | Stage::Listening => ("Listening…", "Play the song in any app on this PC."),
            Stage::Silent if mic => ("I can't hear anything", "Check that the right microphone is on and turn the music up."),
            Stage::Silent => ("Nothing is playing on this PC", "Play the song in any app, or switch to the microphone."),
            Stage::Deaf if mic => ("Couldn't use the microphone", "Connect one, or allow it in Windows privacy settings."),
            Stage::Deaf => ("Couldn't listen to this PC", "Try with the microphone."),
            Stage::Offline => ("Couldn't reach the song service", "Check your connection and try again."),
            _ => ("I don't know this one", "Try again during a part with more music."),
        };
        let words = col()
            .w_full()
            .align_center()
            .gap(8.0)
            .opacity(1.0 - swap)
            .child(text(title, bold(26.0, TEXT).lines(1)))
            .child(text(under, font(14.5, TEXT_SECONDARY).lines(2)))
            .child_if(!busy && named.is_none(), || pill(ui, again, "repeat", "Try again", true).margin(12.0, 0.0, 0.0, 0.0));
        ui.render(scene, text_system, words, Rect::new(24.0, middle.1 + 172.0, w - 48.0, 140.0));
    }
    if let Some((heard, song)) = &named {
        let url = heard.cover.clone().or_else(|| song.as_ref().map(|s| s.thumbnail.clone())).unwrap_or_default();
        let art = (!url.is_empty()).then(|| shell.images.get(&shell.backend, &url, COVER, COVER, scene.scale())).flatten();
        let side = COVER.min(h * 0.32);
        let rise = 1.0 - Curve::Ios.at(swap);
        let spot = Rect::new((w - side) * 0.5, middle.1 - side * 0.62 + 40.0 * rise, side, side);
        scene.push_opacity(swap);
        scene.soft(Rect::new(spot.x, spot.y + 18.0, side, side), 26.0, 60.0, Color::BLACK.with_alpha(0.5));
        match art {
            Some(art) => scene.image(art, spot, 26.0, 1.0),
            None => scene.fill(spot, 26.0, Color::WHITE.with_alpha(0.1)),
        }
        scene.pop_opacity();
        let liked = song.as_ref().is_some_and(|s| shell.liked_ids.contains(&s.id));
        let mut buttons = row().gap(10.0).margin(18.0, 0.0, 0.0, 0.0);
        if song.is_some() {
            buttons = buttons
                .child(pill(ui, play, "play", "Play", true))
                .child(pill(ui, like, if liked { "heartFilled" } else { "heart" }, if liked { "Liked" } else { "Like" }, false));
        } else if settled {
            buttons = buttons.child(pill(ui, look, "search", "Search it in Vinyl", true));
        }
        if settled {
            buttons = buttons.child(pill(ui, again, "repeat", "Listen to another", false));
        }
        let album = heard.album.clone().filter(|a| !a.eq_ignore_ascii_case(&heard.title));
        let line = album.map_or_else(|| heard.artist.clone(), |a| format!("{} · {a}", heard.artist));
        let words = col()
            .w_full()
            .align_center()
            .gap(6.0)
            .opacity(swap)
            .offset(0.0, 24.0 * rise)
            .child(text_raw(heard.title.clone(), bold(30.0, TEXT).lines(1)).max_w((w - 80.0).min(760.0)))
            .child(text_raw(line, font(16.0, TEXT_SECONDARY).lines(1)).max_w((w - 80.0).min(760.0)))
            .child_if(!settled, || text("Finding it in Vinyl…", font(14.0, TEXT_TERTIARY)).margin(18.0, 0.0, 0.0, 0.0))
            .child(buttons);
        ui.render(scene, text_system, words, Rect::new(24.0, spot.y + side + 26.0, w - 48.0, 170.0));
    }

    let picker = filter_capsule(ui, "listen-source", &["This PC", "Microphone"], usize::from(shell.listen.source == Source::Microphone));
    ui.render(scene, text_system, row().w_full().justify_center().child(picker), Rect::new(0.0, 22.0, w, 40.0));
    let (lit, press) = (hover(ui, close), bounce(ui, close, 1.05, 0.9));
    let shut = row().id(close).size(38.0, 38.0).radius(19.0).center().bg(Color::WHITE.with_alpha(0.1 + 0.08 * lit)).scale(press).child(icon("close", 14.0, TEXT));
    ui.render(scene, text_system, shut, Rect::new(20.0, 20.0, 38.0, 38.0));
    if !past.is_empty() && h > 640.0 {
        let grain = scene.scale();
        let mut cards = row().w_full().justify_center().gap(12.0);
        for (i, song) in past.iter().take(room).enumerate() {
            cards = cards.child(past_card(shell, ui, i, song, grain));
        }
        let shelf = col().w_full().gap(12.0).align_center().child(text(tr_str("Recognised before"), bold(13.0, TEXT_TERTIARY))).child(cards);
        ui.render(scene, text_system, shelf, Rect::new(0.0, h - 118.0, w, 96.0));
    }
    scene.pop_opacity();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> SongItem {
        serde_json::from_value(serde_json::json!({ "id": id, "title": id, "artists": [], "thumbnail": "", "explicit": false })).unwrap()
    }

    #[test]
    fn a_song_heard_again_moves_to_the_front() {
        let past = ["a", "b", "c"].iter().fold(Vec::new(), |past, id| with_newest(past, &song(id)));
        let past = with_newest(past, &song("a"));
        assert_eq!(past.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["a", "c", "b"]);
        let many = (0..30).fold(Vec::new(), |past, i| with_newest(past, &song(&i.to_string())));
        assert_eq!((many.len(), many[0].id.as_str()), (KEPT, "29"));
    }
}
