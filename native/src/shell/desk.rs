use super::cover_fade::cover;
use super::film::{fitted, over, QUALITIES};
use super::floating::steady;
use super::karaoke::round;
use super::player::{clock, wash};
use super::settings_prefs::{animated_covers_enabled, animations_enabled, canvas_high_quality, pref_bool, pref_f32, set_pref, yt_video_enabled};
use super::{Shell, WindowRequest};
use crate::gfx::{Color, Fill, ImageId, Rect, Scene, TextSystem};
use crate::theme::{bold, font};
use crate::transport::{play_glyph, scrubbed, skip_glyph};
use crate::ui::{col, div, icon, id, row, text_raw, Curve, El, Ui};
use serde_json::json;
use vinyl_core::youtube::models::SongItem;

pub(super) const DESK: &[&str] = &["ambience", "desk"];
pub(super) const DESK_FILM: &[&str] = &["ambience", "deskVideo"];
pub(super) const DESK_PLAYER: &[&str] = &["ambience", "deskPlayer"];
pub(super) const DESK_WORDS: &[&str] = &["ambience", "deskWords"];
pub(super) const DESK_QUALITY: &[&str] = &["ambience", "deskQuality"];
pub(super) const DESK_DIM: &[&str] = &["ambience", "deskDim"];
const SIDES: [&str; 5] = ["desk-side-0", "desk-side-1", "desk-side-2", "desk-side-3", "desk-side-4"];
const TILT: f32 = 1.02;

#[derive(Default)]
pub(crate) struct DeskUi {
    pub visible: bool,
    asked: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    x: f32,
    size: f32,
    turn: f32,
    alpha: f32,
}

fn pose(away: f32, size: f32) -> Pose {
    let near = away.abs().min(1.0);
    let x = away.signum() * (near * size * 0.76 + (away.abs() - 1.0).max(0.0) * size * 0.36);
    Pose { x, size: size * (1.0 - 0.14 * near), turn: -away.clamp(-1.0, 1.0) * TILT, alpha: (3.0 - away.abs()).clamp(0.0, 1.0) }
}

struct Column {
    x: f32,
    wide: f32,
    at: f32,
    tall: f32,
    inset: f32,
    share: f32,
}

fn columns(middle: f32, size: f32, turn: f32, scale: f32) -> Vec<Column> {
    let deep = size * 2.6;
    let (sin, cos) = turn.sin_cos();
    let seen = |u: f32| u * cos * deep / (deep + u * sin);
    let half = size * 0.5;
    let (from, to) = ((middle + seen(-half)) * scale, (middle + seen(half)) * scale);
    let bend = size * 0.045;
    (from.floor() as i32..to.ceil() as i32)
        .filter_map(|px| {
            let (left, right) = ((px as f32).max(from), (px as f32 + 1.0).min(to));
            let dx = (left + right) * 0.5 / scale - middle;
            let u = (dx * deep / (cos * deep - dx * sin)).clamp(-half, half);
            let edge = half - u.abs();
            let cut = if edge < bend { bend - (bend * bend - (bend - edge).powi(2)).max(0.0).sqrt() } else { 0.0 };
            let tall = (half - cut) * 2.0 * deep / (deep + u * sin);
            (right > left && tall > 0.0).then(|| Column { x: px as f32 / scale, wide: 1.0 / scale, at: u / size + 0.5, tall, inset: cut / size, share: right - left })
        })
        .collect()
}

struct Card {
    image: ImageId,
    middle: (f32, f32),
    pose: Pose,
    alpha: f32,
    mirror: f32,
}

fn card(scene: &mut Scene, card: &Card) {
    let Card { image, middle: (x, y), pose, alpha, mirror } = *card;
    let shade = 0.42 * (pose.turn.abs() / TILT).min(1.0);
    for c in columns(x + pose.x, pose.size, pose.turn, scene.scale()) {
        let place = Rect::new(c.x, y - c.tall * 0.5, c.wide, c.tall);
        scene.image_uv(image, place, [c.at, c.inset, c.at, 1.0 - c.inset], 0.0, alpha * c.share);
        if shade > 0.01 {
            scene.fill(place, 0.0, Color::BLACK.with_alpha(shade * alpha * c.share));
        }
        if mirror > 0.01 {
            let low = y + c.tall * 0.5 + 3.0;
            let deep = c.tall * 0.34;
            let ramp = Some(((0.0, low + deep), (0.0, low)));
            scene.image_uv_ramped(image, Rect::new(c.x, low, c.wide, deep), [c.at, 1.0, c.at, 0.66], alpha * mirror * c.share * (1.0 - shade), [ramp, None]);
        }
    }
}

