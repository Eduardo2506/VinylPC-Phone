use super::devices::{FIELD_BG, GREEN, RED};
use super::settings::{action_pill, back_button, light_badge, page_title, section_title};
use super::Shell;
use crate::gfx::{Color, Rect};
use crate::i18n::{tr, tr_str};
use crate::theme::{bold, font, TEXT, TEXT_SECONDARY};
use crate::ui::{col, div, icon, id, id_at, paint, row, text, text_raw, El, Ui};
use crate::widgets::{text_field, TextFieldOpts};
use vinyl_core::tv::{Found, Stage};

const STEPS: [&str; 3] = [
    "On the TV, open Settings, then About, and press the Build line 7 times.",
    "Go back to Settings, open Developer options and turn on USB or network debugging.",
    "Pick your TV here and accept the notice on its screen.",
];

fn steps<'a>() -> El<'a> {
    let mut list = col().w_full().gap(12.0).pad(18.0, 18.0, 18.0, 18.0).radius(22.0).bg(FIELD_BG);
    for (k, words) in STEPS.iter().enumerate() {
        list = list.child(
            row()
                .w_full()
                .gap(12.0)
                .child(row().size(24.0, 24.0).radius(12.0).center().no_shrink().bg(Color::WHITE.with_alpha(0.14)).child(text_raw((k + 1).to_string(), bold(12.0, TEXT))))
                .child(text(*words, font(13.5, TEXT).line_height(1.4)).grow(1.0).min_w(0.0)),
        );
    }
    list.child(text("Only the first time. Vinyl lets you know on the TV when there's a new version.", font(12.0, TEXT_SECONDARY)))
}

fn told(stage: &Stage) -> (String, Option<f32>, Color) {
    let words = |s: &'static str| tr_str(s).to_string();
    match stage {
        Stage::Connecting => (words("Connecting to the TV…"), None, TEXT),
        Stage::Allow => (words("Look at the TV and accept the notice."), None, TEXT),
        Stage::Downloading(share) => (words("Downloading Vinyl for this TV…"), Some(share * 0.45), TEXT),
        Stage::Sending(share) => (words("Sending Vinyl to the TV…"), Some(0.45 + share * 0.5), TEXT),
        Stage::Installing => (words("Installing on the TV…"), Some(0.97), TEXT),
        Stage::Done(version) => (tr_str("Vinyl {version} is on your TV.").replace("{version}", version), Some(1.0), GREEN),
        Stage::Failed(why) => (tr(why.clone().into()).into_owned(), None, RED),
    }
}

fn progress<'a>(ui: &mut Ui, name: &str, stage: &Stage) -> El<'a> {
    let (words, share, color) = told(stage);
    let ended = matches!(stage, Stage::Done(_) | Stage::Failed(_));
    let time = ui.time();
    let bar = paint(move |p, r: Rect| {
        p.scene.fill(r, r.h / 2.0, Color::WHITE.with_alpha(0.1));
        let filled = match share {
            Some(share) => Rect::new(r.x, r.y, (r.w * share).max(r.h), r.h),
            None => Rect::new(r.x + (r.w * 0.7) * (0.5 - 0.5 * (time * 2.2).cos()), r.y, r.w * 0.3, r.h),
        };
        p.scene.fill(filled, r.h / 2.0, Color::WHITE);
    });
    let failed = matches!(stage, Stage::Failed(_));
    col()
        .w_full()
        .gap(12.0)
        .pad(18.0, 18.0, 18.0, 18.0)
        .radius(22.0)
        .bg(FIELD_BG)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .align_center()
                .child(light_badge("tv"))
                .child(col().grow(1.0).min_w(0.0).gap(3.0).child(text_raw(name.to_string(), bold(14.0, TEXT).lines(1))).child(text_raw(words, font(12.5, color).line_height(1.35))))
                .child(action_pill(ui, id("tv-stop"), if ended { "Close" } else { "Cancel" }, false, ended)),
        )
        .child_if(!failed, || bar.w_full().h(5.0))
        .child_if(matches!(stage, Stage::Done(_)), || text("You can turn debugging off on the TV now. To bring your music, link it with your phone.", font(12.0, TEXT_SECONDARY).line_height(1.4)))
}

