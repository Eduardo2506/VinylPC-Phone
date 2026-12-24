// the app's own updates, a quiet check at start, a popup when there's something newer, and the updates card in settings

use super::alert::{Alert, AlertAction};
use super::settings::{action_pill, card_group, light_badge, row_divider, section_title, toggle_row};
use super::settings_prefs::{auto_update_check, pref_bool, set_pref};
use super::Shell;
use crate::backend::UpdateNews;
use crate::theme::{bold, font, TEXT, TEXT_SECONDARY};
use crate::ui::{col, id, row, text_raw, El, Ui};
use serde_json::json;
use vinyl_core::updater::{Prepared, Release};

pub(crate) const VERSION: &str = match option_env!("VINYL_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
const SELF_UPDATE_OFF: bool = option_env!("VINYL_VERSION").is_none();

#[derive(Default)]
pub(crate) struct UpdateState {
    // the start-up check runs once, after settings arrive
    started: bool,
    checking: bool,
    available: Option<Release>,
    progress: Option<f32>,
    ready: Option<Prepared>,
    note: Option<String>,
}

impl Shell {
    // asks github for anything newer, and a manual check says so even when there's nothing
    pub(crate) fn check_update(&mut self, manual: bool) {
        if self.update.checking {
            return;
        }
        self.update.checking = true;
        self.update.note = manual.then(|| "Checking...".to_string());
        let previews = pref_bool(&self.settings, &["updates", "previews"], false);
        self.backend.check_update(previews, manual);
    }

    // the first settings to arrive start the quiet check, if people want one
    pub(crate) fn maybe_check_update(&mut self) {
        if !self.update.started {
            self.update.started = true;
            vinyl_core::updater::tidy();
            if !SELF_UPDATE_OFF && auto_update_check(&self.settings) {
                self.check_update(false);
            }
        }
    }

    pub(crate) fn accept_update(&mut self, news: UpdateNews) {
        match news {
            UpdateNews::Available(release) => {
                self.update.checking = false;
                self.update.note = None;
                let notes: String = release.notes.lines().filter(|l| !l.trim().is_empty()).take(4).map(|l| l.trim().replacen("- ", "• ", 1)).collect::<Vec<_>>().join("\n");
                let message = if notes.is_empty() { format!("Vinyl {} is ready to download. You're on {VERSION}.", release.version) } else { notes };
                self.alert = Some(Alert::news(format!("Vinyl {} is here", release.version), message, vec![AlertAction::UpdateLater, AlertAction::InstallUpdate]));
                self.update.available = Some(release);
            }
            UpdateNews::UpToDate { manual } => {
                self.update.checking = false;
                self.update.note = manual.then(|| format!("You're on the newest version, {VERSION}."));
            }
            UpdateNews::CheckFailed { message, manual } => {
                self.update.checking = false;
                self.update.note = manual.then_some(message);
            }
            UpdateNews::Progress(p) => self.update.progress = Some(p),
            UpdateNews::Ready(prepared) => {
                self.update.progress = None;
                self.update.ready = Some(prepared);
                self.install_update();
            }
            UpdateNews::Failed(message) => {
                self.update.progress = None;
                self.update.note = Some(message.clone());
                self.alert = Some(Alert::problem("The update didn't finish", message, vec![AlertAction::Dismiss]));
            }
        }
    }

    // downloads the update, then puts it in place and restarts into it
    pub(crate) fn install_update(&mut self) {
        if let Some(prepared) = self.update.ready.take() {
            match vinyl_core::updater::install(&prepared) {
                Ok(()) => self.window_request = Some(super::WindowRequest::Quit),
                Err(message) => {
                    self.update.note = Some(message.clone());
                    self.alert = Some(Alert::problem("The update needs a hand", message, vec![AlertAction::Dismiss]));
                }
            }
            return;
        }
        if self.update.progress.is_some() {
            return;
        }
        let Some(release) = self.update.available.clone() else {
            self.check_update(true);
            return;
        };
        if SELF_UPDATE_OFF || release.asset_url.is_none() {
            let _ = vinyl_core::integrations::open_in_browser(&release.page);
            self.toast("There's no download for this computer yet, so the release page is open in your browser.".into());
            return;
        }
        self.update.progress = Some(0.0);
        self.toast(format!("Downloading Vinyl {}...", release.version));
        self.backend.download_update(release);
    }
}

// the updates card in settings, advanced
pub(super) fn section<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool) -> El<'a> {
    let now = id("update-now");
    let auto = auto_update_check(&shell.settings);
    let (automatic, flipped) = toggle_row(ui, id("update-auto"), None, "Check automatically", auto);
    if flipped {
        set_pref(&mut shell.settings, &["updates", "autoCheck"], json!(!auto));
        *dirty = true;
    }
    if ui.clicked(now) {
        if shell.update.available.is_some() {
            shell.install_update();
        } else {
            shell.check_update(true);
        }
    }
    let state = &shell.update;
    let note = match (state.progress, &state.available) {
        (Some(done), Some(release)) => Some(format!("{} {}%", crate::i18n::tr(format!("Downloading Vinyl {}...", release.version).into()), (done * 100.0) as u32)),
        (_, Some(release)) => Some(crate::i18n::tr(format!("Vinyl {} is ready to download", release.version).into()).into_owned()),
        _ => state.note.clone().map(|n| crate::i18n::tr(n.into()).into_owned()),
    };
    let label = if state.available.is_some() { "Update now" } else { "Check now" };
    let idle = state.progress.is_none() && !state.checking;
    let head = row()
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(12.0)
        .align_center()
        .child(light_badge("vinyl"))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(text_raw(format!("Vinyl {VERSION}"), bold(14.0, TEXT)))
                .child_opt(note.map(|n| text_raw(n, font(12.5, TEXT_SECONDARY).lines(2)))),
        )
        .child_if(idle, || action_pill(ui, now, label, false, state.available.is_some()));
    col().w_full().child(section_title("Updates")).child(card_group().child(head).child_if(!SELF_UPDATE_OFF, || col().w_full().child(row_divider()).child(automatic)))
}
