use super::settings::{action_pill, back_button, card_group, page_title, row_divider, section_title, toggle_row};
use super::settings_prefs::{build_eq_settings, pref_bool, set_pref};
use super::Shell;
use crate::audio::eq::{Band, BandKind, EqSettings};
use crate::gfx::Color;
use crate::theme::{bold, font, TEXT, TEXT_SECONDARY, TEXT_TERTIARY};
use crate::ui::{col, icon, id, id_at, row, text, text_raw, El, Ui};
use crate::widgets::{hover, text_field, TextFieldOpts};
use serde_json::json;
use vinyl_core::headphones::{search, Headphone, Profile};
use vinyl_core::library::AppSettings;

const SHOWN: usize = 8;

#[derive(Default)]
pub(crate) struct HeadphonesUi {
    words: String,
    list: Option<Vec<Headphone>>,
    asked: bool,
    picking: Option<String>,
    problem: Option<String>,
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
