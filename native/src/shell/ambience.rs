use super::settings::{card_group, page_title, row_divider, slider_row, toggle_row, toggle_row_note};
use super::settings_prefs::{animations_enabled, pref_bool, pref_f32, pref_str, set_pref};
use super::desk::{DESK, DESK_DIM, DESK_FILM, DESK_PLAYER, DESK_QUALITY, DESK_STYLE, DESK_STYLES, DESK_WORDS};
use super::film::QUALITIES;
use super::Shell;
use crate::audio::Pulse;
use crate::gfx::{Color, Fill, Rect};
use crate::glow::{Glow, Light, Wish};
use crate::theme::{bold, BORDER_SUBTLE, TEXT, TEXT_SECONDARY};
use crate::widgets::{bounce, hover};
use crate::ui::{col, div, id, id_at, paint, row, text, El, Ui};
use serde_json::json;

const LIGHT: &[&str] = &["ambience", "light"];
const CALM: &[&str] = &["ambience", "calm"];
const PLAIN: [[f32; 3]; 2] = [[1.0, 0.94, 0.86], [0.7, 0.82, 1.0]];

#[derive(Default)]
pub(crate) struct Ambience {
    glow: Option<Glow>,
    asked: String,
    tones: Option<[[f32; 3]; 2]>,
    told: Option<(bool, [[f32; 3]; 2], [u32; 2], [bool; 3], bool)>,
    sample: Option<Light>,
    pulse: Option<Pulse>,
}

impl Shell {
    pub(crate) fn light_on(&self) -> bool {
        cfg!(windows) && pref_bool(&self.settings, LIGHT, false)
    }

    pub(crate) fn set_light(&mut self, on: bool) {
        set_pref(&mut self.settings, LIGHT, json!(on));
        self.backend.update_settings(self.settings.clone());
    }

    pub(crate) fn calm_ambience(&self) -> bool {
        pref_bool(&self.settings, CALM, false)
    }

    fn light_ways(&self) -> [bool; 3] {
        [("everyScreen", false), ("twoTones", true), ("sparks", true)].map(|(key, usual)| pref_bool(&self.settings, &["ambience", key], usual))
    }

    pub(crate) fn cover_tones(&mut self, song_id: &str, grid: Option<Vec<f32>>) {
        if self.ambience.asked == song_id {
            self.ambience.tones = grid.map(|g| true_tones(&g));
        }
    }

    pub(super) fn ask_tones(&mut self, song: &vinyl_core::youtube::models::SongItem) {
        if self.ambience.asked != song.id {
            self.ambience.asked = song.id.clone();
            self.backend.cover_tones(song.id.clone(), self.backend.downloads.song_cover(song));
        }
    }

    pub(super) fn ambience_tone(&self) -> Option<Color> {
        self.ambience.tones.map(|[[r, g, b], _]| Color::rgba(r, g, b, 1.0))
    }

    pub(crate) fn sync_light(&mut self) {
        let Some(song) = self.current.clone().filter(|_| self.light_on()) else {
            if self.ambience.glow.take().is_some() {
                self.ambience = Ambience::default();
            }
            return;
        };
        self.player.measure_theme_audio(true);
        self.ask_tones(&song);
        let playing = self.playing();
        let tones = self.ambience.tones.unwrap_or(PLAIN);
        let size = [pref_f32(&self.settings, &["ambience", "strength"], 0.75), pref_f32(&self.settings, &["ambience", "reach"], 0.7)];
        let ways = self.light_ways();
        let calm = self.calm_ambience();
        let told = (playing, tones, size.map(f32::to_bits), ways, calm);
        let pulse = self.player.pulse();
        let same = self.ambience.pulse.as_ref().is_some_and(|p| p.same(&pulse));
        if same && self.ambience.told == Some(told) {
            return;
        }
        let wish = Wish { playing, tones, pulse: Some(pulse.clone()), strength: size[0], reach: size[1], every_screen: ways[0], two: ways[1], sparks: ways[2], calm };
        match &self.ambience.glow {
            Some(glow) => glow.tell(wish),
            None => self.ambience.glow = Some(Glow::start(wish)),
        }
        self.ambience.told = Some(told);
        self.ambience.pulse = Some(pulse);
    }
}

fn lit(c: [f32; 3]) -> [f32; 3] {
    let top = c[0].max(c[1]).max(c[2]).max(0.01);
    c.map(|v| v * top.max(0.88) / top)
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>().sqrt()
}

