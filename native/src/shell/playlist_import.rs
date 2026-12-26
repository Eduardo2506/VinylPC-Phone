use super::settings_prefs::blur_enabled;
use super::sheet::{panel, scrim, TILE};
use super::Shell;
use crate::backend::ImportNews;
use crate::gfx::{Color, Rect, Scene, TextSystem};
use crate::i18n::tr;
use crate::theme::{bold, font, ACCENT, ACCENT_INK, TEXT, TEXT_SECONDARY, TEXT_TERTIARY};
use crate::ui::{col, div, icon, id, id_at, row, text, El, Id, Ui};
use crate::widgets::{bounce, hover, text_field, TextFieldOpts};
use vinyl_core::import::ImportList;
use std::collections::HashSet;

const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 400.0;
const EXPORTER: &str = "https://exportify.app/";
const PAD: f32 = 20.0;
const BUTTON_H: f32 = 44.0;
const SHOWN: usize = 200;

const HELP: &str = "Links work for lists shared from Vinyl and public playlists on Spotify, Apple Music, Deezer and YouTube Music. To bring all your Spotify playlists and liked songs, sign in with the button below.";

#[derive(Default)]
enum Stage {
    #[default]
    Ask,
    Reading,
    Waiting(u64),
    Signing(u64),
    Fetching { run: u64, done: usize, total: usize },
    Ready(Vec<ImportList>, HashSet<usize>),
    Running { run: u64, done: usize, total: usize, found: usize },
    Finished { made: usize, found: usize, missing: Vec<String>, rest: Vec<ImportList>, trouble: Option<String> },
}

#[derive(Default)]
pub(crate) struct PlaylistImport {
    open: bool,
    link: String,
    problem: Option<String>,
    unread: usize,
    stage: Stage,
}

impl PlaylistImport {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        if matches!(&self.stage, Stage::Finished { rest, .. } if rest.is_empty()) {
            self.restart();
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Reading | Stage::Waiting(_) | Stage::Signing(_) | Stage::Fetching { .. } | Stage::Running { .. })
    }

    fn restart(&mut self) {
        self.stage = Stage::Ask;
        self.link.clear();
        self.problem = None;
        self.unread = 0;
    }
}

pub(super) fn accept(shell: &mut Shell, news: ImportNews) {
    if let ImportNews::Account { name, photo } = news {
        shell.onboarding.use_account(name, photo, &shell.settings);
        return;
    }
    let import = &mut shell.playlist_import;
    let current = match import.stage {
        Stage::Running { run, .. } | Stage::Fetching { run, .. } | Stage::Waiting(run) | Stage::Signing(run) => Some(run),
        _ => None,
    };
    match news {
        ImportNews::Read(Ok(lists)) if matches!(import.stage, Stage::Reading) => {
            import.problem = None;
            import.stage = Stage::Ready(lists, HashSet::new());
        }
        ImportNews::Read(Err(message)) if matches!(import.stage, Stage::Reading) => {
            import.problem = Some(message);
            import.stage = Stage::Ask;
        }
        ImportNews::SignedIn { run } if current == Some(run) => {
            import.open = true;
            import.stage = Stage::Fetching { run, done: 0, total: 0 };
        }
        ImportNews::Fetching { run, done, total } if current == Some(run) => import.stage = Stage::Fetching { run, done, total },
        ImportNews::Refused { run, message } if current == Some(run) => {
            import.problem = Some(message);
            import.stage = Stage::Ask;
        }
        ImportNews::Unread(lists) => import.unread = lists,
        ImportNews::Arrived { run, lists } if current == Some(run) => match lists {
            Some(lists) => {
                import.open = true;
                import.stage = Stage::Ready(lists, HashSet::new());
            }
            None => import.stage = Stage::Ask,
        },
        ImportNews::NothingPicked if matches!(import.stage, Stage::Reading) => import.stage = Stage::Ask,
        ImportNews::Progress { run, done, total, found } if current == Some(run) => import.stage = Stage::Running { run, done, total, found },
        ImportNews::Finished { run, made, found, missing, rest, trouble } if current == Some(run) => {
            let summary = trouble.clone().unwrap_or_else(|| summary(found, missing.len()));
            let hidden = !import.open;
            import.stage = Stage::Finished { made, found, missing, rest, trouble };
            if hidden {
                shell.toast(summary);
            }
        }
        _ => {}
    }
}

