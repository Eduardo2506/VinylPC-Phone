use super::effect_pictures::{dot, trace, Point, STAGE, STAGE_LINE};
use super::effects::{card, chips, fold, knob, note, segments, slide, switch_row, SOFT};
use crate::audio::crossmix::{style::STYLES, Taste};
use super::settings::{back_button, page_title};
use super::settings_prefs::{pref_bool, pref_f32, pref_str, set_pref};
use super::{transition_picture, Shell};
use crate::gfx::{Color, Rect};
use crate::theme::font;
use crate::ui::{col, div, id, paint, row, sub, text, text_raw, Curve, El, Painter, Ui};
use crate::widgets::hover;
use serde_json::json;
use vinyl_core::library::AppSettings;

pub(crate) const AUTO_SECS: f32 = 5.0;
const LENGTH: (f32, f32) = (1.0, 20.0);
const PAUSE: (f32, f32) = (0.5, 10.0);

pub(crate) fn crossfade_secs(settings: &AppSettings) -> f32 {
    match pref_str(settings, &["playback", "transition"], "gapless") {
        "auto" => AUTO_SECS,
        "crossfade" => manual_secs(settings),
        _ => 0.0,
    }
}

const MIX_LENGTHS: [(&str, &str, f32); 3] = [("short", "Short", 0.6), ("medium", "Medium", 1.0), ("long", "Long", 1.5)];
const MIX_TEMPOS: [(&str, &str, f32); 3] = [("off", "Off", 0.006), ("gentle", "Gentle", 0.04), ("full", "Full", 0.1)];

fn chosen(settings: &AppSettings, key: &str, of: &[(&str, &str, f32)]) -> usize {
    let name = pref_str(settings, &["playback", "crossmix", key], "");
    of.iter().position(|o| o.0 == name).unwrap_or(1)
}

pub(crate) fn crossmix_taste(settings: &AppSettings) -> Option<Taste> {
    (pref_str(settings, &["playback", "transition"], "gapless") == "crossmix").then(|| Taste {
        scale: MIX_LENGTHS[chosen(settings, "length", &MIX_LENGTHS)].2,
        speed_up: MIX_TEMPOS[chosen(settings, "tempo", &MIX_TEMPOS)].2,
        always: pref_bool(settings, &["playback", "crossmix", "always"], true),
        stunts: pref_bool(settings, &["playback", "crossmix", "stunts"], true),
        style: crate::audio::crossmix::style::Style::parse(pref_str(settings, &["playback", "crossmix", "style"], "auto")),
    })
}

fn manual_secs(settings: &AppSettings) -> f32 {
    pref_f32(settings, &["playback", "crossfadeSecs"], 6.0).clamp(LENGTH.0, LENGTH.1)
}

fn pause_length(settings: &AppSettings) -> f32 {
    pref_f32(settings, &["playback", "pauseFadeSecs"], 2.0).clamp(PAUSE.0, PAUSE.1)
}

pub(crate) fn pause_fade_secs(settings: &AppSettings) -> f32 {
    if pref_bool(settings, &["playback", "pauseFade"], false) { pause_length(settings) } else { 0.0 }
}

fn seconds(value: f32) -> String {
    if value.fract() == 0.0 { format!("{value:.0} s") } else { format!("{value:.1} s") }
}

pub(super) fn heading<'a>(words: &'static str, top: f32) -> El<'a> {
    text(words, font(17.0, Color::WHITE.with_alpha(0.82))).margin(top, 16.0, 10.0, 4.0)
}

