use super::settings::{action_pill, back_button, card_group, page_title, row_divider, section_title, toggle_row};
use super::settings_prefs::{pref_bool, set_pref};
use super::Shell;
use crate::gfx::Color;
use crate::i18n::{day_label, tr_str};
use crate::theme::{bold, font, TEXT, TEXT_SECONDARY};
use crate::ui::{col, div, icon, id, image, row, text, text_raw, El, Ui};
use crate::youtube_desk::{Card, Gains, News};
use chrono::{Datelike, Local, TimeZone, Timelike};
use serde_json::json;

const AUTO: &[&str] = &["integrations", "youtube", "auto"];
const PUSH: &[&str] = &["integrations", "youtube", "push"];

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Stage {
    #[default]
    Rest,
    Signing,
    Working,
    Expired,
    Trouble,
}

#[derive(Default)]
pub(crate) struct YouTubeUi {
    card: Option<Card>,
    stage: Stage,
    gains: Option<Gains>,
}

pub(crate) fn syncs_alone(settings: &vinyl_core::library::AppSettings) -> bool {
    pref_bool(settings, AUTO, true)
}

pub(crate) fn sends_likes(settings: &vinyl_core::library::AppSettings) -> bool {
    pref_bool(settings, PUSH, false)
}

pub(super) fn when(at: i64) -> String {
    let Some(at) = Local.timestamp_millis_opt(at).single() else { return String::new() };
    let time = crate::i18n::clock_words(at.hour(), at.minute());
    if at.date_naive() == Local::now().date_naive() {
        time
    } else {
        format!("{}, {time}", day_label(at.month(), at.day()))
    }
}

fn gained(gains: &Gains) -> String {
    if *gains == Gains::default() {
        return tr_str("Everything was already up to date").to_string();
    }
    tr_str("New: {likes} likes, {lists} playlists, {songs} songs in playlists")
        .replace("{likes}", &gains.likes.to_string())
        .replace("{lists}", &gains.lists.to_string())
        .replace("{songs}", &gains.songs.to_string())
}

impl YouTubeUi {
    pub fn signed(&self) -> bool {
        self.card.is_some()
    }

    pub fn line(&self) -> String {
        match (&self.card, self.stage) {
            (_, Stage::Signing) => tr_str("Waiting for you to sign in").to_string(),
            (Some(_), Stage::Expired) => tr_str("Sign in again to keep syncing").to_string(),
            (Some(card), _) => card.person.name.clone(),
            (None, _) => tr_str("Not connected").to_string(),
        }
    }

    pub fn accept(&mut self, news: News) -> Option<String> {
        match news {
            News::Card(card) => {
                if card.is_none() {
                    self.gains = None;
                }
                self.card = card;
                self.stage = Stage::Rest;
            }
            News::Signing => self.stage = Stage::Signing,
            News::Closed => self.stage = Stage::Rest,
            News::Working => (self.stage, self.gains) = (Stage::Working, None),
            News::Done(gains) => {
                let worth = gains != Gains::default();
                let said = gained(&gains);
                (self.stage, self.gains) = (Stage::Rest, Some(gains));
                return worth.then_some(said);
            }
            News::Expired => self.stage = Stage::Expired,
            News::Trouble => self.stage = Stage::Trouble,
        }
        None
    }
}