impl Shell {
    pub(crate) fn desk_on(&self) -> bool {
        cfg!(windows) && pref_bool(&self.settings, DESK, false)
    }

    pub(crate) fn set_desk(&mut self, on: bool) {
        set_pref(&mut self.settings, DESK, json!(on));
        self.backend.update_settings(self.settings.clone());
    }

    pub(crate) fn desk_film(&self) -> bool {
        self.desk_on() && pref_bool(&self.settings, DESK_FILM, true)
    }

    pub(super) fn desk_quality(&self) -> u32 {
        let usual = if pref_bool(&self.settings, &["behavior", "dataSaver"], false) { 480 } else { 720 };
        Some(pref_f32(&self.settings, DESK_QUALITY, 0.0) as u32).filter(|q| QUALITIES.contains(q)).unwrap_or(usual)
    }

    pub(crate) fn desk_shows(&self) -> bool {
        self.desk.visible && self.desk_on()
    }

    pub(crate) fn film_whole(&self) -> bool {
        let square = yt_video_enabled(&self.settings) && (self.full_open || self.full_progress.is_some()) && !self.hidden;
        self.film.open || (self.desk_film() && !square)
    }

    pub(crate) fn has_desk_song(&self) -> bool {
        self.current.is_some()
    }

    pub(crate) fn prepare_desk(&mut self, visible: bool) {
        self.desk.visible = visible;
        let Some(song) = self.current.clone().filter(|_| visible) else { return };
        self.prepare_floating();
        if self.desk.asked == song.id {
            return;
        }
        self.desk.asked = song.id.clone();
        if animated_covers_enabled(&self.settings) && self.canvas.as_ref().is_none_or(|c| c.song_id() != song.id) {
            self.backend.canvas(song.clone(), canvas_high_quality(&self.settings));
        }
        if self.wants_film() && self.film.stream_of(&song.id).is_none() {
            self.ask_film(song);
        }
    }

    fn desk_actions(&mut self, ui: &mut Ui) {
        let hit = |name: &'static str| ui.clicked(id(name));
        if hit("desk-prev") {
            self.previous();
        }
        if hit("desk-play") {
            self.toggle_play();
        }
        if hit("desk-next") {
            self.next();
        }
        if hit("desk-like") {
            self.toggle_like();
        }
        if hit(SIDES[2]) {
            self.window_request = Some(WindowRequest::Show);
        }
        for (at, name) in SIDES.iter().enumerate().filter(|(at, _)| *at != 2) {
            let index = (self.index + at).checked_sub(2).filter(|i| *i < self.queue.len());
            if let Some(index) = index.filter(|_| hit(name)) {
                self.play_index(index);
                break;
            }
        }
        let seek = id("desk-seek");
        if let Some(share) = ui.scrub_fraction(seek).filter(|_| ui.released_from(seek) || ui.clicked(seek)) {
            self.seek(f64::from(share) * self.duration());
        }
    }

    pub(crate) fn draw_desk(&mut self, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, (w, h): (f32, f32), bar: f32) {
        self.desk_actions(ui);
        let Some(song) = self.current.clone() else { return };
        let anim = animations_enabled(&self.settings);
        let playing = self.playing();
        if playing {
            ui.keep_moving();
        }
        let full = Rect::new(0.0, 0.0, w, h);
        let url = self.backend.downloads.song_cover(&song);
        let picture = self.yt_video_image.filter(|_| self.desk_film() && self.yt_video.as_ref().is_some_and(|v| v.song_id() == song.id));
        let rolling = ui.flag(id("desk-rolling"), picture.is_some(), if anim { 0.9 } else { 0.0 });
        if rolling < 0.999 || picture.is_none() {
            wash(self, ui, scene, w, h, ui.time(), &url, anim);
        }
        if let Some(picture) = picture {
            let aspect = self.yt_video.as_ref().map_or(16.0 / 9.0, |v| v.aspect());
            let (place, uv) = fitted(aspect, full, true);
            scene.image_uv(picture, place, uv, 0.0, rolling);
        }
        let dim = pref_f32(&self.settings, DESK_DIM, 0.25).clamp(0.0, 0.8);
        scene.fill(full, 0.0, Color::BLACK.with_alpha(dim));

        let position = steady(ui, self.position(), playing);
        let now = self.on_lyrics(position);
        let player = pref_bool(&self.settings, DESK_PLAYER, true);
        let foot = if player { bar + h * (0.07 + 0.16 * rolling) } else { bar + h * 0.07 };
        if pref_bool(&self.settings, DESK_WORDS, true) {
            over(self, scene, text_system, full, foot, now);
        }
        if player {
            self.desk_player(ui, scene, text_system, &song, (w, h, bar), (position, rolling), anim);
        }
    }