fn true_tones(pixels: &[f32]) -> [[f32; 3]; 2] {
    let mut bins = std::collections::BTreeMap::<[u8; 3], ([f32; 3], f32)>::new();
    for p in pixels.chunks_exact(4).filter(|p| p[3] > 0.5) {
        let color = [p[0], p[1], p[2]];
        let (sum, count) = bins.entry(color.map(|v| (v * 11.99) as u8)).or_default();
        sum.iter_mut().zip(color).for_each(|(s, v)| *s += v);
        *count += 1.0;
    }
    let all: f32 = bins.values().map(|b| b.1).sum();
    let bins: Vec<([f32; 3], f32)> = bins.into_values().map(|(sum, count)| (sum.map(|v| v / count), count / all.max(1.0))).collect();
    let mut found: Vec<([f32; 3], f32)> = bins
        .iter()
        .filter_map(|(middle, _)| {
            let near = || bins.iter().filter(|(c, _)| apart(*c, *middle) < 0.17);
            let share: f32 = near().map(|b| b.1).sum();
            let mean = near().fold([0.0; 3], |sum, (c, n)| std::array::from_fn(|i| sum[i] + c[i] * n / share));
            let (top, low) = (mean[0].max(mean[1]).max(mean[2]), mean[0].min(mean[1]).min(mean[2]));
            let vivid = top - low;
            (top > 0.2 && share > 0.02 && (vivid > 0.1 || top > 0.4)).then(|| (lit(mean), share.sqrt() * (0.16 + vivid)))
        })
        .collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    let Some(&(first, best)) = found.first() else { return PLAIN };
    let second = found.iter().find(|(c, score)| apart(*c, first) > 0.34 && *score > best * 0.14).map_or(first, |f| f.0);
    [first, second]
}

fn preview<'a>(shell: &mut Shell, ui: &mut Ui, on: bool) -> El<'a> {
    let playing = shell.playing();
    let still = !animations_enabled(&shell.settings);
    let size = [pref_f32(&shell.settings, &["ambience", "strength"], 0.75), pref_f32(&shell.settings, &["ambience", "reach"], 0.7)];
    let ways = shell.light_ways();
    let wish = Wish { playing: on, tones: shell.ambience.tones.unwrap_or(PLAIN), pulse: None, strength: size[0], reach: size[1], every_screen: false, two: ways[1], sparks: false, calm: false };
    let bands = if playing { shell.player.theme_audio() } else { [0.0, 0.3, 0.0, 0.0] };
    if on && !still {
        ui.keep_moving();
    }
    let dt = if still { 0.4 } else { ui.dt().min(0.05) };
    let light = shell.ambience.sample.get_or_insert_with(Light::new);
    light.step(&wish, bands, [1920.0, 1080.0], dt);
    const PARTS: usize = 260;
    let edge: Vec<([[f32; 3]; 2], f32, f32)> = (0..PARTS).map(|i| light.edge(i as f32 / PARTS as f32)).collect();
    paint(move |p, r| {
        let tall = r.h - 26.0;
        let wide = (tall * 16.0 / 9.0).min(r.w - 24.0);
        let s = Rect::new(r.x + (r.w - wide) * 0.5, r.y + 13.0, wide, tall);
        p.scene.fill(s, 12.0, Fill::Linear { from: (s.x, s.y), to: (s.right(), s.bottom()), start: Color::hex(0x17171b), end: Color::hex(0x09090b) });
        p.scene.push_clip(s, 12.0);
        let part = 2.0 * (s.w + s.h) / PARTS as f32;
        for (i, (colors, alpha, wide)) in edge.iter().enumerate() {
            if *alpha < 0.01 {
                continue;
            }
            let at = i as f32 * part;
            let deep = (wide * 0.5).max(3.0);
            for (color, deep) in [(colors[1], deep), (colors[0], deep * 0.34)] {
                let strip = |from: f32| (from.round(), (from + part).round() - from.round());
                let (place, from, to) = if at < s.w {
                    let (x, step) = strip(s.x + at);
                    (Rect::new(x, s.y, step, deep), (s.x, s.y), (s.x, s.y + deep))
                } else if at < s.w + s.h {
                    let (y, step) = strip(s.y + at - s.w);
                    (Rect::new(s.right() - deep, y, deep, step), (s.right(), s.y), (s.right() - deep, s.y))
                } else if at < 2.0 * s.w + s.h {
                    let (x, step) = strip(s.right() - (at - s.w - s.h) - part);
                    (Rect::new(x, s.bottom() - deep, step, deep), (s.x, s.bottom()), (s.x, s.bottom() - deep))
                } else {
                    let (y, step) = strip(s.bottom() - (at - 2.0 * s.w - s.h) - part);
                    (Rect::new(s.x, y, deep, step), (s.x, s.y), (s.x + deep, s.y))
                };
                let color = Color::rgba(color[0], color[1], color[2], 1.0);
                p.scene.fill(place, 0.0, Fill::Linear { from, to, start: color.with_alpha(*alpha), end: color.with_alpha(0.0) });
            }
        }
        p.scene.pop_clip();
    })
    .w_full()
    .h(210.0)
}

