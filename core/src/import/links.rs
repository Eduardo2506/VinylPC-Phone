use super::{handed, ImportList, ImportTrack};
use crate::youtube::innertube::InnerTube;
use crate::youtube::models::SongItem;
use base64::Engine;
use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::LazyLock;
use std::time::Duration;

const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";
const SPOTIFY_PAGE: usize = 100;
const MAX_PAGES: usize = 100;
const UNSUPPORTED: &str = "Paste a playlist or album link from Spotify, Apple Music, Deezer or YouTube Music.";
const TIDAL: &str = "Tidal doesn't show its playlists without an account. Export it as CSV with TuneMyMusic and choose the file here.";
const OFFLINE: &str = "Couldn't reach that service. Check your connection and try again.";
const PRIVATE: &str = "Couldn't open that playlist. Make sure it's public and the link is right.";
const UNREADABLE: &str = "That page came back without songs. Export the playlist as CSV and choose the file here.";
const CUT: &str = "That Vinyl link is incomplete. Ask for it again and copy it whole.";
const BUSY: &str = "That service is getting too many requests. Wait a minute and try again.";

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).expect("valid pattern"));
    };
}

pattern!(URL, r"https?://\S+");
pattern!(SPOTIFY_LINK, r"(?i)(?:open\.spotify\.com/(?:intl-[a-z-]+/)?(?:embed/)?(?:user/[^/?#]+/)?|spotify:(?:user:[^:]+:)?)(playlist|album|track)[/:]([A-Za-z0-9]{22})");
pattern!(APPLE_LINK, r"(?i)music\.apple\.com/(?:([a-z]{2})/)?(playlist|album)/(?:[^/?#]+/)?(pl\.[A-Za-z0-9._-]+|\d+)");
pattern!(DEEZER_LINK, r"(?i)deezer\.com/(?:[a-z]{2}/)?(playlist|album)/(\d+)");
pattern!(YOUTUBE_LIST, r"[?&]list=([A-Za-z0-9_-]+)");
pattern!(YOUTUBE_ALBUM, r"music\.youtube\.com/browse/(MPREb_[A-Za-z0-9_-]+)");
pattern!(NEXT_DATA, r#"(?is)<script[^>]*id="__NEXT_DATA__"[^>]*>(.*?)</script>"#);
pattern!(INITIAL_STATE, r#"(?is)<script[^>]*id="initial-state"[^>]*>(.*?)</script>"#);
pattern!(APPLE_DATA, r#"(?is)<script[^>]*id="serialized-server-data"[^>]*>(.*?)</script>"#);

const SHORT_HOSTS: &[&str] = &["spotify.link", "spotify.app.link", "spoti.fi", "deezer.page.link", "link.deezer.com", "dzr.page.link", "apple.co"];

#[derive(Debug, PartialEq)]
enum Link {
    Spotify { kind: String, id: String },
    Apple { country: String, kind: String, id: String },
    Deezer { kind: String, id: String },
    YouTubeList(String),
    YouTubeAlbum(String),
}

fn detect(text: &str) -> Option<Link> {
    if let Some(m) = SPOTIFY_LINK.captures(text) {
        return Some(Link::Spotify { kind: m[1].to_lowercase(), id: m[2].to_string() });
    }
    if let Some(m) = APPLE_LINK.captures(text) {
        let country = m.get(1).map_or("us".to_string(), |c| c.as_str().to_lowercase());
        return Some(Link::Apple { country, kind: m[2].to_lowercase(), id: m[3].to_string() });
    }
    if let Some(m) = DEEZER_LINK.captures(text) {
        return Some(Link::Deezer { kind: m[1].to_lowercase(), id: m[2].to_string() });
    }
    if let Some(m) = YOUTUBE_ALBUM.captures(text) {
        return Some(Link::YouTubeAlbum(m[1].to_string()));
    }
    if text.contains("youtube.com") || text.contains("youtu.be") {
        return YOUTUBE_LIST.captures(text).map(|m| Link::YouTubeList(m[1].to_string()));
    }
    None
}

fn is_short(url: &str) -> bool {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_lowercase)).is_some_and(|h| SHORT_HOSTS.contains(&h.as_str()))
}

pub async fn fetch(innertube: &InnerTube, input: &str) -> Result<ImportList, String> {
    let input = input.trim();
    if handed::is_ours(input) {
        return ours(innertube, input).await;
    }
    let text = URL.find(input).map_or(input, |m| m.as_str());
    if handed::is_short(text) {
        let short = if text.starts_with("http") { text.to_string() } else { format!("https://{text}") };
        if let Some(whole) = handed::open_short(&short).await {
            return ours(innertube, &whole).await;
        }
    }
    let link = match detect(text) {
        Some(link) => link,
        None if text.to_lowercase().contains("tidal.com") => return Err(TIDAL.into()),
        None if is_short(text) => follow(&innertube.http, text).await?,
        None => return Err(UNSUPPORTED.into()),
    };
    let list = match link {
        Link::Spotify { kind, id } => {
            let page = get(&innertube.http, &format!("https://open.spotify.com/embed/{kind}/{id}")).await?;
            parse_spotify(&page, &kind)
        }
        Link::Apple { country, kind, id } => {
            let page = get(&innertube.http, &format!("https://music.apple.com/{country}/{kind}/{id}")).await?;
            parse_apple(&page, &kind)
        }
        Link::Deezer { kind, id } => return deezer(&innertube.http, &kind, &id).await,
        Link::YouTubeList(id) => return youtube_list(innertube, &id).await,
        Link::YouTubeAlbum(id) => {
            let page = innertube.album(&id).await.map_err(|_| PRIVATE)?;
            Some(known(page.album.title, page.songs, false))
        }
    };
    list.filter(|l| !l.tracks.is_empty()).ok_or_else(|| UNREADABLE.into())
}

async fn send(http: &reqwest::Client, url: &str) -> Result<reqwest::Response, String> {
    for attempt in 0..3u64 {
        let response = http
            .get(url)
            .header("User-Agent", AGENT)
            .header("Accept-Language", "en-US,en;q=0.9")
            .send()
            .await
            .map_err(|_| OFFLINE)?;
        match response.status().as_u16() {
            200..=299 => return Ok(response),
            429 | 502..=504 if attempt < 2 => tokio::time::sleep(Duration::from_secs(1 << attempt)).await,
            429 => return Err(BUSY.into()),
            400..=499 => return Err(PRIVATE.into()),
            _ => return Err(OFFLINE.into()),
        }
    }
    Err(BUSY.into())
}

async fn get(http: &reqwest::Client, url: &str) -> Result<String, String> {
    send(http, url).await?.text().await.map_err(|_| OFFLINE.into())
}

async fn follow(http: &reqwest::Client, url: &str) -> Result<Link, String> {
    let response = send(http, url).await?;
    if let Some(link) = detect(response.url().as_str()) {
        return Ok(link);
    }
    let body = response.text().await.map_err(|_| OFFLINE)?;
    detect(&body).ok_or_else(|| UNSUPPORTED.into())
}

fn string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(|s| s.replace('\u{a0}', " ").trim().to_string()).filter(|s| !s.is_empty())
}

