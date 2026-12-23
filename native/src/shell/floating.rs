use super::LyricsState;
use super::settings_prefs::{pref_bool, pref_f32, set_pref};
use super::{lyrics, Shell, WindowRequest};
use crate::gfx::{Color, Rect, Scene, TextSystem};
use crate::pages::Covers;
use crate::theme::{bold, font, PANEL, SURFACE, TEXT, TEXT_SECONDARY, TEXT_TERTIARY};
use crate::ui::{col, icon, id, image, row, text_raw, El, Id, Ui};
use crate::widgets::{bounce, hover};
use serde_json::json;

pub(crate) const WIDTH: f32 = 420.0;
pub(crate) const HEIGHT: f32 = 92.0;
const COVER: f32 = 64.0;
const ON: &[&str] = &["floating", "on"];

#[derive(Clone, PartialEq)]
pub(crate) struct Shown {
    song: Option<String>,
    line: Option<usize>,
    words: bool,
    playing: bool,
}

fn tidy(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn small<'a>(ui: &mut Ui, me: Id, name: &'static str, size: f32) -> El<'a> {
    let lit = hover(ui, me);
    let press = bounce(ui, me, 1.0, 0.9);
    row().id(me).size(size, size).radius(size * 0.5).center().no_shrink().bg(Color::WHITE.with_alpha(0.06 + 0.12 * lit)).scale(press).child(icon(name, size * 0.42, TEXT))
}

impl Shell {
    pub(crate) fn floating_on(&self) -> bool {
        cfg!(any(target_os = "linux", windows)) && pref_bool(&self.settings, ON, false)
    }

    pub(crate) fn set_floating(&mut self, on: bool) {
        set_pref(&mut self.settings, ON, json!(on));
        self.backend.update_settings(self.settings.clone());
    }

    pub(crate) fn floating_spot(&self) -> Option<(f64, f64)> {
        let at = |key: &str| pref_f32(&self.settings, &["floating", key], f32::NAN) as f64;
        Some((at("x"), at("y"))).filter(|(x, y)| x.is_finite() && y.is_finite())
    }

    pub(crate) fn keep_floating_spot(&mut self, x: i32, y: i32) {
        if self.floating_spot() != Some((x as f64, y as f64)) {
            set_pref(&mut self.settings, &["floating", "x"], json!(x));
            set_pref(&mut self.settings, &["floating", "y"], json!(y));
            self.backend.update_settings(self.settings.clone());
        }
    }

    fn floating_clock(&self) -> f64 {
        (self.position() + self.lyrics_offset_ms() as f64 / 1000.0).max(0.0)
    }

    pub(crate) fn prepare_floating(&mut self) {
        if let (LyricsState::Nothing, Some(song)) = (&self.lyrics, self.current.clone()) {
            self.lyrics = LyricsState::Finding;
            self.backend.lyrics(song, crate::backend::LyricsPick::Usual);
        }
    }

    pub(crate) fn picture_landed(&mut self) -> bool {
        std::mem::take(&mut self.picture_landed)
    }

    pub(crate) fn floating_shown(&self) -> Shown {
        Shown {
            song: self.current.as_ref().map(|song| song.id.clone()),
            line: lyrics::sung_line(self.shown_lyrics(), self.floating_clock()),
            words: matches!(self.shown_lyrics(), LyricsState::Found(_)),
            playing: self.playing(),
        }
    }

    pub(crate) fn draw_floating(&mut self, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, h: f32, scale: f32) {
        if ui.clicked(id("float-prev")) {
            self.previous();
        }
        if ui.clicked(id("float-play")) {
            self.toggle_play();
        }
        if ui.clicked(id("float-next")) {
            self.next();
        }
        if ui.clicked(id("float-close")) {
            self.set_floating(false);
        }
        #[cfg(any(target_os = "linux", windows))]
        if ui.clicked(id("float-cover")) {
            self.window_request = Some(WindowRequest::Show);
        }
        let song = self.current.clone();
        let now = self.floating_clock();
        let (sung, coming) = lyrics::sung_and_next(self.shown_lyrics(), now);
        let title = song.as_ref().map_or_else(|| crate::i18n::tr_str("Nothing playing").to_string(), |s| s.title.clone());
        let artist = song.as_ref().map(|s| s.artist_names()).unwrap_or_default();
        let (top, below) = match sung {
            Some(line) => (tidy(line), coming.map(tidy).unwrap_or_else(|| title.clone())),
            None => (title, artist),
        };
        let art = song.as_ref().filter(|s| !s.thumbnail.is_empty()).and_then(|s| Covers::new(&mut self.images, &self.backend, scale).get(&s.thumbnail, COVER, COVER));
        let cover = row().id(id("float-cover")).size(COVER, COVER).no_shrink().radius(10.0).clip().center().bg(SURFACE);
        let cover = match art {
            Some(art) => cover.child(image(art).size(COVER, COVER)),
            None => cover.child(icon("music", 22.0, TEXT_TERTIARY)),
        };
        let words = col()
            .grow(1.0)
            .min_w(0.0)
            .gap(4.0)
            .justify_center()
            .child(text_raw(top, bold(16.0, TEXT).line_height(1.18).lines(2)))
            .child(text_raw(below, font(12.0, TEXT_SECONDARY).lines(1)));
        let inside = ui.input.pointer.is_some();
        let play = if self.playing() { "pause" } else { "play" };
        let body = row()
            .w_full()
            .h_full()
            .px(14.0)
            .gap(12.0)
            .align_center()
            .bg(PANEL)
            .child(cover)
            .child(words)
            .child_if(inside, || row().gap(6.0).align_center().no_shrink().child(small(ui, id("float-prev"), "skipTriangleBack", 28.0)).child(small(ui, id("float-play"), play, 34.0)).child(small(ui, id("float-next"), "skipTriangle", 28.0)).child(small(ui, id("float-close"), "close", 24.0)));
        ui.render(scene, text_system, body, Rect::new(0.0, 0.0, w, h));
    }
}