pub(super) fn snapshot(shell: &mut Shell, link: &str, run: bool) {
    shell.playlist_import.open = true;
    if run {
        start(shell);
    } else {
        shell.playlist_import.link = link.to_string();
        let file = std::path::PathBuf::from(link);
        if file.is_dir() {
            shell.playlist_import.stage = Stage::Waiting(shell.backend.import_watch(file));
        } else if file.is_file() {
            shell.playlist_import.stage = Stage::Reading;
            accept(shell, ImportNews::Read(vinyl_core::import::files::read(&[file])));
        } else if !link.is_empty() {
            read_link(shell);
        }
    }
}

pub(super) fn given(shell: &mut Shell, list: &str) {
    shell.sheet.close();
    shell.playlist_import.restart();
    shell.playlist_import.open = true;
    if vinyl_core::import::handed::is_ours(list) {
        shell.playlist_import.link = list.to_string();
        return read_link(shell);
    }
    shell.playlist_import.stage = Stage::Reading;
    shell.backend.import_paths(vec![list.into()]);
}

fn summary(found: usize, missing: usize) -> String {
    if missing == 0 {
        return format!("{found} songs are now in your library.");
    }
    format!("Imported {found} songs, {missing} not found.")
}

fn read_link(shell: &mut Shell) {
    let link = shell.playlist_import.link.trim().to_string();
    if link.is_empty() {
        return;
    }
    shell.playlist_import.problem = None;
    shell.playlist_import.stage = Stage::Reading;
    shell.backend.import_link(link);
}

fn connect_spotify(shell: &mut Shell) {
    if cfg!(windows) {
        shell.playlist_import.problem = None;
        shell.playlist_import.unread = 0;
        shell.playlist_import.stage = Stage::Signing(shell.backend.import_spotify());
        return;
    }
    let folder = vinyl_core::import::watch::downloads_folder();
    shell.playlist_import.problem = None;
    match folder {
        Some(folder) if vinyl_core::integrations::open_in_browser(EXPORTER) => {
            shell.playlist_import.stage = Stage::Waiting(shell.backend.import_watch(folder));
        }
        _ => shell.playlist_import.problem = Some(format!("Couldn't open the browser. Go to {EXPORTER} and choose the file here.")),
    }
}

fn step<'a>(number: &'static str, label: &'static str) -> El<'a> {
    let mark = row().size(24.0, 24.0).radius(12.0).no_shrink().center().bg(Color::WHITE.with_alpha(0.12)).child(text(number, bold(12.0, TEXT)));
    row().w_full().no_shrink().gap(12.0).align_center().child(mark).child(text(label, font(13.5, TEXT)).grow(1.0).min_w(0.0))
}

fn start(shell: &mut Shell) {
    let lists: Vec<ImportList> = match std::mem::take(&mut shell.playlist_import.stage) {
        Stage::Ready(lists, off) if off.len() < lists.len() => lists.into_iter().enumerate().filter(|(i, _)| !off.contains(i)).map(|(_, l)| l).collect(),
        Stage::Finished { rest, .. } if !rest.is_empty() => rest,
        other => {
            shell.playlist_import.stage = other;
            return;
        }
    };
    let total = lists.iter().map(|l| l.tracks.len()).sum();
    let run = shell.backend.import_start(lists);
    shell.playlist_import.stage = Stage::Running { run, done: 0, total, found: 0 };
}

fn button<'a>(ui: &mut Ui, me: Id, label: &'static str, main: bool, ready: bool) -> El<'a> {
    let lit = if ready { hover(ui, me) } else { 0.0 };
    let press = bounce(ui, me, 1.0, 0.97);
    let (back, ink) = match (main, ready) {
        (true, true) => (ACCENT.with_alpha(0.9 + 0.1 * lit), ACCENT_INK),
        (_, true) => (Color::WHITE.with_alpha(0.08 + 0.07 * lit), TEXT),
        _ => (TILE, Color::WHITE.with_alpha(0.4)),
    };
    row().id(me).h(BUTTON_H).grow(1.0).radius(BUTTON_H / 2.0).center().bg(back).scale(press).child(text(label, bold(13.5, ink)))
}

