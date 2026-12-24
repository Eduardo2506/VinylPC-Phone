// the error toast, a glass pill at the foot of the page saying what went wrong, gone after a few seconds

use super::settings_prefs::blur_enabled;
use super::Shell;
use crate::gfx::{Color, Rect, Scene, TextSystem};
use crate::theme::{bold, font, BORDER_GLASS, GLASS_BLUR, GLASS_SATURATION, GLASS_TINT, PANEL, TEXT};
use crate::ui::{icon, id, row, text, Ui};
use crate::widgets::icon_button;

// long enough to read a sentence twice
const SHOWN_FOR: f32 = 6.0;

impl Shell {
    // toasts are the app's own words, so their formatted lines read in the app's language too
    pub(crate) fn toast(&mut self, message: String) {
        self.toast = Some((crate::i18n::tr(message.into()).into_owned(), None));
        self.toast_good = false;
    }

    pub(crate) fn good_news(&mut self, message: String) {
        self.toast(message);
        self.toast_good = true;
    }
}

// foot is where whatever floats at the bottom of the page begins, and the toast sits just above it
pub(super) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, main: Rect, foot: f32, now: f32) {
    if ui.clicked(id("toast-close")) {
        shell.toast = None;
    }
    // the clock starts the first frame it's seen, so a message raised between frames still gets its full time
    if let Some((_, shown)) = &mut shell.toast {
        let since = *shown.get_or_insert(now);
        if now - since > SHOWN_FOR {
            shell.toast = None;
        }
    }
    let on = ui.flag(id("toast"), shell.toast.is_some(), 0.4);
    let Some((message, _)) = shell.toast.as_ref().filter(|_| on > 0.001) else { return };
    let (tint, sign) = if shell.toast_good { (Color::hex(0x30a65a), icon("check", 11.0, TEXT)) } else { (Color::hex(0xff453a), text("!", bold(12.0, TEXT))) };
    let warn = row().size(20.0, 20.0).radius(10.0).center().no_shrink().bg(tint).child(sign);
    let glass_on = blur_enabled(&shell.settings);
    let mut pill = row()
        .gap(10.0)
        .pad(8.0, 8.0, 8.0, 12.0)
        .radius(12.0)
        .max_w(560.0)
        .bg(if glass_on { GLASS_TINT } else { PANEL })
        .stroke(1.0, BORDER_GLASS)
        .shadow(12.0, 32.0, Color::BLACK.with_alpha(0.48))
        .opacity(on)
        .offset(0.0, 16.0 * (1.0 - on))
        .child(warn)
        .child(text(message.clone(), font(13.0, TEXT).lines(2)).min_w(0.0))
        .child(icon_button(ui, id("toast-close"), "close", (12.0, 12.0), 24.0, 0.7));
    if glass_on {
        pill = pill.glass(GLASS_BLUR, GLASS_SATURATION);
    }
    let bar = row().w_full().justify_center().px(24.0).child(pill);
    ui.render(scene, text_system, bar, Rect::new(main.x, foot - 76.0, main.w, 52.0));
}
