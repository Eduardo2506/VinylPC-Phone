// the app's own updates, a quiet check at start, a popup when there's something newer, and the updates card in settings

use super::alert::{Alert, AlertAction};
use super::settings::{action_pill, card_group, light_badge, row_divider, section_title, toggle_row};
use super::settings_prefs::{auto_update_check, pref_bool, set_pref};
use super::Shell;
use crate::backend::UpdateNews;
use crate::theme::{bold, font, TEXT, TEXT_SECONDARY};
use crate::ui::{col, id, row, text_raw, El, Ui};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};
use vinyl_core::updater::{Prepared, Release};

pub(crate) const VERSION: &str = match option_env!("VINYL_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
const SELF_UPDATE_OFF: bool = option_env!("VINYL_VERSION").is_none();
const LOOK_EVERY: Duration = Duration::from_secs(15 * 60);
const WAKE_EVERY: Duration = Duration::from_secs(5 * 60);
const BACK_AFTER: Duration = Duration::from_secs(2 * 60);

static DUE: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
pub(crate) struct UpdateState {
    // the start-up check runs once, after settings arrive
    started: bool,
    checking: bool,
    available: Option<Release>,
    progress: Option<f32>,
    ready: Option<Prepared>,
    note: Option<String>,
    manual: bool,
    told: Option<String>,
    looked: Option<Instant>,
}

impl Shell {
    // asks github for anything newer, and a manual check says so even when there's nothing
    pub(crate) fn check_update(&mut self, manual: bool) {
        if self.update.checking {
            return;
        }
        self.update.checking = true;
        self.update.looked = Some(Instant::now());
        self.update.manual = manual;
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
            if !SELF_UPDATE_OFF {
                let wake = self.wake.clone();
                std::thread::spawn(move || {
                    let mut last = SystemTime::now();
                    loop {
                        std::thread::sleep(WAKE_EVERY);
                        if last.elapsed().map_or(true, |gone| gone >= LOOK_EVERY) {
                            last = SystemTime::now();
                            DUE.store(true, Ordering::SeqCst);
                            wake();
                        }
                    }
                });
            }
        }
    }

    pub(crate) fn poll_update(&mut self) {
        #[cfg(windows)]
        if crate::notice::was_clicked() {
            self.window_request = Some(super::WindowRequest::Show);
        }
        if DUE.swap(false, Ordering::SeqCst) {
            self.look_quietly();
        }
    }

    pub(crate) fn look_again(&mut self) {
        if !SELF_UPDATE_OFF && self.update.looked.is_some_and(|at| at.elapsed() >= BACK_AFTER) {
            self.look_quietly();
        }
    }

    fn look_quietly(&mut self) {
        let busy = self.update.checking || self.update.progress.is_some() || self.update.ready.is_some();
        if !busy && auto_update_check(&self.settings) {
            self.check_update(false);
        }
    }

    fn tell_outside(&self, _version: &str) {
        #[cfg(windows)]
        if crate::notice::looking_elsewhere() {
            let title = crate::i18n::tr(format!("Vinyl {_version} is here").into()).into_owned();
            let wake = self.wake.clone();
            crate::notice::show(title, crate::i18n::tr_str("Click to see what's new and update.").into(), move || wake());
        }
    }

    pub(crate) fn accept_update(&mut self, news: UpdateNews) {
        match news {
            UpdateNews::Available(release) => {
                self.update.checking = false;
                self.update.note = None;
                let manual = std::mem::take(&mut self.update.manual);
                if !worth_saying(self.update.told.as_deref(), &release.version, manual) {
                    self.update.available = Some(release);
                    return;
                }
                self.update.told = Some(release.version.clone());
                if !manual {
                    self.tell_outside(&release.version);
                }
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

fn worth_saying(told: Option<&str>, version: &str, manual: bool) -> bool {
    manual || told != Some(version)
}

#[cfg(test)]
mod tests {
    use super::worth_saying;

    #[test]
    fn each_version_is_said_once_unless_asked_for() {
        assert!(worth_saying(None, "1.1.9", false));
        assert!(!worth_saying(Some("1.1.9"), "1.1.9", false));
        assert!(worth_saying(Some("1.1.9"), "1.1.9", true));
        assert!(worth_saying(Some("1.1.9"), "1.2.0", false));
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
