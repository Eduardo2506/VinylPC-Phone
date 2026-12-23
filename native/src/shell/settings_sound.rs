use super::settings::{action_pill, back_button, card_group, page_title, row_divider, section_title, slider_row, toggle_row};
use super::settings_prefs::{build_eq_settings, pref_bool, pref_f32, pref_str, set_pref};
use super::Shell;
use crate::audio::eq::{Band, BandKind, EqSettings};
use crate::audio::fx::{FxSettings, Orbit, Reverb};
use crate::gfx::Color;
use crate::theme::{bold, font, TEXT, TEXT_SECONDARY, TEXT_TERTIARY};
use crate::ui::{col, icon, id, id_at, row, text, text_raw, El, Ui};
use crate::widgets::{hover, text_field, TextFieldOpts};
use serde_json::json;
use vinyl_core::headphones::{search, Headphone, Profile};
use vinyl_core::library::AppSettings;

const REVERB: &str = "reverb";
const ORBIT: &str = "orbit";
const SHOWN: usize = 8;

struct Space {
    id: &'static str,
    name: &'static str,
    mix: f32,
    room: f32,
    damping: f32,
    wet: f32,
    width: f32,
    delay_ms: f32,
    low_cut: f32,
}

const fn space(id: &'static str, name: &'static str, v: [f32; 7]) -> Space {
    Space { id, name, mix: v[0], room: v[1], damping: v[2], wet: v[3], width: v[4], delay_ms: v[5], low_cut: v[6] }
}

const SPACES: [Space; 8] = [
    space("room", "Room", [0.5, 0.55, 0.45, 0.6, 1.0, 12.0, 180.0]),
    space("studio", "Studio", [0.4, 0.3, 0.65, 0.45, 0.8, 5.0, 250.0]),
    space("bathroom", "Bathroom", [0.5, 0.42, 0.05, 0.7, 0.6, 2.0, 120.0]),
    space("plate", "Plate", [0.45, 0.65, 0.1, 0.55, 1.0, 0.0, 300.0]),
    space("hall", "Hall", [0.5, 0.78, 0.35, 0.6, 1.0, 25.0, 150.0]),
    space("cathedral", "Cathedral", [0.55, 0.95, 0.2, 0.7, 1.0, 40.0, 120.0]),
    space("stadium", "Stadium", [0.6, 0.9, 0.5, 0.65, 1.0, 60.0, 200.0]),
    space("dream", "Dreamy", [0.7, 0.93, 0.6, 0.85, 1.0, 30.0, 300.0]),
];

#[derive(Default)]
pub(crate) struct HeadphonesUi {
    words: String,
    list: Option<Vec<Headphone>>,
    asked: bool,
    picking: Option<String>,
    problem: Option<String>,
}

fn chosen_space(settings: &AppSettings) -> &'static Space {
    let picked = pref_str(settings, &["audioLab", REVERB, "space"], "room");
    SPACES.iter().find(|s| s.id == picked).unwrap_or(&SPACES[0])
}

fn pitch(settings: &AppSettings) -> f32 {
    pref_f32(settings, &["audioLab", "pitch"], 0.0).clamp(-12.0, 12.0)
}

pub(crate) fn build_fx(settings: &AppSettings) -> FxSettings {
    let space = chosen_space(settings);
    let of = |group: &str, key: &str, usual: f32| pref_f32(settings, &["audioLab", group, key], usual);
    let usual = Orbit::default();
    FxSettings {
        reverb: Reverb {
            on: pref_bool(settings, &["audioLab", REVERB, "on"], false),
            mix: of(REVERB, "mix", space.mix),
            room: of(REVERB, "room", space.room),
            damping: space.damping,
            wet: space.wet,
            width: space.width,
            delay_ms: space.delay_ms,
            low_cut: space.low_cut,
        },
        orbit: Orbit { on: pref_bool(settings, &["audioLab", ORBIT, "on"], false), speed: of(ORBIT, "speed", usual.speed), depth: of(ORBIT, "depth", usual.depth) },
        semitones: pitch(settings),
    }
}

pub(crate) fn headphone_profile(settings: &AppSettings) -> Option<Profile> {
    settings.prefs.pointer("/audioLab/headphones/profile").and_then(|v| serde_json::from_value(v.clone()).ok())
}

