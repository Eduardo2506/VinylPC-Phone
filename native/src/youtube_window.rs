use serde_json::Value;
use std::io::Write;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};
use wry::{NewWindowResponse, WebView, WebViewBuilder};

pub(crate) const FLAG: &str = "--youtube-window";

const HOME: &str = "https://music.youtube.com/";
const START: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";
const READER: &str = include_str!("youtube_page.js");

struct SignedIn(String);

struct Page {
    proxy: EventLoopProxy<SignedIn>,
    start: String,
    view: Option<WebView>,
    window: Option<Window>,
}

fn secure(url: &str) -> bool {
    url.starts_with("https://") || url == "about:blank"
}

fn from_music(uri: &wry::http::Uri) -> bool {
    uri.scheme_str() == Some("https") && uri.host() == Some("music.youtube.com")
}

fn account_line(page: &str, cookies: &[(String, String)]) -> Option<String> {
    let mut line: Value = serde_json::from_str(page).ok()?;
    if line.get("kind")?.as_str()? != "signed-in" {
        return None;
    }
    let cookie = cookies.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("; ");
    line["kind"] = "account".into();
    line["cookie"] = cookie.into();
    Some(line.to_string())
}

impl Page {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let looks = Window::default_attributes().with_title("Vinyl · YouTube Music").with_inner_size(LogicalSize::new(980.0, 760.0)).with_window_icon(crate::window_icon());
        let window = event_loop.create_window(looks).map_err(|e| e.to_string())?;
        let proxy = self.proxy.clone();
        let view = WebViewBuilder::new()
            .with_incognito(true)
            .with_initialization_script_for_main_only(READER, true)
            .with_navigation_handler(|url| secure(&url))
            .with_new_window_req_handler(|url, _| if secure(&url) { NewWindowResponse::Allow } else { NewWindowResponse::Deny })
            .with_ipc_handler(move |request| {
                if from_music(request.uri()) {
                    let _ = proxy.send_event(SignedIn(request.into_body()));
                }
            })
            .with_url(&self.start)
            .build(&window)
            .map_err(|e| e.to_string())?;
        self.view = Some(view);
        self.window = Some(window);
        Ok(())
    }

    fn cookies(&self) -> Vec<(String, String)> {
        let found = self.view.as_ref().and_then(|view| view.cookies_for_url(HOME).ok()).unwrap_or_default();
        found.iter().map(|c| (c.name().to_string(), c.value().to_string())).collect()
    }
}

impl ApplicationHandler<SignedIn> for Page {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            if let Err(why) = self.open(event_loop) {
                say(&serde_json::json!({ "kind": "failed", "why": why }).to_string());
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, SignedIn(page): SignedIn) {
        let Some(line) = account_line(&page, &self.cookies()) else { return };
        if let Some(window) = &self.window {
            window.set_visible(false);
        }
        say(&line);
        event_loop.exit();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            event_loop.exit();
        }
    }
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|_| out.flush());
}

pub(crate) fn run() -> Result<(), String> {
    let event_loop = EventLoop::<SignedIn>::with_user_event().build().map_err(|e| e.to_string())?;
    let mut page = Page { proxy: event_loop.create_proxy(), start: START.into(), view: None, window: None };
    event_loop.run_app(&mut page).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_youtube_music_can_say_who_signed_in() {
        assert!(from_music(&"https://music.youtube.com/".parse().unwrap()));
        for other in ["http://music.youtube.com/", "https://music.youtube.com.example.net/", "https://accounts.google.com/", "https://www.youtube.com/"] {
            assert!(!from_music(&other.parse().unwrap()), "{other}");
        }
        assert!(secure(START) && !secure("file:///C:/x") && !secure("http://a.b/"));
    }

    #[test]
    fn the_session_travels_with_its_cookies() {
        let cookies = [("SAPISID".to_string(), "key".to_string()), ("A".to_string(), "1".to_string())];
        let line = account_line(r#"{"kind":"signed-in","visitor":"Cgt","sync":"5||","index":"0"}"#, &cookies).unwrap();
        let session = vinyl_core::youtube::account::Session::from_page(&serde_json::from_str(&line).unwrap()).unwrap();
        assert_eq!((session.cookie.as_str(), session.visitor.as_deref()), ("SAPISID=key; A=1", Some("Cgt")));
        assert!(account_line(r#"{"kind":"other"}"#, &cookies).is_none() && account_line("nonsense", &cookies).is_none());
    }
}
