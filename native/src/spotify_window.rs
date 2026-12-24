use std::io::Write;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};
use wry::{NewWindowResponse, WebView, WebViewBuilder};

pub(crate) const FLAG: &str = "--spotify-window";

const START: &str = "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2Fcollection%2Ftracks";
const READER: &str = include_str!("spotify_page.js");

enum News {
    Line(String),
}

struct Page {
    proxy: EventLoopProxy<News>,
    view: Option<WebView>,
    window: Option<Window>,
}

fn secure(url: &str) -> bool {
    url.starts_with("https://") || url == "about:blank"
}

fn from_player(uri: &wry::http::Uri) -> bool {
    uri.scheme_str() == Some("https") && uri.host() == Some("open.spotify.com")
}

impl Page {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let looks = Window::default_attributes().with_title("Vinyl · Spotify").with_inner_size(LogicalSize::new(1040.0, 760.0)).with_window_icon(crate::window_icon());
        let window = event_loop.create_window(looks).map_err(|e| e.to_string())?;
        let proxy = self.proxy.clone();
        let view = WebViewBuilder::new()
            .with_incognito(true)
            .with_initialization_script_for_main_only(READER, true)
            .with_navigation_handler(|url| secure(&url))
            .with_new_window_req_handler(|url, _| if secure(&url) { NewWindowResponse::Allow } else { NewWindowResponse::Deny })
            .with_ipc_handler(move |request| {
                if from_player(request.uri()) {
                    let _ = proxy.send_event(News::Line(request.into_body()));
                }
            })
            .with_url(START)
            .build(&window)
            .map_err(|e| e.to_string())?;
        self.view = Some(view);
        self.window = Some(window);
        Ok(())
    }
}

impl ApplicationHandler<News> for Page {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            if let Err(why) = self.open(event_loop) {
                say(&serde_json::json!({ "kind": "failed", "why": why }).to_string());
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, news: News) {
        let News::Line(line) = news;
        let kind = serde_json::from_str::<serde_json::Value>(&line).ok().and_then(|v| v.get("kind")?.as_str().map(str::to_owned));
        let Some(kind) = kind else { return };
        if kind == "signed-in" {
            if let Some(window) = &self.window {
                window.set_visible(false);
            }
        }
        if !say(&line) || kind == "done" || kind == "failed" {
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            event_loop.exit();
        }
    }
}

fn say(line: &str) -> bool {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").and_then(|_| out.flush()).is_ok()
}

pub(crate) fn run() -> Result<(), String> {
    let event_loop = EventLoop::<News>::with_user_event().build().map_err(|e| e.to_string())?;
    let mut page = Page { proxy: event_loop.create_proxy(), view: None, window: None };
    event_loop.run_app(&mut page).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_player_is_heard() {
        assert!(from_player(&"https://open.spotify.com/collection/tracks".parse().unwrap()));
        assert!(!from_player(&"http://open.spotify.com/".parse().unwrap()));
        assert!(!from_player(&"https://open.spotify.com.example.net/".parse().unwrap()));
        assert!(!from_player(&"https://accounts.spotify.com/login".parse().unwrap()));
        assert!(secure("https://accounts.google.com/") && !secure("file:///C:/x") && !secure("http://a.b/"));
    }
}