fn number(value: &Value, key: &str) -> Option<i64> {
    let v = value.get(key)?;
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str()?.parse().ok())
}

fn items<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn spotify_entity(html: &str) -> Option<Value> {
    if let Some(m) = NEXT_DATA.captures(html) {
        let root: Value = serde_json::from_str(&m[1]).ok()?;
        if let Some(entity) = root.pointer("/props/pageProps/state/data/entity") {
            return Some(entity.clone());
        }
    }
    let raw = base64::engine::general_purpose::STANDARD.decode(INITIAL_STATE.captures(html)?[1].trim()).ok()?;
    let root: Value = serde_json::from_slice(&raw).ok()?;
    root.pointer("/data/entity").or_else(|| root.get("entity")).cloned()
}

fn parse_spotify(html: &str, kind: &str) -> Option<ImportList> {
    let entity = spotify_entity(html)?;
    let name = string(&entity, "name").or_else(|| string(&entity, "title")).unwrap_or_else(|| "Spotify".into());
    if kind == "track" {
        let artists: Vec<String> = items(&entity, "artists").iter().filter_map(|a| string(a, "name")).collect();
        let artist = if artists.is_empty() { string(&entity, "subtitle").unwrap_or_default() } else { artists.join(", ") };
        let track = ImportTrack { title: name.clone(), artist, duration_ms: number(&entity, "duration"), ..ImportTrack::default() };
        return Some(ImportList { name, tracks: vec![track], partial: false, saved_as: None, liked: false });
    }
    let album = (kind == "album").then(|| name.clone());
    let tracks: Vec<ImportTrack> = items(&entity, "trackList")
        .iter()
        .filter_map(|t| {
            Some(ImportTrack {
                title: string(t, "title")?,
                artist: string(t, "subtitle").unwrap_or_default(),
                album: album.clone(),
                duration_ms: number(t, "duration"),
                ..ImportTrack::default()
            })
        })
        .collect();
    let partial = kind == "playlist" && tracks.len() >= SPOTIFY_PAGE;
    Some(ImportList { name, tracks, partial, saved_as: None, liked: false })
}