fn pick_row<'a>(ui: &mut Ui, key: &'static str, title: &'static str, options: &[&'static str], now: usize) -> (El<'a>, Option<usize>) {
    let mut picked = None;
    let mut choices = row().gap(6.0).no_shrink();
    for (at, option) in options.iter().enumerate() {
        let me = id_at(key, at);
        if ui.clicked(me) {
            picked = Some(at);
        }
        let on = at == now;
        let (lit, press) = (hover(ui, me), bounce(ui, me, 1.02, 0.95));
        let ink = if on { Color::hex(0x101012) } else { TEXT };
        let back = if on { Color::WHITE } else { Color::WHITE.with_alpha(0.08 + 0.08 * lit) };
        choices = choices.child(row().id(me).h(30.0).px(13.0).radius(15.0).center().bg(back).scale(press).child(text(*option, bold(12.5, ink).lines(1))));
    }
    let line = row().w_full().px(20.0).py(12.0).align_center().gap(12.0).child(text(title, bold(14.0, TEXT).lines(1))).child(div().grow(1.0)).child(choices);
    (line, picked)
}

pub(super) fn page<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    let on = shell.light_on();
    let [every, two, sparks] = shell.light_ways();
    let floating = shell.floating_on();
    let (strength, reach) = (pref_f32(&shell.settings, &["ambience", "strength"], 0.75), pref_f32(&shell.settings, &["ambience", "reach"], 0.7));
    let picture = preview(shell, ui, on);
    let (r_on, f_on) = toggle_row_note(ui, id("am-light"), Some("glow"), "Light around the screen", ("It takes the cover's colours and moves with the music", TEXT_SECONDARY), on);
    let (r_every, f_every) = toggle_row(ui, id("am-every"), Some("tv"), "On every screen", every);
    let (r_sparks, f_sparks) = toggle_row(ui, id("am-sparks"), Some("sparkles"), "Sparks on every beat", sparks);
    let (r_two, f_two) = toggle_row(ui, id("am-two"), Some("swap"), "Two colours from the cover", two);
    let (r_float, f_float) = toggle_row(ui, id("am-float"), Some("float"), "Floating lyrics over other windows", floating);
    let percent = |v: f32| format!("{}%", (v * 100.0).round() as i32);
    let (r_strength, strength_to) = slider_row(ui, id("am-strength"), "Brightness", percent(strength), strength, 0.2, 1.0, 0.05);
    let (r_reach, reach_to) = slider_row(ui, id("am-reach"), "Size", percent(reach), reach, 0.3, 1.0, 0.05);
    let desk = shell.desk_on();
    let [film, player, words] = [(DESK_FILM, true), (DESK_PLAYER, true), (DESK_WORDS, false)].map(|(path, usual)| pref_bool(&shell.settings, path, usual));
    let dim = pref_f32(&shell.settings, DESK_DIM, 0.25);
    let (r_desk, f_desk) = toggle_row_note(ui, id("am-desk"), Some("tv"), "Live desktop wallpaper", ("The song's video or its cover, behind your icons", TEXT_SECONDARY), desk);
    let (r_film, f_film) = toggle_row(ui, id("am-desk-film"), Some("play"), "Use the song's video when it has one", film);
    let (r_player, f_player) = toggle_row(ui, id("am-desk-player"), Some("music"), "Player and list in 3D", player);
    let (r_words, f_words) = toggle_row(ui, id("am-desk-words"), Some("lyrics"), "Animated lyrics", words);
    let (r_dim, dim_to) = slider_row(ui, id("am-desk-dim"), "Darken", percent(dim), dim, 0.0, 0.8, 0.05);
    let quality = QUALITIES.iter().position(|q| *q == shell.desk_quality()).unwrap_or(1);
    let (r_quality, quality_to) = pick_row(ui, "am-desk-quality", "Video quality", &["1080p", "720p", "480p"], quality);
    let style = DESK_STYLES.iter().position(|s| *s == pref_str(&shell.settings, DESK_STYLE, "")).unwrap_or(0);
    let (r_style, style_to) = pick_row(ui, "am-desk-style", "Lyrics style", &["Poster", "Classic"], style);
    let (r_pace, pace_to) = pick_row(ui, "am-pace", "Smoothness", &["Monitor", "30 fps"], usize::from(shell.calm_ambience()));
    let mut keep = |path: &[&str], value: serde_json::Value| {
        set_pref(&mut shell.settings, path, value);
        *dirty = true;
    };
    if f_on {
        keep(LIGHT, json!(!on));
    }
    if f_every {
        keep(&["ambience", "everyScreen"], json!(!every));
    }
    if f_sparks {
        keep(&["ambience", "sparks"], json!(!sparks));
    }
    if f_two {
        keep(&["ambience", "twoTones"], json!(!two));
    }
    if f_float {
        keep(&["floating", "on"], json!(!floating));
    }
    for (flipped, path, was) in [(f_desk, DESK, desk), (f_film, DESK_FILM, film), (f_player, DESK_PLAYER, player), (f_words, DESK_WORDS, words)] {
        if flipped {
            keep(path, json!(!was));
        }
    }
    if let Some(v) = quality_to {
        keep(DESK_QUALITY, json!(QUALITIES[v]));
    }
    if let Some(v) = style_to {
        keep(DESK_STYLE, json!(DESK_STYLES[v]));
    }
    if let Some(v) = pace_to {
        keep(CALM, json!(v == 1));
    }
    if let Some(v) = dim_to {
        keep(DESK_DIM, json!(v));
    }
    if let Some(v) = strength_to {
        keep(&["ambience", "strength"], json!(v));
    }
    if let Some(v) = reach_to {
        keep(&["ambience", "reach"], json!(v));
    }
    let light = card_group()
        .child(r_on)
        .child_if(on, row_divider)
        .child_if(on, || r_strength)
        .child_if(on, || r_reach)
        .child_if(on, row_divider)
        .child_if(on, || r_sparks)
        .child_if(on, row_divider)
        .child_if(on, || r_two)
        .child_if(on, row_divider)
        .child_if(on, || r_every);
    let desktop = card_group()
        .child(r_desk)
        .child_if(desk, row_divider)
        .child_if(desk, || r_dim)
        .child_if(desk, row_divider)
        .child_if(desk, || r_film)
        .child_if(desk && film, || r_quality)
        .child_if(desk, row_divider)
        .child_if(desk, || r_player)
        .child_if(desk, row_divider)
        .child_if(desk, || r_words)
        .child_if(desk && words && player, || r_style);
    col()
        .w_full()
        .child(page_title("Ambience"))
        .child(col().w_full().radius(16.0).bg(Color::hex(0x141416)).stroke(1.0, BORDER_SUBTLE).clip().child(picture))
        .child(crate::ui::div().h(10.0))
        .child(light)
        .child(crate::ui::div().h(12.0))
        .child_if(cfg!(windows), || desktop)
        .child_if(cfg!(windows), || crate::ui::div().h(12.0))
        .child_if(cfg!(windows) && (on || desk), || card_group().child(r_pace))
        .child_if(cfg!(windows) && (on || desk), || crate::ui::div().h(12.0))
        .child(card_group().child(r_float))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(parts: &[([f32; 3], usize)]) -> Vec<f32> {
        parts.iter().flat_map(|(c, n)| std::iter::repeat_n([c[0], c[1], c[2], 1.0], *n)).flatten().collect()
    }

    #[test]
    fn the_light_keeps_the_exact_colour_of_the_cover() {
        let near = |a: [f32; 3], b: [f32; 3]| assert!(apart(a, b) < 0.03, "{a:?} {b:?}");
        let pink = true_tones(&cover(&[([0.96, 0.72, 0.8], 300)]));
        near(pink[0], [0.96, 0.72, 0.8]);
        near(pink[1], pink[0]);
        let wine = true_tones(&cover(&[([0.44, 0.11, 0.11], 300), ([0.02, 0.02, 0.02], 300)]));
        near(wine[0], [0.88, 0.22, 0.22]);
        near(wine[1], wine[0]);
    }

    #[test]
    fn two_real_colours_share_the_screen_and_specks_are_ignored() {
        let tones = true_tones(&cover(&[([0.1, 0.2, 0.9], 120), ([0.9, 0.5, 0.1], 100), ([0.1, 0.9, 0.1], 3)]));
        assert!(tones.iter().any(|c| apart(*c, [0.1, 0.2, 0.9]) < 0.03) && tones.iter().any(|c| apart(*c, [0.9, 0.5, 0.1]) < 0.03), "{tones:?}");
        let red = true_tones(&cover(&[([0.7, 0.1, 0.1], 200), ([0.93, 0.93, 0.93], 110)]));
        assert!(red[0][0] > 0.85 && red[0][1] < 0.2 && apart(red[1], [0.93; 3]) < 0.03, "{red:?}");
    }

    #[test]
    fn a_black_and_white_cover_gives_plain_white() {
        let [first, _] = true_tones(&cover(&[([0.5, 0.5, 0.5], 200), ([0.0, 0.0, 0.0], 200)]));
        assert!(first.iter().all(|v| (v - 0.88).abs() < 0.02), "{first:?}");
        assert_eq!(true_tones(&cover(&[([0.02, 0.02, 0.02], 200)])), PLAIN);
        assert_eq!(true_tones(&[]), PLAIN);
    }
}