pub(super) fn mixes<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    let mode = pref_str(&shell.settings, &["playback", "transition"], "gapless").to_string();
    let secs = manual_secs(&shell.settings);
    let mut pick = None;
    let (plain, flip) = switch_row(ui, id("mix-plain"), "Gapless playback without crossfade", mode == "gapless", false);
    if flip {
        pick = Some(if mode == "gapless" { "auto" } else { "gapless" });
    }
    let modes = [("auto", "Automatic crossfade", 0.3), ("crossfade", "Manual crossfade", 0.08 + 0.42 * (secs - LENGTH.0) / (LENGTH.1 - LENGTH.0))];
    let mut one = |ui: &mut Ui, key: &'static str, name: &'static str, overlap: f32| {
        let me = id(name);
        let on = mode == key;
        let lit = ui.flag(sub(me, 4), on, 0.3);
        let over = hover(ui, me);
        if ui.clicked(me) && !on {
            pick = Some(key);
        }
        let picture = if key == "crossmix" { transition_picture::knot(ui, me, overlap, on) } else { transition_picture::picture(ui, me, overlap, on) };
        let chosen = text(crate::i18n::tr("Selected".into()).to_uppercase(), font(10.0, SOFT).tracking(0.08)).opacity(lit).no_shrink();
        let head = row().w_full().h(20.0).px(2.0).gap(8.0).align_center().justify_between().child(text(name, font(15.0, Color::WHITE).lines(1)).min_w(0.0)).child(chosen);
        let stage = div().w_full().h(124.0).no_shrink().radius(18.0).bg(STAGE).stroke(1.0, STAGE_LINE).clip().child(picture.w_full().h_full());
        let shade = Color::hex(0x1c1c1e).lerp(Color::WHITE, 0.03 * over);
        col().id(me).p(14.0).gap(10.0).radius(26.0).bg(shade).stroke(1.5, Color::WHITE.with_alpha(0.45 * lit)).child(head).child(stage)
    };
    let mut cards = row().w_full().no_shrink().gap(10.0);
    for (key, name, overlap) in modes {
        cards = cards.child(one(ui, key, name, overlap).grow(1.0).w(0.0).min_w(0.0));
    }
    let blend = one(ui, "crossmix", "CrossMix", 0.42).w_full().no_shrink();
    let (length, moved) = slide(ui, knob("mix-length", "Length", seconds(secs), secs, LENGTH, 1.0));
    if let Some(v) = moved {
        set_pref(&mut shell.settings, &["playback", "crossfadeSecs"], json!(v));
        *dirty = true;
    }
    if let Some(mode) = pick {
        set_pref(&mut shell.settings, &["playback", "transition"], json!(mode));
        *dirty = true;
    }
    let extra = fold(ui, id("mix-length"), mode == "crossfade", 88.0, col().w_full().pad(10.0, 0.0, 0.0, 0.0).child(card().p(18.0).child(length)));
    let controls = crossmix_controls(shell, ui, dirty);
    let controls = fold(ui, id("mix-crossmix"), mode == "crossmix", 560.0, controls);
    col()
        .w_full()
        .no_shrink()
        .child(card().p(10.0).child(plain))
        .child(blend.margin(10.0, 0.0, 0.0, 0.0))
        .child_opt(controls)
        .child(cards.margin(10.0, 0.0, 0.0, 0.0))
        .child_opt(extra)
}

fn crossmix_controls<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    let settings = &shell.settings;
    let (length, tempo) = (chosen(settings, "length", &MIX_LENGTHS), chosen(settings, "tempo", &MIX_TEMPOS));
    let always = pref_bool(settings, &["playback", "crossmix", "always"], true);
    let stunts = pref_bool(settings, &["playback", "crossmix", "stunts"], true);
    let style = pref_str(settings, &["playback", "crossmix", "style"], "auto");
    let style = STYLES.iter().position(|s| s.1 == style).map_or(0, |i| i + 1);
    let mut set = Vec::new();
    let title = |words: &'static str| text(words, font(15.0, Color::WHITE));

    let (lengths, picked) = segments(ui, "crossmix-length", &MIX_LENGTHS.map(|l| l.1), length);
    set.extend(picked.map(|i| ("length", json!(MIX_LENGTHS[i].0))));
    let (tempos, picked) = segments(ui, "crossmix-tempo", &MIX_TEMPOS.map(|t| t.1), tempo);
    set.extend(picked.map(|i| ("tempo", json!(MIX_TEMPOS[i].0))));
    let names: Vec<&'static str> = std::iter::once("Let Vinyl choose").chain(STYLES.iter().map(|s| s.2)).collect();
    let (styles, picked) = chips(ui, "crossmix-style", &names, Some(style));
    set.extend(picked.map(|i| ("style", json!(if i == 0 { "auto" } else { STYLES[i - 1].1 }))));
    let (mix, flip) = switch_row(ui, id("crossmix-always"), "Always mix", always, false);
    set.extend(flip.then(|| ("always", json!(!always))));
    let (tricks, flip) = switch_row(ui, id("crossmix-stunts"), "Stunts", stunts, false);
    set.extend(flip.then(|| ("stunts", json!(!stunts))));
    let tricks = col().w_full().child(tricks).child(note("Brakes, spins and drops when the energy of the two songs is very different.").px(6.0));
    let tricks = fold(ui, id("crossmix-stunts"), !always, 64.0, tricks);
    for (key, value) in set {
        set_pref(&mut shell.settings, &["playback", "crossmix", key], value);
        *dirty = true;
    }
    let block = || col().w_full().no_shrink().gap(8.0);
    let inside = card()
        .p(18.0)
        .gap(22.0)
        .child(block().child(title("Length")).child(note("How long the two songs play together. Long blends need two songs that lock on the beat.")).child(lengths))
        .child(block().child(title("Tempo match")).child(note("How far the slower song may be sped up so its beat lands on the other's. Off only locks songs already at one tempo.")).child(tempos))
        .child(block().child(title("Transition")).child(note("Let Vinyl pick the one that fits each pair, or hear the same one every time.")).child(styles))
        .child(col().w_full().no_shrink().child(mix).child(note("Both songs always overlap, instead of sometimes cutting from one to the other.").px(6.0)).child_opt(tricks));
    col().w_full().pad(10.0, 0.0, 0.0, 0.0).child(inside)
}

