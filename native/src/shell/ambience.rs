use super::settings::{card_group, page_title, row_divider, slider_row, toggle_row, toggle_row_note};
use super::settings_prefs::{animations_enabled, pref_bool, pref_f32, set_pref};
use super::visualizer::{from_hue, hue};
use super::Shell;
use crate::audio::Pulse;
use crate::gfx::{Color, Fill, Rect};
use crate::glow::{Glow, Light, Wish};
use crate::theme::{font, BORDER_SUBTLE, TEXT_SECONDARY};
use crate::ui::{col, id, paint, text, El, Ui};
use serde_json::json;

const LIGHT: &[&str] = &["ambience", "light"];
const PLAIN: [[f32; 3]; 2] = [[1.0, 0.94, 0.86], [0.7, 0.82, 1.0]];

#[derive(Default)]
pub(crate) struct Ambience {
    glow: Option<Glow>,
    asked: String,
    tones: Option<[[f32; 3]; 2]>,
    told: Option<(bool, [[f32; 3]; 2], [u32; 2], [bool; 3])>,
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

    fn light_ways(&self) -> [bool; 3] {
        [("everyScreen", false), ("twoTones", false), ("sparks", true)].map(|(key, usual)| pref_bool(&self.settings, &["ambience", key], usual))
    }

    pub(crate) fn cover_tones(&mut self, song_id: &str, grid: Option<Vec<f32>>) {
        if self.ambience.asked == song_id {
            self.ambience.tones = grid.map(|g| true_tones(&g));
        }
    }

    pub(crate) fn sync_light(&mut self) {
        let Some(song) = self.current.clone().filter(|_| self.light_on()) else {
            if self.ambience.glow.take().is_some() {
                self.ambience = Ambience::default();
            }
            return;
        };
        self.player.measure_theme_audio(true);
        if self.ambience.asked != song.id {
            self.ambience.asked = song.id.clone();
            let url = self.backend.downloads.song_cover(&song);
            self.backend.cover_tones(song.id, url);
        }
        let playing = self.playing();
        let tones = self.ambience.tones.unwrap_or(PLAIN);
        let size = [pref_f32(&self.settings, &["ambience", "strength"], 0.75), pref_f32(&self.settings, &["ambience", "reach"], 0.7)];
        let ways = self.light_ways();
        let told = (playing, tones, size.map(f32::to_bits), ways);
        let pulse = self.player.pulse();
        let same = self.ambience.pulse.as_ref().is_some_and(|p| p.same(&pulse));
        if same && self.ambience.told == Some(told) {
            return;
        }
        let wish = Wish { playing, tones, pulse: Some(pulse.clone()), strength: size[0], reach: size[1], every_screen: ways[0], two: ways[1], sparks: ways[2] };
        match &self.ambience.glow {
            Some(glow) => glow.tell(wish),
            None => self.ambience.glow = Some(Glow::start(wish)),
        }
        self.ambience.told = Some(told);
        self.ambience.pulse = Some(pulse);
    }
}

fn flame(h: f32, s: f32) -> [f32; 3] {
    let c = from_hue(h, s.clamp(0.72, 0.86), 1.0);
    [c.r, c.g, c.b]
}

fn true_tones(grid: &[f32]) -> [[f32; 3]; 2] {
    let cells: Vec<(f32, f32, f32)> = grid.chunks_exact(4).map(|c| hue(Color::rgba(c[0], c[1], c[2], 1.0))).collect();
    let vivid: Vec<(f32, f32, f32)> = cells.iter().copied().filter(|c| c.1 * c.2 > 0.13 && c.2 > 0.16).collect();
    let apart = |a: f32, b: f32| (a - b).abs().min(1.0 - (a - b).abs());
    let weight = |h: f32| vivid.iter().filter(|c| apart(c.0, h) < 0.05).map(|c| c.1 * c.2).sum::<f32>();
    let enough = cells.len() as f32 * 0.012;
    let best = |taken: Option<f32>| {
        vivid
            .iter()
            .filter(|c| taken.is_none_or(|t| apart(t, c.0) > 0.1))
            .map(|c| (weight(c.0), c.0, c.1))
            .filter(|(w, ..)| *w >= enough)
            .max_by(|a, b| a.0.total_cmp(&b.0))
    };
    let Some((_, first, rich)) = best(None) else { return PLAIN };
    let second = best(Some(first)).map_or_else(|| flame((first + 0.045).fract(), rich), |(_, h, s)| flame(h, s));
    [flame(first, rich), second]
}

fn preview<'a>(shell: &mut Shell, ui: &mut Ui, on: bool) -> El<'a> {
    let playing = shell.playing();
    let still = !animations_enabled(&shell.settings);
    let size = [pref_f32(&shell.settings, &["ambience", "strength"], 0.75), pref_f32(&shell.settings, &["ambience", "reach"], 0.7)];
    let ways = shell.light_ways();
    let wish = Wish { playing: on, tones: shell.ambience.tones.unwrap_or(PLAIN), pulse: None, strength: size[0], reach: size[1], every_screen: false, two: ways[1], sparks: false };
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
    col()
        .w_full()
        .child(page_title("Ambience"))
        .child(col().w_full().radius(16.0).bg(Color::hex(0x141416)).stroke(1.0, BORDER_SUBTLE).clip().child(picture))
        .child(crate::ui::div().h(10.0))
        .child(light)
        .child(text("The light rests when the music stops, and hides while a game or a video fills the screen.", font(12.5, TEXT_SECONDARY)).margin(10.0, 8.0, 16.0, 8.0))
        .child(card_group().child(r_float))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(parts: &[([f32; 3], usize)]) -> Vec<f32> {
        parts.iter().flat_map(|(c, n)| std::iter::repeat_n([c[0], c[1], c[2], 1.0], *n)).flatten().collect()
    }

    #[test]
    fn a_red_cover_gives_only_reds() {
        let tones = true_tones(&cover(&[([0.7, 0.1, 0.1], 200), ([0.9, 0.9, 0.9], 60), ([0.1, 0.5, 0.12], 2)]));
        assert!(tones.iter().all(|[r, g, b]| r > g && r > b), "{tones:?}");
    }

    #[test]
    fn two_real_colours_share_the_screen_and_grey_stays_white() {
        let tones = true_tones(&cover(&[([0.1, 0.2, 0.8], 120), ([0.9, 0.5, 0.1], 100)]));
        assert!(tones[0][2] > tones[0][0] && tones[1][0] > tones[1][2], "{tones:?}");
        assert_eq!(true_tones(&cover(&[([0.5, 0.5, 0.5], 200)])), PLAIN);
        assert_eq!(true_tones(&[]), PLAIN);
    }
}