fn parse_apple(html: &str, kind: &str) -> Option<ImportList> {
    let root: Value = serde_json::from_str(&APPLE_DATA.captures(html)?[1]).ok()?;
    let page = root.pointer("/data/0/data").or_else(|| root.pointer("/0/data"))?;
    let sections = items(page, "sections");
    let header = sections.iter().find(|s| string(s, "itemKind").as_deref() == Some("containerDetailHeaderLockup")).and_then(|s| items(s, "items").first());
    let name = header.and_then(|h| string(h, "title")).unwrap_or_else(|| "Apple Music".into());
    let owner = header.and_then(|h| items(h, "subtitleLinks").first()).and_then(|l| string(l, "title")).unwrap_or_default();
    let tracks: Vec<ImportTrack> = sections
        .iter()
        .filter(|s| matches!(string(s, "itemKind").as_deref(), Some("trackLockup" | "songLockup" | "musicTrackLockup")))
        .flat_map(|s| items(s, "items"))
        .filter_map(|t| {
            let linked: Vec<String> = items(t, "subtitleLinks").iter().filter_map(|l| string(l, "title")).collect();
            let artist = string(t, "artistName").unwrap_or_else(|| if linked.is_empty() { owner.clone() } else { linked.join(", ") });
            let album = if kind == "album" { Some(name.clone()) } else { items(t, "tertiaryLinks").first().and_then(|l| string(l, "title")) };
            Some(ImportTrack { title: string(t, "title")?, artist, album, duration_ms: number(t, "duration"), ..ImportTrack::default() })
        })
        .collect();
    let partial = header.and_then(|h| number(h, "trackCount")).is_some_and(|total| total as usize > tracks.len());
    Some(ImportList { name, tracks, partial, saved_as: None, liked: false })
}

async fn deezer_json(http: &reqwest::Client, url: &str) -> Result<Value, String> {
    for attempt in 0..4u64 {
        let value: Value = serde_json::from_str(&get(http, url).await?).map_err(|_| UNREADABLE)?;
        match value.get("error") {
            None => return Ok(value),
            Some(e) if number(e, "code") == Some(4) => tokio::time::sleep(Duration::from_millis(1500 * (attempt + 1))).await,
            Some(_) => return Err(PRIVATE.into()),
        }
    }
    Err(BUSY.into())
}