    fn desk_player(&mut self, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, song: &SongItem, (w, h, bar): (f32, f32, f32), (position, rolling): (f64, f32), anim: bool) {
        let big = h * 0.32;
        let small = h * 0.12;
        let strip = small + 24.0 + (h * 0.36).clamp(280.0, 420.0);
        let mix = |a: f32, b: f32| a + (b - a) * rolling;
        let size = mix(big, small);
        let low = h - bar - h * 0.045 - small * 0.5;
        let middle = (mix(w * 0.5, (w - strip) * 0.5 + small * 0.5), mix(h * 0.34, low));
        if rolling > 0.01 {
            let shade = Rect::new(0.0, h * 0.62, w, h * 0.38);
            scene.fill(shade, 0.0, Fill::Linear { from: (0.0, shade.y), to: (0.0, h), start: Color::BLACK.with_alpha(0.0), end: Color::BLACK.with_alpha(0.62 * rolling) });
        }

        let at = ui.anim(id("desk-at"), self.index as f32, if anim { 0.7 } else { 0.0 }, Curve::Ios);
        let sway = if anim { (ui.time() * 0.55).sin() * 0.2 } else { 0.0 };
        let mut near: Vec<(usize, f32)> = (0..self.queue.len()).map(|i| (i, i as f32 - at)).filter(|(_, away)| away.abs() < 3.0).collect();
        near.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        let scale = scene.scale();
        for (index, away) in near {
            let mine = index == self.index;
            let alone = if mine { 1.0 } else { (1.0 - rolling * 1.6).max(0.0) };
            if alone <= 0.01 {
                continue;
            }
            let one = self.queue[index].clone();
            let url = self.backend.downloads.song_cover(&one);
            let mut pose = pose(away, size);
            pose.turn += sway * (1.0 - away.abs().min(1.0));
            let alpha = pose.alpha * alone;
            let live = self.canvas_image.filter(|_| mine && picture_is(self, &song.id));
            let art = cover(ui, crate::ui::sub(id("desk-art"), id(&one.id)), &url, anim, |u| self.images.get(&self.backend, u, big, big, scale));
            let shadow = Rect::new(middle.0 + pose.x - pose.size * 0.42, middle.1 - pose.size * 0.42, pose.size * 0.84, pose.size * 0.9);
            scene.soft(shadow, 20.0, pose.size * 0.16, Color::BLACK.with_alpha(0.42 * alpha));
            let layers: Vec<(ImageId, f32)> = match live {
                Some(live) => vec![(live, 1.0)],
                None => [art.under, art.over].into_iter().flatten().collect(),
            };
            for (image, share) in layers {
                card(scene, &Card { image, middle, pose, alpha: alpha * share, mirror: 0.3 * (1.0 - rolling) });
            }
            let slot = (index + 2).checked_sub(self.index).filter(|s| *s < SIDES.len());
            if let Some(slot) = slot.filter(|_| mine || rolling < 0.3) {
                let (left, right) = if mine { (-0.5, 0.5) } else if away < 0.0 { (-0.36, 0.02) } else { (-0.02, 0.36) };
                let x = middle.0 + pose.x;
                let place = Rect::new(x + left * pose.size, middle.1 - pose.size * 0.5, (right - left) * pose.size, pose.size);
                ui.render(scene, text_system, div().id(id(SIDES[slot])).w_full().h_full(), place);
            }
        }

        let strong = ((rolling - 0.5).abs() * 2.0).clamp(0.0, 1.0);
        if strong <= 0.01 {
            return;
        }
        scene.push_opacity(strong);
        let position = scrubbed(ui, id("desk-seek"), position, self.duration());
        if rolling < 0.5 {
            let top = middle.1 + big * 0.5 + h * 0.05;
            let wide = (w * 0.6).min(900.0);
            ui.render(scene, text_system, names(song, h * 0.036, true), Rect::new((w - wide) * 0.5, top, wide, h * 0.085));
            let controls = self.desk_controls(ui, h * 0.048).justify_center();
            ui.render(scene, text_system, controls, Rect::new((w - wide) * 0.5, top + h * 0.1, wide, h * 0.056));
            self.desk_seek(ui, scene, text_system, Rect::new((w - big * 1.5) * 0.5, top + h * 0.178, big * 1.5, 14.0), position);
        } else {
            let left = (w - strip) * 0.5 + small + 24.0;
            let wide = strip - small - 24.0;
            let top = low - small * 0.5;
            ui.render(scene, text_system, names(song, h * 0.022, false), Rect::new(left, top - 2.0, wide, small * 0.44));
            let controls = self.desk_controls(ui, h * 0.034);
            ui.render(scene, text_system, controls, Rect::new(left - 6.0, top + small * 0.45, wide, small * 0.33));
            self.desk_seek(ui, scene, text_system, Rect::new(left, top + small - 14.0, wide, 14.0), position);
        }
        scene.pop_opacity();
    }