pub(crate) fn headphones_on(settings: &AppSettings) -> bool {
    pref_bool(settings, &["audioLab", "headphones", "on"], false)
}

pub(crate) fn build_sound_eq(settings: &AppSettings) -> EqSettings {
    let own = build_eq_settings(settings);
    let Some(profile) = headphone_profile(settings).filter(|_| headphones_on(settings)) else { return own };
    let correction = profile.bands.iter().map(|b| Band { kind: BandKind::parse(&b.kind), freq: b.freq, gain_db: b.gain, q: b.q, enabled: true });
    let mut both = EqSettings { enabled: true, preamp_db: profile.preamp, bands: correction.collect() };
    if own.enabled {
        both.preamp_db += own.preamp_db;
        both.bands.extend(own.bands);
    }
    both
}

pub(crate) fn effects_line(settings: &AppSettings) -> Option<String> {
    let fx = build_fx(settings);
    let mut on: Vec<String> = Vec::new();
    if fx.reverb.on {
        on.push(crate::i18n::tr_str("Reverb").to_string());
    }
    if fx.orbit.on {
        on.push(crate::i18n::tr_str("8D audio").to_string());
    }
    if fx.semitones != 0.0 {
        on.push(format!("{} {:+}", crate::i18n::tr_str("Pitch"), fx.semitones));
    }
    (!on.is_empty()).then(|| on.join(" · "))
}

fn percent(value: f32) -> String {
    format!("{}%", (value * 100.0).round() as i32)
}

pub(super) fn render_effects<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    let fx = build_fx(&shell.settings);
    let space = chosen_space(&shell.settings).id;
    let mut change = |path: [&str; 3], value: serde_json::Value| {
        set_pref(&mut shell.settings, &path, value);
        *dirty = true;
    };

    let (reverb_row, flip) = toggle_row(ui, id("fx-reverb"), Some("radio"), "Reverb", fx.reverb.on);
    if flip {
        change(["audioLab", REVERB, "on"], json!(!fx.reverb.on));
    }
    let mut spaces = row().w_full().wrap().gap(7.0).margin(10.0, 0.0, 12.0, 0.0);
    for (i, one) in SPACES.iter().enumerate() {
        let me = id_at("fx-space", i);
        if ui.clicked(me) {
            change(["audioLab", REVERB, "space"], json!(one.id));
            change(["audioLab", REVERB, "mix"], json!(one.mix));
            change(["audioLab", REVERB, "room"], json!(one.room));
            change(["audioLab", REVERB, "on"], json!(true));
        }
        let active = one.id == space;
        let lit = hover(ui, me);
        let back = if active { Color::WHITE } else { Color::WHITE.with_alpha(0.09 + 0.07 * lit) };
        spaces = spaces.child(row().id(me).px(13.0).py(7.0).radius(999.0).bg(back).child(text(one.name, bold(12.5, if active { Color::BLACK } else { TEXT }))));
    }
    let (mix_row, mix) = slider_row(ui, id("fx-mix"), "Amount", percent(fx.reverb.mix), fx.reverb.mix, 0.0, 1.0, 0.05);
    if let Some(v) = mix {
        change(["audioLab", REVERB, "mix"], json!(v));
    }
    let (size_row, size) = slider_row(ui, id("fx-size"), "Size of the room", percent(fx.reverb.room), fx.reverb.room, 0.0, 1.0, 0.05);
    if let Some(v) = size {
        change(["audioLab", REVERB, "room"], json!(v));
    }

    let (orbit_row, flip) = toggle_row(ui, id("fx-orbit"), Some("repeat"), "8D audio", fx.orbit.on);
    if flip {
        change(["audioLab", ORBIT, "on"], json!(!fx.orbit.on));
    }
    let lap = format!("{:.0} s", 1.0 / fx.orbit.speed.max(0.03));
    let (speed_row, speed) = slider_row(ui, id("fx-speed"), "Turn speed", lap, fx.orbit.speed, 0.05, 0.5, 0.01);
    if let Some(v) = speed {
        change(["audioLab", ORBIT, "speed"], json!(v));
    }
    let (depth_row, depth) = slider_row(ui, id("fx-depth"), "How far it moves", percent(fx.orbit.depth), fx.orbit.depth, 0.0, 1.0, 0.05);
    if let Some(v) = depth {
        change(["audioLab", ORBIT, "depth"], json!(v));
    }

    let (pitch_row, moved) = slider_row(ui, id("fx-pitch"), "Semitones", format!("{:+}", fx.semitones), fx.semitones, -12.0, 12.0, 1.0);
    let reset = id("fx-reset");
    if ui.clicked(reset) {
        shell.settings.prefs["audioLab"][REVERB]["on"] = json!(false);
        shell.settings.prefs["audioLab"][ORBIT]["on"] = json!(false);
        set_pref(&mut shell.settings, &["audioLab", "pitch"], json!(0.0));
        *dirty = true;
    } else if let Some(v) = moved {
        set_pref(&mut shell.settings, &["audioLab", "pitch"], json!(v.round()));
        *dirty = true;
    }

    col()
        .w_full()
        .child(back_button(ui, id("alab-back"), "Audio Lab"))
        .child(page_title("Effects"))
        .child(card_group().child(reverb_row).child(row_divider()).child(mix_row).child(row_divider()).child(size_row))
        .child(spaces)
        .child(card_group().child(orbit_row).child(row_divider()).child(speed_row).child(row_divider()).child(depth_row))
        .child(note("8D audio is made for headphones. The song slowly moves around your head."))
        .child(section_title("Pitch"))
        .child(card_group().child(pitch_row))
        .child(note("Makes the song higher or lower without changing its speed."))
        .child(row().margin(12.0, 0.0, 0.0, 0.0).child(action_pill(ui, reset, "Turn all effects off", false, false)))
}