fn found<'a>(ui: &mut Ui, k: usize, tv: &Found) -> El<'a> {
    let (note, color) = match (tv.ready, tv.needs_code) {
        (true, _) => ("Ready", GREEN),
        (false, true) => ("Asks for a pairing code, not supported yet", TEXT_SECONDARY),
        _ => ("Turn on debugging on the TV", TEXT_SECONDARY),
    };
    row()
        .w_full()
        .pad(12.0, 14.0, 12.0, 14.0)
        .gap(12.0)
        .radius(22.0)
        .align_center()
        .bg(FIELD_BG)
        .child(light_badge("tv"))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(text_raw(tv.name.clone(), bold(14.0, TEXT).lines(1)))
                .child(row().gap(6.0).align_center().child(div().size(7.0, 7.0).radius(3.5).no_shrink().bg(color)).child(text(note, font(12.0, TEXT_SECONDARY).lines(1)))),
        )
        .child_if(tv.ready, || action_pill(ui, id_at("tv-send", k), "Send", false, true))
}

pub(super) fn page<'a>(shell: &mut Shell, ui: &mut Ui) -> El<'a> {
    shell.backend.tv.look();
    ui.keep_moving();
    let view = shell.backend.tv.view();
    if ui.clicked(id("tv-stop")) {
        shell.backend.tv.stop();
    }
    for (k, tv) in view.found.iter().enumerate() {
        if ui.clicked(id_at("tv-send", k)) {
            shell.backend.tv_send(tv.name.clone(), tv.host.clone());
        }
    }
    let body = col().w_full().child(back_button(ui, id("dev-back"), "Device integration")).child(page_title("Vinyl on your TV"));
    if let Some((name, stage)) = &view.job {
        return body.child(progress(ui, name, stage));
    }

    let mut list = col().w_full().gap(8.0);
    for (k, tv) in view.found.iter().enumerate() {
        list = list.child(found(ui, k, tv));
    }
    if view.found.is_empty() {
        list = list.child(
            row()
                .w_full()
                .pad(15.0, 18.0, 15.0, 18.0)
                .gap(12.0)
                .radius(22.0)
                .align_center()
                .bg(FIELD_BG)
                .child(icon("tv", 17.0, TEXT_SECONDARY))
                .child(text("Looking for Android TVs on your Wi-Fi…", font(13.5, TEXT_SECONDARY)).grow(1.0).min_w(0.0)),
        );
    }

    let address = &mut shell.settings_ui.devices.tv_address;
    let opts = TextFieldOpts { placeholder: "192.168.1.42", max_len: 21, height: 40.0, radius: 20.0, font_size: 13.5, ..TextFieldOpts::default() };
    let (field, _, entered) = text_field(ui, id("tv-address"), address, opts);
    let typed = address.trim().to_string();
    let valid = typed.rsplit_once(':').map_or(typed.as_str(), |(ip, _)| ip).parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private() || ip.is_loopback() || ip.is_link_local());
    if (entered || ui.clicked(id("tv-address-send"))) && valid {
        shell.backend.tv_send(typed.clone(), typed);
    }
    let by_hand = row().w_full().gap(8.0).align_center().child(div().grow(1.0).min_w(0.0).child(field)).child_if(valid, || action_pill(ui, id("tv-address-send"), "Send", false, true));

    body.child(steps())
        .child(section_title("Your TVs"))
        .child(list)
        .child(section_title("Not listed? Type its IP address"))
        .child(by_hand)
        .child(text("Works with Android TV and Google TV. Samsung and LG TVs don't use Android.", font(12.0, TEXT_SECONDARY).line_height(1.4)).margin(14.0, 0.0, 0.0, 4.0))
}
