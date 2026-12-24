use super::settings::{action_pill, card_group, light_badge, row_divider, section_title, toggle_row};
use super::settings_youtube::when;
use super::Shell;
use crate::backend::{format_bytes, BackupAsk, BackupNews};
use crate::i18n::tr_str;
use crate::theme::{bold, font, TEXT, TEXT_SECONDARY};
use crate::ui::{col, id, id_at, row, text, text_raw, El, Ui};
use std::path::PathBuf;
use vinyl_core::backup::View;

const SHOWN: usize = 10;

#[derive(Default)]
pub(crate) struct BackupUi {
    view: Option<View>,
    asked: bool,
    busy: bool,
    restoring: bool,
    sure: Option<PathBuf>,
}

impl BackupUi {
    pub fn accept(&mut self, news: BackupNews) -> Option<(String, bool)> {
        self.busy = false;
        self.view = Some(news.view);
        news.said
    }

    pub fn look_again(&mut self) {
        (self.asked, self.restoring, self.sure) = (false, false, None);
    }
}

fn ask(shell: &mut Shell, what: BackupAsk) {
    shell.backup.busy = !matches!(what, BackupAsk::Look | BackupAsk::Auto(_));
    shell.backend.backup(what);
}

fn clicks(shell: &mut Shell, ui: &Ui) {
    if !shell.backup.asked {
        shell.backup.asked = true;
        shell.backend.backup(BackupAsk::Look);
    }
    let Some(view) = shell.backup.view.clone().filter(|_| !shell.backup.busy) else { return };
    for (at, place) in view.places.iter().enumerate() {
        if ui.clicked(id_at("bk-place", at)) {
            return ask(shell, BackupAsk::Choose(Some(place.clone())));
        }
    }
    if ui.clicked(id("bk-folder")) {
        return ask(shell, BackupAsk::PickFolder);
    }
    if ui.clicked(id("bk-now")) {
        return ask(shell, BackupAsk::Now);
    }
    if ui.clicked(id("bk-stop")) {
        shell.backup.look_again();
        shell.backup.asked = true;
        return ask(shell, BackupAsk::Choose(None));
    }
    if ui.clicked(id("bk-restore")) {
        shell.backup.restoring = !shell.backup.restoring;
        shell.backup.sure = None;
    }
    for (at, copy) in view.copies.iter().take(SHOWN).enumerate() {
        if ui.clicked(id_at("bk-pick", at)) {
            if shell.backup.sure.as_ref() == Some(&copy.file) {
                (shell.backup.sure, shell.backup.restoring) = (None, false);
                return ask(shell, BackupAsk::Restore(copy.file.clone()));
            }
            shell.backup.sure = Some(copy.file.clone());
        }
    }
}

pub(super) fn section<'a>(shell: &mut Shell, ui: &mut Ui) -> El<'a> {
    clicks(shell, ui);
    let page = col().w_full().child(section_title("Automatic backup"));
    let Some(view) = shell.backup.view.clone() else { return page.child(card_group().pad(18.0, 18.0, 18.0, 18.0).child(text("Looking for your clouds…", font(13.5, TEXT_SECONDARY)))) };
    let busy = shell.backup.busy;
    let Some(place) = view.place.clone() else {
        let mut ways = row().w_full().wrap().gap(10.0);
        for (at, place) in view.places.iter().enumerate() {
            ways = ways.child(action_pill(ui, id_at("bk-place", at), std::borrow::Cow::Owned::<str>(place.name.clone()), false, at == 0));
        }
        ways = ways.child(action_pill(ui, id("bk-folder"), "Choose a folder", false, view.places.is_empty()));
        return page.child(
            card_group()
                .pad(18.0, 18.0, 18.0, 18.0)
                .gap(14.0)
                .child(text(
                    "Keep a copy of your likes, playlists, statistics and settings in your cloud, so you never lose them. Vinyl uses the cloud folder on this computer, so there's nothing to sign in to. Your accounts aren't in the copy.",
                    font(14.0, TEXT_SECONDARY).line_height(1.45),
                ))
                .child(if busy { text("One moment…", bold(13.5, TEXT)) } else { ways }),
        );
    };

    let status = if busy {
        tr_str("One moment…").to_string()
    } else if view.failed {
        tr_str("The last copy couldn't be made. Vinyl will try again.").to_string()
    } else if view.last_at > 0 {
        tr_str("Last copy: {time} · {size}").replace("{time}", &when(view.last_at)).replace("{size}", &format_bytes(view.last_bytes))
    } else {
        tr_str("No copy yet").to_string()
    };
    let head = row().w_full().gap(13.0).align_center().child(light_badge("download")).child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .gap(3.0)
            .child(text_raw(if place.name.is_empty() { place.folder.display().to_string() } else { place.name.clone() }, bold(15.0, TEXT).lines(1)))
            .child(text_raw(status, font(12.5, TEXT_SECONDARY).lines(2))),
    );
    let mut card = card_group().pad(18.0, 18.0, 18.0, 18.0).gap(14.0).child(head);
    if !busy {
        let mut buttons = row().w_full().wrap().gap(10.0).child(action_pill(ui, id("bk-now"), "Back up now", false, true));
        if !view.copies.is_empty() {
            buttons = buttons.child(action_pill(ui, id("bk-restore"), if shell.backup.restoring { "Cancel" } else { "Restore a copy" }, false, false));
        }
        card = card.child(buttons.child(action_pill(ui, id("bk-stop"), "Stop using it", true, false)));
    }
    let auto = view.auto;
    let (r_auto, flipped) = toggle_row(ui, id("bk-auto"), Some("update"), "Make a copy every day", auto);
    if flipped {
        if let Some(view) = shell.backup.view.as_mut() {
            view.auto = !auto;
        }
        ask(shell, BackupAsk::Auto(!auto));
    }
    let mut page = page.child(card).child(card_group().margin(10.0, 0.0, 0.0, 0.0).child(r_auto));
    if shell.backup.restoring && !busy {
        let mut list = card_group();
        for (at, copy) in view.copies.iter().take(SHOWN).enumerate() {
            let me = id_at("bk-pick", at);
            let sure = shell.backup.sure.as_ref() == Some(&copy.file);
            list = list.child_if(at > 0, row_divider).child(
                row()
                    .w_full()
                    .px(14.0)
                    .py(10.0)
                    .gap(12.0)
                    .align_center()
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(text_raw(when(copy.at), bold(14.0, TEXT).lines(1)))
                            .child(text_raw(format!("{} · {}", copy.from, format_bytes(copy.bytes)), font(12.0, TEXT_SECONDARY).lines(1))),
                    )
                    .child(action_pill(ui, me, if sure { "Yes, restore it" } else { "Restore" }, false, sure)),
            );
        }
        page = page
            .child(
                text("Restoring replaces what's in Vinyl on this computer with the copy. A paired phone keeps its music, and the two are joined again.", font(12.5, TEXT_SECONDARY).line_height(1.45))
                    .margin(14.0, 8.0, 8.0, 8.0),
            )
            .child(list);
    }
    page
}