pub(super) fn page<'a>(shell: &mut Shell, ui: &mut Ui, dirty: &mut bool, grain: f32) -> El<'a> {
    let [sign, stop, sync, leave] = ["yt-sign", "yt-stop", "yt-sync", "yt-leave"].map(id);
    if ui.clicked(sign) {
        shell.backend.youtube_sign_in();
    }
    if ui.clicked(stop) {
        shell.backend.youtube_cancel();
    }
    if ui.clicked(sync) {
        shell.backend.youtube_sync();
    }
    if ui.clicked(leave) {
        shell.backend.youtube_sign_out();
    }
    let stage = shell.youtube.stage;
    let mut page = col().w_full().gap(12.0).child(back_button(ui, id("int-back"), "Integrations")).child(page_title("YouTube Music"));
    let Some(card) = shell.youtube.card.clone() else {
        let about = "Sign in to bring your likes and playlists from YouTube Music. You sign in on Google's own page: Vinyl never sees your password.";
        let button = if stage == Stage::Signing { action_pill(ui, stop, "Cancel", false, false) } else { action_pill(ui, sign, "Sign in", false, true) };
        let body = card_group()
            .pad(20.0, 20.0, 20.0, 20.0)
            .gap(16.0)
            .child(text(about, font(14.0, TEXT_SECONDARY).line_height(1.45)))
            .child_if(stage == Stage::Signing, || text("Finish signing in in the window that opened.", bold(13.5, TEXT)))
            .child_if(stage == Stage::Trouble, || text("Couldn't sign in. Try again in a moment.", bold(13.5, TEXT)))
            .child(row().child(button))
            .child(text("Already signed in on your phone? Open Vinyl there, tap this computer in Device integration and choose \u{201c}Send my accounts\u{201d}.", font(12.5, TEXT_SECONDARY).line_height(1.45)));
        return page.child(body);
    };
    let photo = card.person.photo.as_ref().and_then(|url| shell.images.get(&shell.backend, url, 56.0, 56.0, grain));
    let face = match photo {
        Some(photo) => image(photo).size(56.0, 56.0).radius(28.0).no_shrink(),
        None => row().size(56.0, 56.0).radius(28.0).center().no_shrink().bg(Color::WHITE.with_alpha(0.1)).child(icon("profile", 22.0, TEXT)),
    };
    let status = match stage {
        Stage::Working => tr_str("Syncing…").to_string(),
        Stage::Signing => tr_str("Finish signing in in the window that opened.").to_string(),
        Stage::Expired => tr_str("Sign in again to keep syncing").to_string(),
        Stage::Trouble => tr_str("Couldn't sync. It'll try again next time.").to_string(),
        Stage::Rest if card.synced_at > 0 => tr_str("Last synced: {time}").replace("{time}", &when(card.synced_at)),
        Stage::Rest => tr_str("Not synced yet").to_string(),
    };
    let names = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(3.0)
        .child(text_raw(card.person.name.clone(), bold(17.0, TEXT).lines(1)))
        .child_opt(card.person.handle.clone().map(|h| text_raw(h, font(13.0, TEXT_SECONDARY).lines(1))))
        .child(text_raw(status, font(13.0, TEXT_SECONDARY).lines(2)));
    let main = match stage {
        Stage::Signing => action_pill(ui, stop, "Cancel", false, false),
        Stage::Expired => action_pill(ui, sign, "Sign in", false, true),
        Stage::Working => div(),
        _ => action_pill(ui, sync, "Sync now", false, true),
    };
    let told = shell.youtube.gains.as_ref().map(gained);
    let body = card_group()
        .pad(18.0, 18.0, 18.0, 18.0)
        .gap(16.0)
        .child(row().w_full().gap(14.0).align_center().child(face).child(names))
        .child_opt(told.map(|t| text_raw(t, font(13.0, TEXT).lines(2))))
        .child(row().gap(10.0).child(main).child(action_pill(ui, leave, "Sign out", true, false)));
    let (auto, push) = (syncs_alone(&shell.settings), sends_likes(&shell.settings));
    let (r_auto, f_auto) = toggle_row(ui, id("yt-auto"), Some("update"), "Sync when Vinyl opens", auto);
    let (r_push, f_push) = toggle_row(ui, id("yt-push"), Some("heart"), "Send my likes to YouTube Music", push);
    for (flipped, path, was) in [(f_auto, AUTO, auto), (f_push, PUSH, push)] {
        if flipped {
            set_pref(&mut shell.settings, path, json!(!was));
            *dirty = true;
        }
    }
    page = page.child(body).child(section_title("Syncing")).child(card_group().child(r_auto).child(row_divider()).child(r_push));
    page.child(
        text(
            "Your YouTube Music likes go in their own playlist, apart from yours. Signing out removes that playlist and the ones Vinyl brought from your account, but keeps any you added songs to. With the second switch on, a like you give or take away in Vinyl from now on also changes in YouTube Music.",
            font(12.5, TEXT_SECONDARY).line_height(1.45),
        )
        .margin(0.0, 8.0, 0.0, 8.0),
    )
}
