// the app's own updates, a quiet check at start, a popup when there's something newer, and the updates card in settings

use super::alert::{Alert, AlertAction};
use super::settings::{card_group, light_badge, section_title};
use super::settings_prefs::{auto_update_check, pref_bool};
use super::Shell;
use crate::backend::UpdateNews;
use crate::theme::{bold, TEXT};
use crate::ui::{col, row, text, El};
use mochy_core::updater::{Prepared, Release};

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
const SELF_UPDATE_OFF: bool = true;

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
            mochy_core::updater::tidy();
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
                let notes: String = release.notes.lines().filter(|l| !l.trim().is_empty()).take(4).collect::<Vec<_>>().join("\n");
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
            match mochy_core::updater::install(&prepared) {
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
            let _ = mochy_core::integrations::open_in_browser(&release.page);
            self.toast("The official release page is open in your browser.".into());
            return;
        }
        self.update.progress = Some(0.0);
        self.toast(format!("Downloading Vinyl {}...", release.version));
        self.backend.download_update(release);
    }
}

// the updates card in settings, advanced
pub(super) fn section<'a>() -> El<'a> {
    let head = row()
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(12.0)
        .align_center()
        .child(light_badge("vinyl"))
        .child(text(format!("Vinyl {VERSION}"), bold(14.0, TEXT)).grow(1.0).min_w(0.0));
    col().w_full().child(section_title("Version")).child(card_group().child(head))
}