    fn desk_controls<'a>(&self, ui: &mut Ui, size: f32) -> El<'a> {
        let [back, play, on, like] = ["desk-prev", "desk-play", "desk-next", "desk-like"].map(id);
        let (went_back, went_on) = (ui.clicked(back), ui.clicked(on));
        let skip = (size * 0.4, size * 0.29);
        let glyph = skip_glyph(ui, back, true, went_back, skip, Color::WHITE);
        let prev = round(ui, back, size, glyph);
        let glyph = play_glyph(ui, play, self.playing(), (size * 0.36, size * 0.42), Color::WHITE);
        let play = round(ui, play, size * 1.15, glyph);
        let glyph = skip_glyph(ui, on, false, went_on, skip, Color::WHITE);
        let next = round(ui, on, size, glyph);
        let heart = icon(if self.current_liked() { "heartFilled" } else { "heart" }, size * 0.42, Color::WHITE);
        let like = round(ui, like, size, heart);
        row().w_full().h_full().align_center().gap(size * 0.26).child(prev).child(play).child(next).child(like)
    }

    fn desk_seek(&mut self, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, place: Rect, position: f64) {
        let seek = id("desk-seek");
        let duration = self.duration();
        let share = if duration > 0.0 { (position / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let grab = crate::widgets::hover(ui, seek);
        ui.render(scene, text_system, div().id(seek).w_full().h_full(), place);
        let thick = 4.0 + 2.0 * grab;
        let track = Rect::new(place.x, place.y + (place.h - thick) * 0.5, place.w, thick);
        scene.fill(track, thick * 0.5, Color::WHITE.with_alpha(0.24));
        scene.fill(Rect::new(track.x, track.y, (track.w * share).max(thick), thick), thick * 0.5, Color::WHITE.with_alpha(0.94));
        let style = font(12.5, Color::WHITE.with_alpha(0.7)).lines(1);
        let times = row().w_full().justify_between().child(text_raw(clock(position), style.clone())).child(text_raw(clock(duration), style));
        ui.render(scene, text_system, times, Rect::new(place.x, place.y + 17.0, place.w, 16.0));
    }
}

fn picture_is(shell: &Shell, song_id: &str) -> bool {
    shell.canvas.as_ref().is_some_and(|c| c.song_id() == song_id)
}

fn names<'a>(song: &SongItem, size: f32, middle: bool) -> El<'a> {
    let title = text_raw(song.title.clone(), bold(size, Color::WHITE).line_height(1.2).tracking(-0.025).lines(1));
    let by = text_raw(song.artist_names(), font(size * 0.58, Color::WHITE.with_alpha(0.76)).lines(1));
    let names = col().w_full().gap(size * 0.12).child(title).child(by);
    if middle {
        names.align_center()
    } else {
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_playing_cover_faces_you_and_the_others_turn_towards_it() {
        let (left, middle, right) = (pose(-1.0, 300.0), pose(0.0, 300.0), pose(1.0, 300.0));
        assert_eq!((middle.x, middle.turn, middle.size), (0.0, 0.0, 300.0));
        assert!(left.x == -right.x && left.turn == -right.turn && right.size < 300.0);
        assert!(pose(2.0, 300.0).x > right.x && pose(3.0, 300.0).alpha == 0.0);
    }

    #[test]
    fn a_flat_cover_keeps_its_shape_and_a_turned_one_narrows() {
        let flat = columns(400.0, 200.0, 0.0, 1.0);
        assert_eq!(flat.len(), 200);
        assert!((flat[100].tall - 200.0).abs() < 0.01 && flat[0].tall < 200.0);
        let turned = columns(400.0, 200.0, -TILT, 1.0);
        assert!(turned.len() < 130, "{}", turned.len());
        let (a, b) = (turned[20].tall, turned[turned.len() - 20].tall);
        assert!(b > a, "{a} {b}");
        assert!(turned.windows(2).all(|c| c[0].at < c[1].at && c[0].x < c[1].x));
        assert!(turned.iter().all(|c| (0.0..=1.0).contains(&c.at) && c.share <= 1.0));
    }
}
