use super::effect_pictures::{STAGE, STAGE_LINE};
use super::effects::{card, link, note, switch_row, SOFT};
use super::equalizer::{build_eq_settings, correction_picture};
use super::settings::{back_button, page_title};
use super::settings_prefs::{pref_bool, set_pref};
use super::Shell;
use crate::audio::eq::{Band, BandKind, EqSettings};
use crate::gfx::Color;
use crate::theme::{bold, font};
use crate::ui::{col, div, icon, id, id_at, row, text, text_raw, El, Ui};
use crate::widgets::{hover, text_field, TextFieldOpts};
use serde_json::json;
use vinyl_core::headphones::{search, Headphone, Profile, ProfileBand};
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

fn band_of(b: &ProfileBand) -> Band {
    Band { kind: BandKind::parse(&b.kind), freq: b.freq, gain_db: b.gain, q: b.q, enabled: true }
}

pub(crate) fn build_sound_eq(settings: &AppSettings) -> EqSettings {
    let own = build_eq_settings(settings);
    let Some(profile) = headphone_profile(settings).filter(|_| headphones_on(settings)) else { return own };
    let correction = profile.bands.iter().map(band_of);
    let mut both = EqSettings { enabled: true, preamp_db: profile.preamp, bands: correction.collect() };
    if own.enabled {
        both.preamp_db += own.preamp_db;
        both.bands.extend(own.bands);
    }
    both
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
    let body = headphones_tab(shell, ui, dirty);
    col().w_full().child(back_button(ui, id("alab-back"), "Audio Lab")).child(page_title("Headphones")).child(body)
}

pub(super) fn headphones_tab<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    if shell.settings_ui.headphones.list.is_none() && !shell.settings_ui.headphones.asked && shell.settings_ui.headphones.problem.is_none() {
        shell.settings_ui.headphones.asked = true;
        shell.backend.headphones();
    }
    if ui.clicked(id("hp-retry")) {
        shell.settings_ui.headphones.problem = None;
    }
    let mut page = col().w_full().no_shrink().gap(14.0);
    let profile = headphone_profile(&shell.settings);
    let on = headphones_on(&shell.settings);

    let bands = profile.as_ref().map(|p| p.bands.iter().map(band_of).collect()).unwrap_or_default();
    let picture = correction_picture(ui, id("hp-picture"), bands, on).w_full().h_full();
    let stage = div().w_full().h(230.0).no_shrink().radius(18.0).bg(STAGE).stroke(1.0, STAGE_LINE).clip().child(picture);
    let title = text("Headphone correction", bold(15.0, Color::WHITE)).margin(2.0, 0.0, 0.0, 6.0);
    let mut graph = card().p(12.0).gap(10.0).child(title).child(stage);
    if profile.is_none() {
        graph = graph.child(note("Pick your headphones below.").margin(0.0, 0.0, 0.0, 6.0));
    }
    page = page.child(graph);

    if let Some(profile) = profile {
        let (switch, flip) = switch_row(ui, id("hp-on"), "Apply correction", on, false);
        if flip {
            set_pref(&mut shell.settings, &["audioLab", "headphones", "on"], json!(!on));
            *dirty = true;
        }
        let (remove, gone) = link(ui, id("hp-remove"), "close", "Remove", true);
        if gone {
            set_pref(&mut shell.settings, &["audioLab", "headphones"], json!({}));
            *dirty = true;
        }
        let words = col().grow(1.0).min_w(0.0).gap(2.0).child(text_raw(profile.name, bold(17.0, Color::WHITE).lines(1))).child(text_raw(profile.source, font(12.0, SOFT).lines(1)));
        let badge = row().size(40.0, 40.0).radius(20.0).center().no_shrink().bg(Color::hex(0x2c2c2e)).child(icon("music", 18.0, Color::WHITE));
        let head = row().w_full().gap(12.0).align_center().child(badge).child(words);
        page = page.child(card().p(16.0).gap(6.0).child(head).child(switch).child(row().w_full().justify_end().child(remove)));
    }

    let opts = TextFieldOpts { placeholder: "Search your headphones", max_len: 80, height: 48.0, radius: 24.0, clearable: true, icon: Some("search"), ..TextFieldOpts::default() };
    let (field, typed, _) = text_field(ui, id("hp-search"), &mut shell.settings_ui.headphones.words, opts);
    if typed {
        shell.settings_ui.headphones.problem = None;
    }
    let state = &shell.settings_ui.headphones;
    let found: Vec<Headphone> = state.list.as_deref().map(|all| search(all, &state.words, SHOWN).into_iter().cloned().collect()).unwrap_or_default();
    let count = state.list.as_ref().map(|all| all.len());
    let picking = state.picking.clone();
    let problem = state.problem.clone();
    let nothing = count.is_some() && !state.words.trim().is_empty() && found.is_empty();
    let mut picked = None;
    let mut rows = col().w_full().no_shrink().radius(18.0).bg(STAGE).stroke(1.0, STAGE_LINE).p(6.0);
    for (i, one) in found.iter().enumerate() {
        let me = id_at("hp-pick", i);
        if ui.clicked(me) && picking.is_none() {
            picked = Some(one.clone());
        }
        let lit = hover(ui, me);
        let busy = picking.as_deref() == Some(&format!("{}{}", one.name, one.source));
        let words = col().grow(1.0).min_w(0.0).gap(2.0).child(text_raw(one.name.clone(), bold(14.0, Color::WHITE).lines(1))).child(text_raw(one.source.clone(), font(11.5, SOFT).lines(1)));
        let end = if busy { text("Loading…", font(12.0, SOFT)).no_shrink() } else { icon("chevron", 14.0, SOFT) };
        rows = rows.child(row().id(me).w_full().no_shrink().px(12.0).py(10.0).gap(12.0).radius(12.0).align_center().bg(Color::WHITE.with_alpha(0.06 * lit)).child(words).child(end));
    }
    let about = col().grow(1.0).min_w(0.0).gap(2.0).child(text("Database", bold(17.0, Color::WHITE))).child(note("AutoEq, measured by reviewers"));
    let total = count.map(|n| text_raw(format!("{n} {}", crate::i18n::tr_str("models")), font(13.0, SOFT)).no_shrink());
    let mut list = card().p(14.0).gap(12.0).child(row().w_full().px(4.0).align_center().child(about).child_opt(total)).child(field);
    if !found.is_empty() {
        list = list.child(rows);
    } else if nothing {
        list = list.child(note("No headphones with that name. Try fewer words.").margin(0.0, 0.0, 0.0, 6.0));
    } else if count.is_none() && problem.is_none() {
        list = list.child(note("Getting the list of headphones…").margin(0.0, 0.0, 0.0, 6.0));
    }
    if let Some(words) = problem {
        let (again, _) = link(ui, id("hp-retry"), "update", "Try again", true);
        list = list.child(text(crate::i18n::tr(words.into()).into_owned(), font(12.5, Color::hex(0xffcc80))).margin(0.0, 0.0, 0.0, 6.0)).child(row().child(again));
    }
    if let Some(one) = picked {
        shell.settings_ui.headphones.picking = Some(format!("{}{}", one.name, one.source));
        shell.backend.headphone_profile(one);
    }
    page.child(list)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(build_sound_eq(&s).bands.len(), 11);
    }
}
