use super::settings::{action_pill, card_group, light_badge, page_title, section_title};
use super::{Shell, WindowRequest};
use crate::gfx::Color;
use crate::i18n::tr_str;
use crate::theme::{bold, font, TEXT, TEXT_SECONDARY};
use crate::ui::{col, icon, id, image, row, text, text_raw, El, Ui};
use crate::widgets::hover;
use vinyl_core::integrations::open_in_browser;

const AUTHOR: &str = "https://github.com/Eduardo2506";
const FACE: &str = "https://github.com/Eduardo2506.png?size=160";
const DOWNLOAD: &str = "https://eduardo2506.github.io/VinylPC-Phone/";
const NOTICE: &str = include_str!("../../assets/licenses/notice.txt");
const LICENSE: &str = include_str!("../../../LICENSE");

#[derive(Default)]
pub(crate) struct AboutUi {
    reading: bool,
}

pub(crate) fn invitation() -> String {
    format!("{} {DOWNLOAD}", tr_str("I listen to music with Vinyl. Get it for your phone or your computer:"))
}

fn whatsapp(words: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-_.~".contains(&b);
    let words: String = words.bytes().map(|b| if safe(b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect();
    format!("https://wa.me/?text={words}")
}

fn clicks(shell: &mut Shell, ui: &Ui) {
    if ui.clicked(id("about-whatsapp")) && !open_in_browser(&whatsapp(&invitation())) {
        shell.toast("Couldn't open WhatsApp.".into());
    }
    if ui.clicked(id("about-copy")) {
        if crate::system::copy_text(invitation()) {
            shell.good_news("Link copied. Paste it in Discord or wherever you want.".into());
        } else {
            shell.toast("Couldn't copy the link. Try again in a moment.".into());
        }
    }
    if ui.clicked(id("about-more")) {
        shell.window_request = Some(WindowRequest::ShareVinyl);
    }
    if ui.clicked(id("about-author")) {
        open_in_browser(AUTHOR);
    }
    if ui.clicked(id("about-license")) {
        shell.about.reading = !shell.about.reading;
    }
}

pub(super) fn page<'a>(shell: &mut Shell, ui: &mut Ui, grain: f32) -> El<'a> {
    clicks(shell, ui);
    let head = row()
        .w_full()
        .gap(16.0)
        .align_center()
        .child(row().size(64.0, 64.0).radius(18.0).center().no_shrink().bg(Color::WHITE.with_alpha(0.08)).child(icon("vinyl", 34.0, TEXT)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(text_raw("Vinyl", bold(24.0, TEXT)))
                .child(text_raw(tr_str("Version {number}").replace("{number}", super::update::VERSION), font(13.0, TEXT_SECONDARY))),
        );

    let mut ways = row().w_full().wrap().gap(10.0).child(action_pill(ui, id("about-whatsapp"), "WhatsApp", false, true)).child(action_pill(ui, id("about-copy"), "Copy link", false, false));
    if cfg!(windows) {
        ways = ways.child(action_pill(ui, id("about-more"), "More apps…", false, false));
    }
    let share = card_group()
        .pad(18.0, 18.0, 18.0, 18.0)
        .gap(14.0)
        .child(text("Send your friends the link to download Vinyl. It works for Android phones, Android TVs and Windows computers.", font(14.0, TEXT_SECONDARY).line_height(1.45)))
        .child(ways);

    let face = match shell.images.get(&shell.backend, FACE, 40.0, 40.0, grain) {
        Some(photo) => image(photo).size(40.0, 40.0).radius(20.0).no_shrink(),
        None => light_badge("artist"),
    };
    let author = id("about-author");
    let author = row()
        .id(author)
        .w_full()
        .px(14.0)
        .py(10.0)
        .gap(13.0)
        .radius(12.0)
        .align_center()
        .bg(Color::WHITE.with_alpha(0.05 * hover(ui, author)))
        .child(face)
        .child(text_raw("Eduardo2506", bold(14.0, TEXT)).grow(1.0).min_w(0.0));

    let reading = shell.about.reading;
    let mut license = card_group()
        .pad(18.0, 18.0, 18.0, 18.0)
        .gap(12.0)
        .child(text_raw("GNU General Public License v3.0", bold(14.0, TEXT)))
        .child(row().child(action_pill(ui, id("about-license"), if reading { "Hide the license" } else { "Read the license" }, false, false)));
    if reading {
        let paragraphs = [NOTICE, LICENSE].into_iter().flat_map(|part| part.split("\n\n")).flat_map(|part| part.split("\r\n\r\n")).map(str::trim).filter(|part| !part.is_empty());
        license = license.child(col().w_full().gap(9.0).children(paragraphs.map(|part| {
            let words = part.split_whitespace().collect::<Vec<_>>().join(" ");
            text_raw(words, font(12.0, TEXT_SECONDARY).line_height(1.45))
        })));
    }

    col()
        .w_full()
        .child(page_title("About Vinyl"))
        .child(card_group().pad(18.0, 18.0, 18.0, 18.0).child(head))
        .child(section_title("Share Vinyl"))
        .child(share)
        .child(section_title("Vinyl, created by"))
        .child(card_group().child(author))
        .child(section_title("License"))
        .child(license)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_invitation_fits_in_a_whatsapp_link() {
        let link = whatsapp("Escúchala & baja Vinyl: https://a.b/c?d=1");
        assert_eq!(link, "https://wa.me/?text=Esc%C3%BAchala%20%26%20baja%20Vinyl%3A%20https%3A%2F%2Fa.b%2Fc%3Fd%3D1");
        assert!(invitation().ends_with(DOWNLOAD));
    }
}