fn words(line: String) -> String {
    tr(line.into()).into_owned()
}

fn progress_bar<'a>(fraction: f32) -> El<'a> {
    let width = WIDTH - PAD * 2.0;
    div().w_full().h(6.0).radius(3.0).bg(Color::WHITE.with_alpha(0.12)).child(div().w((width * fraction).max(6.0)).h(6.0).radius(3.0).bg(ACCENT))
}

fn rows<'a>(me: Id, lines: impl Iterator<Item = (String, Option<String>)>, count: usize) -> El<'a> {
    let mut list = col().scroll_y(me).w_full().grow(1.0).min_h(0.0).gap(8.0);
    for (name, side) in lines.take(SHOWN) {
        list = list.child(
            row()
                .w_full()
                .no_shrink()
                .gap(12.0)
                .align_center()
                .child(text(name, font(13.5, TEXT).lines(1)).grow(1.0).min_w(0.0))
                .child_opt(side.map(|s| text(s, font(12.5, TEXT_SECONDARY)).no_shrink())),
        );
    }
    list.child_if(count > SHOWN, || text(words(format!("and {} more", count - SHOWN)), font(12.5, TEXT_TERTIARY)).no_shrink())
}

fn choices<'a>(ui: &mut Ui, lists: &[ImportList], off: &HashSet<usize>) -> El<'a> {
    let mut all = col().scroll_y(id("pi-rows")).w_full().grow(1.0).min_h(0.0).gap(4.0);
    for (i, list) in lists.iter().enumerate().take(SHOWN) {
        let me = id_at("pi-pick", i);
        let lit = hover(ui, me);
        let on = !off.contains(&i);
        let name = if list.liked { words(list.name.clone()) } else { list.name.clone() };
        let mark = row().size(20.0, 20.0).radius(10.0).no_shrink().center();
        let mark = if on { mark.bg(ACCENT).child(icon("check", 11.0, ACCENT_INK)) } else { mark.stroke(1.5, Color::WHITE.with_alpha(0.3)) };
        all = all.child(
            row()
                .id(me)
                .w_full()
                .h(36.0)
                .px(8.0)
                .radius(10.0)
                .no_shrink()
                .gap(10.0)
                .align_center()
                .bg(Color::WHITE.with_alpha(0.07 * lit))
                .child(mark)
                .child(text(name, font(13.5, if on { TEXT } else { TEXT_TERTIARY }).lines(1)).grow(1.0).min_w(0.0))
                .child(text(words(format!("{} songs", list.tracks.len())), font(12.5, TEXT_SECONDARY)).no_shrink()),
        );
    }
    all.child_if(lists.len() > SHOWN, || text(words(format!("and {} more", lists.len() - SHOWN)), font(12.5, TEXT_TERTIARY)).no_shrink())
}