fn fade_picture<'a>(ui: &mut Ui, on: bool, secs: f32) -> El<'a> {
    let me = id("pause-picture");
    let soft = ui.anim(sub(me, 1), if on { 1.0 } else { 0.0 }, 0.35, Curve::Ios);
    let span = ui.anim(sub(me, 2), 0.12 + 0.5 * (secs - PAUSE.0) / (PAUSE.1 - PAUSE.0), 0.35, Curve::Ios);
    let lap = 1.4 + secs.min(4.0) * 0.35;
    let share = (ui.time() % lap) / lap;
    if on {
        ui.keep_moving();
    }
    paint(move |p: &mut Painter<'_>, r: Rect| {
        let (left, wide) = (r.x + 24.0, r.w - 48.0);
        let (top, bottom) = (r.y + r.h * 0.27, r.y + r.h * 0.72);
        let start = left + wide * (1.0 - span) * 0.48;
        let at = |x: f32| {
            let u = (x - start) / (wide * span);
            let t = u.clamp(0.0, 1.0);
            let level = soft * t * t * (3.0 - 2.0 * t) + (1.0 - soft) * if u >= 0.5 { 1.0 } else { 0.0 };
            (x, top + (bottom - top) * level)
        };
        let line: Vec<Point> = (0..=(wide / 2.0) as usize).map(|i| at(left + i as f32 * 2.0)).collect();
        if on {
            let here = at(left + wide * share);
            p.scene.fill(Rect::new(here.0, top - 14.0, 1.0, bottom - top + 28.0), 0.0, Color::WHITE.with_alpha(0.14));
            dot(p.scene, here, 3.5, Color::WHITE);
        }
        trace(p.scene, &line, 1.8, Color::WHITE);
    })
}

fn pauses<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    let on = pref_bool(&shell.settings, &["playback", "pauseFade"], false);
    let secs = pause_length(&shell.settings);
    let (switch, flip) = switch_row(ui, id("pause-fade"), "Turn on the fade", on, false);
    if flip {
        set_pref(&mut shell.settings, &["playback", "pauseFade"], json!(!on));
        *dirty = true;
    }
    let (length, moved) = slide(ui, knob("pause-length", "Length", seconds(secs), secs, PAUSE, 0.5));
    if let Some(v) = moved {
        set_pref(&mut shell.settings, &["playback", "pauseFadeSecs"], json!(v));
        *dirty = true;
    }
    let ends = row().w_full().justify_between().child(text_raw(seconds(PAUSE.0), font(11.0, SOFT))).child(text_raw(seconds(PAUSE.1), font(11.0, SOFT)));
    let inside = col().w_full().px(6.0).pad(8.0, 6.0, 4.0, 6.0).gap(2.0).child(length).child(ends);
    let stage = div().w_full().h(150.0).no_shrink().radius(18.0).bg(STAGE).stroke(1.0, STAGE_LINE).clip().child(fade_picture(ui, on, secs).w_full().h_full());
    card().child(stage).child(switch.margin(10.0, 0.0, 0.0, 0.0)).child_opt(fold(ui, id("pause-fade"), on, 72.0, inside))
}

pub(super) fn render_transition<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    let mixes = mixes(shell, ui, dirty);
    let pauses = pauses(shell, ui, dirty);
    col()
        .w_full()
        .child(back_button(ui, id("alab-back"), "Audio Lab"))
        .child(page_title("Transition"))
        .child(heading("Between songs", 0.0))
        .child(mixes)
        .child(heading("When you pause and play", 28.0))
        .child(pauses)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossmix_follows_its_settings() {
        let mut s = AppSettings::default();
        assert!(crossmix_taste(&s).is_none());
        set_pref(&mut s, &["playback", "transition"], json!("crossmix"));
        assert_eq!(crossmix_taste(&s), Some(Taste::default()));
        assert_eq!(crossfade_secs(&s), 0.0);
        set_pref(&mut s, &["playback", "crossmix", "style"], json!("bass"));
        set_pref(&mut s, &["playback", "crossmix", "tempo"], json!("full"));
        set_pref(&mut s, &["playback", "crossmix", "always"], json!(false));
        let t = crossmix_taste(&s).unwrap();
        assert_eq!((t.style, t.speed_up, t.always), (Some(crate::audio::crossmix::style::Style::BassSwap), 0.1, false));
    }

    #[test]
    fn each_mode_has_its_length() {
        let mut s = AppSettings::default();
        assert!(crossfade_secs(&s) == 0.0 && pause_fade_secs(&s) == 0.0);
        set_pref(&mut s, &["playback", "crossfadeSecs"], json!(18));
        set_pref(&mut s, &["playback", "transition"], json!("auto"));
        assert_eq!(crossfade_secs(&s), AUTO_SECS);
        set_pref(&mut s, &["playback", "transition"], json!("crossfade"));
        set_pref(&mut s, &["playback", "pauseFade"], json!(true));
        assert_eq!((crossfade_secs(&s), pause_fade_secs(&s)), (18.0, 2.0));
    }
}