fn note<'a>(words: &'static str) -> El<'a> {
    row().w_full().margin(8.0, 4.0, 14.0, 4.0).child(text(words, font(12.0, TEXT_TERTIARY)))
}

impl Shell {
    pub(super) fn headphones_arrived(&mut self, result: Result<Vec<Headphone>, String>) {
        let page = &mut self.settings_ui.headphones;
        match result {
            Ok(list) => (page.list, page.problem) = (Some(list), None),
            Err(message) => (page.asked, page.problem) = (false, Some(message)),
        }
    }

    pub(super) fn headphone_profile_arrived(&mut self, result: Result<Profile, String>) {
        self.settings_ui.headphones.picking = None;
        match result {
            Ok(profile) => {
                self.settings_ui.headphones.problem = None;
                self.settings_ui.headphones.words.clear();
                set_pref(&mut self.settings, &["audioLab", "headphones", "profile"], json!(profile));
                set_pref(&mut self.settings, &["audioLab", "headphones", "on"], json!(true));
                self.apply_settings();
                self.backend.update_settings(self.settings.clone());
            }
            Err(message) => self.settings_ui.headphones.problem = Some(message),
        }
    }
}

pub(super) fn render_headphones<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    if shell.settings_ui.headphones.list.is_none() && !shell.settings_ui.headphones.asked && shell.settings_ui.headphones.problem.is_none() {
        shell.settings_ui.headphones.asked = true;
        shell.backend.headphones();
    }
    if ui.clicked(id("hp-retry")) {
        shell.settings_ui.headphones.problem = None;
    }
    let mut page = col().w_full().child(back_button(ui, id("alab-back"), "Audio Lab")).child(page_title("Headphones"));

    if let Some(profile) = headphone_profile(&shell.settings) {
        let on = headphones_on(&shell.settings);
        let (on_row, flip) = toggle_row(ui, id("hp-on"), Some("volume"), profile.name.clone(), on);
        if flip {
            set_pref(&mut shell.settings, &["audioLab", "headphones", "on"], json!(!on));
            *dirty = true;
        }
        if ui.clicked(id("hp-remove")) {
            set_pref(&mut shell.settings, &["audioLab", "headphones"], json!({}));
            *dirty = true;
        }
        page = page
            .child(card_group().child(on_row))
            .child(row().margin(10.0, 0.0, 6.0, 0.0).child(action_pill(ui, id("hp-remove"), "Remove these headphones", false, false)));
    }

    let opts = TextFieldOpts { placeholder: "Search your headphones", max_len: 80, height: 46.0, radius: 16.0, clearable: true, icon: Some("search"), ..TextFieldOpts::default() };
    let (field, typed, _) = text_field(ui, id("hp-search"), &mut shell.settings_ui.headphones.words, opts);
    if typed {
        shell.settings_ui.headphones.problem = None;
    }
    page = page.child(section_title("Choose your model")).child(field);

    let state = &shell.settings_ui.headphones;
    let found: Vec<Headphone> = state.list.as_deref().map(|all| search(all, &state.words, SHOWN).into_iter().cloned().collect()).unwrap_or_default();
    let picking = state.picking.clone();
    let problem = state.problem.clone();
    let nothing = state.list.is_some() && !state.words.trim().is_empty() && found.is_empty();
    let loading = state.list.is_none() && problem.is_none();
    let mut picked = None;
    if !found.is_empty() {
        let mut card = card_group().margin(10.0, 0.0, 0.0, 0.0);
        for (i, one) in found.iter().enumerate() {
            let me = id_at("hp-pick", i);
            if ui.clicked(me) && picking.is_none() {
                picked = Some(one.clone());
            }
            let lit = hover(ui, me);
            let busy = picking.as_deref() == Some(&format!("{}{}", one.name, one.source));
            card = card.child_if(i > 0, row_divider).child(
                row()
                    .id(me)
                    .w_full()
                    .px(14.0)
                    .py(10.0)
                    .gap(12.0)
                    .align_center()
                    .bg(Color::WHITE.with_alpha(0.05 * lit))
                    .child(col().grow(1.0).min_w(0.0).gap(2.0).child(text_raw(one.name.clone(), bold(14.0, TEXT).lines(1))).child(text_raw(one.source.clone(), font(11.5, TEXT_SECONDARY).lines(1))))
                    .child(if busy { text("Loading…", font(12.0, TEXT_SECONDARY)).no_shrink() } else { icon("chevron", 14.0, TEXT_SECONDARY) }),
            );
        }
        page = page.child(card);
    }
    if let Some(one) = picked {
        shell.settings_ui.headphones.picking = Some(format!("{}{}", one.name, one.source));
        shell.backend.headphone_profile(one);
    }
    page.child_if(loading, || note("Getting the list of headphones…"))
        .child_if(nothing, || note("No headphones with that name. Try fewer words."))
        .child_opt(problem.map(|words| {
            col().w_full().gap(8.0).margin(10.0, 4.0, 0.0, 4.0).child(text(crate::i18n::tr(words.into()).into_owned(), font(12.5, Color::hex(0xffcc80)))).child(row().child(action_pill(ui, id("hp-retry"), "Try again", false, false)))
        }))
        .child(note("Vinyl evens out how your model sounds, using measurements from the AutoEq project."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vinyl_core::headphones::ProfileBand;

    #[test]
    fn effects_start_off_and_follow_the_chosen_space() {
        let mut s = AppSettings::default();
        let fx = build_fx(&s);
        assert!(!fx.reverb.on && !fx.orbit.on && fx.semitones == 0.0 && effects_line(&s).is_none());
        set_pref(&mut s, &["audioLab", REVERB, "space"], json!("stadium"));
        set_pref(&mut s, &["audioLab", REVERB, "on"], json!(true));
        set_pref(&mut s, &["audioLab", "pitch"], json!(40));
        let fx = build_fx(&s);
        assert_eq!((fx.reverb.on, fx.reverb.room, fx.reverb.delay_ms, fx.semitones), (true, 0.9, 60.0, 12.0));
    }

    #[test]
    fn headphones_work_with_and_without_the_equalizer() {
        let mut s = AppSettings::default();
        assert!(!build_sound_eq(&s).enabled);
        let band = ProfileBand { kind: "LSC".into(), freq: 105.0, gain: -3.0, q: 0.7 };
        let profile = Profile { name: "Uno".into(), source: "x".into(), preamp: -6.0, bands: vec![band] };
        set_pref(&mut s, &["audioLab", "headphones", "profile"], json!(profile));
        assert!(!build_sound_eq(&s).enabled);
        set_pref(&mut s, &["audioLab", "headphones", "on"], json!(true));
        let alone = build_sound_eq(&s);
        assert_eq!((alone.enabled, alone.bands.len(), alone.preamp_db), (true, 1, -6.0));
        set_pref(&mut s, &["audioLab", "eq", "enabled"], json!(true));
        assert_eq!(build_sound_eq(&s).bands.len(), 7);
    }
}