async fn deezer(http: &reqwest::Client, kind: &str, id: &str) -> Result<ImportList, String> {
    let info = deezer_json(http, &format!("https://api.deezer.com/{kind}/{id}")).await?;
    let name = string(&info, "title").unwrap_or_else(|| "Deezer".into());
    let mut tracks = Vec::new();
    let mut next = Some(format!("https://api.deezer.com/{kind}/{id}/tracks?limit=100"));
    for _ in 0..MAX_PAGES {
        let Some(url) = next.take() else { break };
        let page = deezer_json(http, &url).await?;
        tracks.extend(items(&page, "data").iter().filter_map(|t| {
            Some(ImportTrack {
                title: string(t, "title")?,
                artist: t.get("artist").and_then(|a| string(a, "name")).unwrap_or_default(),
                album: if kind == "album" { Some(name.clone()) } else { t.get("album").and_then(|a| string(a, "title")) },
                duration_ms: number(t, "duration").map(|s| s * 1000),
                isrc: string(t, "isrc"),
                song: None,
                cover: t.get("album").and_then(|a| string(a, "cover_big")),
                added_at: None,
            })
        }));
        next = string(&page, "next").filter(|n| n.starts_with("https://api.deezer.com/"));
    }
    if tracks.is_empty() {
        return Err(PRIVATE.into());
    }
    Ok(ImportList { name, tracks, partial: next.is_some(), saved_as: None, liked: false })
}

fn known(name: String, songs: Vec<SongItem>, partial: bool) -> ImportList {
    let tracks = songs
        .into_iter()
        .map(|song| ImportTrack {
            title: song.title.clone(),
            artist: song.artist_names(),
            album: song.album.as_ref().map(|a| a.name.clone()),
            duration_ms: song.duration.map(|d| d * 1000),
            isrc: None,
            song: Some(song),
            cover: None,
            added_at: None,
        })
        .collect();
    ImportList { name, tracks, partial, saved_as: None, liked: false }
}

async fn ours(innertube: &InnerTube, input: &str) -> Result<ImportList, String> {
    let given = handed::read(input).ok_or(CUT)?;
    let songs = innertube.songs(&given.ids).await.map_err(|_| OFFLINE)?;
    if songs.is_empty() {
        return Err(UNREADABLE.into());
    }
    Ok(handed::list(given.name, songs))
}