pub(super) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, h: f32) {
    let showing = shell.playlist_import.open;
    let open = ui.flag(id("playlist-import"), showing, if showing { 0.32 } else { 0.22 });
    if open < 0.001 {
        return;
    }
    if ui.clicked(id("pi-scrim")) || ui.clicked(id("pi-close")) {
        shell.playlist_import.close();
    }
    if ui.clicked(id("pi-file")) {
        shell.backend.import_cancel();
        shell.playlist_import.problem = None;
        shell.playlist_import.stage = Stage::Reading;
        shell.backend.import_file();
    }
    if ui.clicked(id("pi-start")) {
        start(shell);
    }
    if ui.clicked(id("pi-stop")) {
        shell.backend.import_cancel();
    }
    if ui.clicked(id("pi-again")) {
        shell.playlist_import.restart();
    }

    if ui.clicked(id("pi-export")) {
        connect_spotify(shell);
    }
    if ui.clicked(id("pi-page")) {
        let _ = vinyl_core::integrations::open_in_browser(EXPORTER);
    }
    if ui.clicked(id("pi-back")) {
        shell.backend.import_cancel();
        shell.playlist_import.restart();
    }
    if let Stage::Ready(lists, off) = &mut shell.playlist_import.stage {
        for i in (0..lists.len().min(SHOWN)).filter(|_| lists.len() > 1) {
            if ui.clicked(id_at("pi-pick", i)) && !off.remove(&i) {
                off.insert(i);
            }
        }
    }

    let field = if matches!(shell.playlist_import.stage, Stage::Ask) {
        let opts = TextFieldOpts { placeholder: "Playlist link", max_len: 2400, height: BUTTON_H, radius: 16.0, clearable: true, icon: Some("link"), ..TextFieldOpts::default() };
        let (field, _, entered) = text_field(ui, id("pi-link"), &mut shell.playlist_import.link, opts);
        if entered || ui.clicked(id("pi-read")) {
            read_link(shell);
        }
        Some(field)
    } else {
        None
    };

    let import = &shell.playlist_import;
    let actions = row().w_full().no_shrink().gap(10.0);
    let title = match &import.stage {
        Stage::Finished { rest, .. } if !rest.is_empty() => "Import paused",
        Stage::Finished { made: 0, found: 0, .. } => "Nothing was imported",
        Stage::Finished { .. } => "Import finished",
        _ => "Import playlist",
    };
    let content = col().w_full().grow(1.0).min_h(0.0).gap(14.0);
    let content = match &import.stage {
        Stage::Ask => {
            let ready = !import.link.trim().is_empty();
            content
                .child(text("Paste a link or choose a file", bold(13.5, TEXT)))
                .child_opt(field)
                .child_opt(import.problem.clone().map(|p| text(words(p), font(13.0, Color::hex(0xff8a80)))))
                .child(text(HELP, font(12.5, TEXT_SECONDARY)))
                .child(div().grow(1.0))
                .child(row().w_full().no_shrink().child(button(ui, id("pi-export"), "Bring everything from Spotify", false, true)))
                .child(actions.child(button(ui, id("pi-file"), "Choose files", false, true)).child(button(ui, id("pi-read"), "Read playlist", true, ready)))
        }
        Stage::Reading => content.child(col().w_full().grow(1.0).center().child(text("Reading the playlist…", font(14.0, TEXT_SECONDARY)))),
        Stage::Waiting(_) => content
            .child(text("Bring everything from Spotify", bold(15.0, TEXT)))
            .child(step("1", "Sign in with Spotify on the page that opened in your browser."))
            .child(step("2", "Press Export All, at the top right of the table."))
            .child(step("3", "That's it. Vinyl finds the download and shows your playlists here."))
            .child(text("Waiting for the download…", font(12.5, TEXT_SECONDARY)))
            .child(text("Exportify is a separate website, not part of Vinyl. It asks Spotify for read access.", font(12.0, TEXT_TERTIARY)))
            .child(div().grow(1.0))
            .child(actions.child(button(ui, id("pi-back"), "Cancel", false, true)).child(button(ui, id("pi-file"), "Choose files", false, true)).child(button(ui, id("pi-page"), "Open page", true, true))),
        Stage::Signing(_) => content
            .child(div().grow(1.0))
            .child(text("Sign in to Spotify", bold(15.0, TEXT)))
            .child(text("Use the window that just opened. It closes by itself and your playlists show up here.", font(13.0, TEXT_SECONDARY)))
            .child(text("Your password goes straight to Spotify. Vinyl never sees it or keeps the session.", font(12.0, TEXT_TERTIARY)))
            .child(div().grow(1.0))
            .child(actions.child(button(ui, id("pi-back"), "Cancel", false, true))),
        Stage::Fetching { done, total, .. } => content
            .child(div().grow(1.0))
            .child(text("Reading your playlists", bold(15.0, TEXT)))
            .child(progress_bar(*done as f32 / (*total).max(1) as f32))
            .child_if(*total > 0, || text(words(format!("{done} of {total} lists")), font(13.0, TEXT_SECONDARY)))
            .child(div().grow(1.0))
            .child(actions.child(button(ui, id("pi-back"), "Cancel", false, true))),
        Stage::Ready(lists, off) => {
            let chosen = || lists.iter().enumerate().filter(|(i, _)| !off.contains(i)).map(|(_, l)| l);
            let songs: usize = chosen().map(|l| l.tracks.len()).sum();
            let partial = chosen().any(|l| l.partial);
            let (head, about, body) = match lists.as_slice() {
                [only] => (
                    if only.liked { words(only.name.clone()) } else { only.name.clone() },
                    words(format!("{songs} songs")),
                    rows(id("pi-rows"), only.tracks.iter().map(|t| (t.label(), None)), only.tracks.len()),
                ),
                many => (words(format!("{} lists, {songs} songs", chosen().count())), words("Click a playlist to leave it out.".into()), choices(ui, many, off)),
            };
            content
                .child(col().w_full().no_shrink().gap(3.0).child(text(head, bold(15.0, TEXT).lines(1))).child(text(about, font(12.5, TEXT_SECONDARY))))
                .child_if(partial, || text("This playlist may be incomplete. Export it as CSV to get every song.", font(12.5, Color::hex(0xffcc80))).no_shrink())
                .child_if(import.unread > 0, || text(words(format!("{} lists couldn't be read.", import.unread)), font(12.5, Color::hex(0xffcc80))).no_shrink())
                .child(body)
                .child(actions.child(button(ui, id("pi-again"), "Import another", false, true)).child(button(ui, id("pi-start"), "Import", true, songs > 0)))
        }
        Stage::Running { done, total, found, .. } => {
            let fraction = *done as f32 / (*total).max(1) as f32;
            content
                .child(div().grow(1.0))
                .child(text("Saving your songs", bold(15.0, TEXT)))
                .child(progress_bar(fraction))
                .child(text(words(format!("{done} of {total} checked, {found} found")), font(13.0, TEXT_SECONDARY)))
                .child(div().grow(1.0))
                .child(actions.child(button(ui, id("pi-stop"), "Stop import", false, true)))
        }
        Stage::Finished { found, missing, rest, trouble, .. } => content
            .child(text(words(summary(*found, missing.len())), font(14.0, TEXT_SECONDARY)).no_shrink())
            .child_opt(trouble.clone().map(|t| text(words(t), font(13.0, Color::hex(0xff8a80))).no_shrink()))
            .child_if(!rest.is_empty(), || {
                let left: usize = rest.iter().map(|l| l.tracks.len()).sum();
                text(words(format!("{left} songs still to check")), font(13.0, TEXT_SECONDARY)).no_shrink()
            })
            .child_if(!missing.is_empty(), || text("Songs not found", bold(13.5, TEXT)).no_shrink())
            .child(rows(id("pi-missing"), missing.iter().map(|m| (m.clone(), None)), missing.len()))
            .child(actions.child(button(ui, id("pi-again"), "Import another", false, true)).child(if rest.is_empty() { button(ui, id("pi-close"), "Done", true, true) } else { button(ui, id("pi-start"), "Continue import", true, true) })),
    };

    let close = id("pi-close");
    let close_lit = hover(ui, close);
    let finished = matches!(&import.stage, Stage::Finished { rest, .. } if rest.is_empty());
    let head = row()
        .w_full()
        .h(32.0)
        .no_shrink()
        .align_center()
        .justify_between()
        .child(text(title, bold(17.0, TEXT)))
        .child_if(!finished, || row().id(close).size(32.0, 32.0).radius(16.0).center().bg(Color::WHITE.with_alpha(0.08 + 0.08 * close_lit)).child(icon("close", 13.0, TEXT)));
    let glass = blur_enabled(&shell.settings);
    scrim(ui, scene, text_system, id("pi-scrim"), open, w, h);
    let rect = Rect::new(((w - WIDTH) * 0.5).max(16.0), ((h - HEIGHT) * 0.5).max(16.0), WIDTH, HEIGHT);
    let body = col().w_full().h_full().gap(14.0).child(head).child(content);
    ui.render(scene, text_system, panel(id("pi-panel"), open, 0.0, WIDTH, HEIGHT, PAD, glass).child(body), rect);
}