async fn youtube_list(innertube: &InnerTube, id: &str) -> Result<ImportList, String> {
    let page = innertube.playlist(id).await.map_err(|_| PRIVATE)?;
    let mut songs = page.songs;
    let mut next = page.continuation;
    let mut seen = HashSet::new();
    let mut partial = false;
    while let Some(token) = next.take() {
        if seen.len() >= MAX_PAGES || !seen.insert(token.clone()) {
            partial = true;
            break;
        }
        match innertube.playlist_continuation(&token).await {
            Ok((more, after)) => {
                songs.extend(more);
                next = after;
            }
            Err(_) => partial = true,
        }
    }
    if songs.is_empty() {
        return Err(PRIVATE.into());
    }
    Ok(known(page.playlist.title, songs, partial))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore]
    async fn live_a_short_link_brings_the_whole_list() {
        let innertube = InnerTube::new();
        let whole = std::env::var("VINYL_TEST_LINK").unwrap();
        let short = handed::shorten(&innertube.http, &whole).await.unwrap();
        println!("{short}");
        for link in [short, "https://is.gd/C09BEk".to_string()] {
            let list = fetch(&innertube, &link).await.unwrap();
            println!("{} {}", list.name, list.tracks.len());
            assert!(!list.tracks.is_empty());
        }
    }

    #[test]
    fn tells_links_apart() {
        let spotify = Link::Spotify { kind: "playlist".into(), id: "37i9dQZF1DXcBWIGoYBM5M".into() };
        assert_eq!(detect("https://open.spotify.com/intl-es/playlist/37i9dQZF1DXcBWIGoYBM5M?si=x"), Some(spotify));
        assert!(matches!(detect("spotify:album:4aawyAB9vmqN3uQ7FjRGTy"), Some(Link::Spotify { .. })));
        assert_eq!(
            detect("https://music.apple.com/pe/playlist/hits/pl.f4d106fed2bd41149aaacabb233eb5eb"),
            Some(Link::Apple { country: "pe".into(), kind: "playlist".into(), id: "pl.f4d106fed2bd41149aaacabb233eb5eb".into() })
        );
        assert_eq!(detect("https://www.deezer.com/es/playlist/3155776842"), Some(Link::Deezer { kind: "playlist".into(), id: "3155776842".into() }));
        assert_eq!(detect("https://music.youtube.com/watch?v=abcdefghijk&list=PLabc_1"), Some(Link::YouTubeList("PLabc_1".into())));
        assert_eq!(detect("https://example.com/playlist/1"), None);
    }

    #[test]
    fn only_known_short_hosts_are_followed() {
        assert!(is_short("https://spotify.link/abc"));
        assert!(!is_short("https://example.com/spotify.link"));
        assert!(!is_short("http://127.0.0.1/"));
    }

    #[test]
    fn reads_spotify_pages() {
        let page = r#"<script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":{"name":"Mix","trackList":[{"title":"Uno","subtitle":"Ana,\u00a0Luis","duration":1000},{"subtitle":"x"}]}}}}}}</script>"#;
        let list = parse_spotify(page, "playlist").unwrap();
        assert_eq!((list.name.as_str(), list.tracks.len(), list.partial), ("Mix", 1, false));
        assert_eq!(list.tracks[0].artist, "Ana, Luis");
        assert!(parse_spotify("<html></html>", "playlist").is_none());
    }

    #[test]
    fn reads_apple_pages() {
        let page = r#"<script type="application/json" id="serialized-server-data">{"data":[{"data":{"sections":[{"itemKind":"containerDetailHeaderLockup","items":[{"title":"Hits","trackCount":2}]},{"itemKind":"trackLockup","items":[{"title":"Uno","artistName":"Ana","duration":5000}]}]}}]}</script>"#;
        let list = parse_apple(page, "playlist").unwrap();
        assert_eq!((list.name.as_str(), list.tracks[0].duration_ms, list.partial), ("Hits", Some(5000), true));
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn live_links_read() {
        let innertube = InnerTube::new();
        for url in [
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M",
            "https://music.apple.com/us/playlist/todays-hits/pl.f4d106fed2bd41149aaacabb233eb5eb",
            "https://www.deezer.com/playlist/3155776842",
        ] {
            assert!(fetch(&innertube, url).await.unwrap().tracks.len() >= 20);
        }
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn live_songs_match() {
        let innertube = InnerTube::new();
        let tracks: Vec<ImportTrack> = [
            ("Back In Black", "AC/DC", 255_493),
            ("EARFQUAKE", "Tyler, The Creator", 190_066),
            ("September", "Earth, Wind & Fire", 215_093),
            ("The Sound of Silence", "Simon & Garfunkel", 185_000),
            ("SIN PODERES", "Alvaro Diaz, Young Cister", 0),
            ("Demasiau - Alvar0 Days", "SSAU", 133_894),
        ]
        .map(|(title, artist, ms)| ImportTrack { title: title.into(), artist: artist.into(), duration_ms: Some(ms), ..ImportTrack::default() })
        .to_vec();
        let matched = super::super::matcher::match_all(&innertube, &tracks, |_, _| {}, || false).await;
        assert_eq!(matched.trouble, None);
        for (track, song) in tracks.iter().zip(&matched.songs) {
            let song = song.as_ref().unwrap();
            println!("{} => {} · {} ({:?})", track.label(), song.title, song.artist_names(), song.album.as_ref().map(|a| &a.name));
        }
    }
}
