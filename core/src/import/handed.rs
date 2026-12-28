use super::{ImportList, ImportTrack};
use crate::youtube::models::SongItem;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use regex::Regex;
use std::sync::LazyLock;
use std::time::Duration;

pub const PAGE: &str = "https://vinylmusic.vercel.app/lista/";
pub const SCHEME: &str = "vinyl://lista/";
pub const EXTENSION: &str = "vinyl";
pub const PASTE: &str = "vinyl://lista/pegar";
pub const LONGEST_LINK: usize = 8000;
pub const ONE_MESSAGE: usize = 2000;
const SHORT_HOMES: [&str; 2] = ["https://is.gd/", "https://tinyurl.com/"];
const SHORTENER: &str = "https://is.gd/create.php?format=simple";
const SHORT_TRIES: usize = 2;
const SHORT_WAIT: Duration = Duration::from_secs(5);
const ID: usize = 11;
const LONGEST_NAME: usize = 60;
const COLUMNS: &str = "Type,Playlist name,Track name,Artist name,Album,Duration (ms),Video ID,Thumbnail\r\n";

static PACKED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i:(?:vinylmusic\.vercel\.app|VinylPC-Phone)/lista/?(?:index\.html)?#|vinyl://lista/)1\.([A-Za-z0-9_-]*)\.([A-Za-z0-9_-]+)\.(\d+)").expect("valid pattern"));

#[derive(Clone, Debug, PartialEq)]
pub struct Handed {
    pub name: String,
    pub ids: Vec<String>,
}

pub fn is_song(id: &str) -> bool {
    id.len() == ID && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn asks_to_paste(text: &str) -> bool {
    text.trim().trim_end_matches('/').eq_ignore_ascii_case(PASTE)
}

pub fn is_ours(text: &str) -> bool {
    let text = text.to_lowercase();
    text.contains("vinylmusic.vercel.app/lista") || text.contains("vinylpc-phone/lista") || text.contains(SCHEME)
}

pub fn is_short(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    let bare = text.trim_start_matches("https://").trim_start_matches("http://");
    SHORT_HOMES.iter().any(|home| bare.starts_with(home.trim_start_matches("https://")))
}

fn short_in(answer: &str, home: &str) -> Option<String> {
    let link = answer.trim();
    let code = link.strip_prefix(home)?;
    let plain = !code.is_empty() && code.len() <= 24 && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    plain.then(|| link.to_string())
}

pub async fn shorten(http: &reqwest::Client, link: &str) -> Option<String> {
    for _ in 0..SHORT_TRIES {
        let Ok(answer) = http.get(SHORTENER).query(&[("url", link)]).timeout(SHORT_WAIT).send().await else { continue };
        if !answer.status().is_success() {
            continue;
        }
        if let Some(short) = answer.text().await.ok().and_then(|text| short_in(&text, SHORT_HOMES[0])) {
            return Some(short);
        }
    }
    None
}

pub async fn open_short(link: &str) -> Option<String> {
    let still = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(SHORT_WAIT).build().ok()?;
    let mut next = link.to_string();
    for _ in 0..3 {
        let answer = still.get(&next).send().await.ok()?;
        let target = answer.headers().get("location")?.to_str().ok()?.to_string();
        if is_ours(&target) {
            return Some(target);
        }
        next = target;
    }
    None
}

pub fn link(name: &str, songs: &[SongItem]) -> Option<String> {
    let ids: Vec<&str> = songs.iter().map(|s| s.id.as_str()).filter(|id| is_song(id)).collect();
    if ids.is_empty() {
        return None;
    }
    let name: String = name.trim().chars().take(LONGEST_NAME).collect();
    let link = format!("{PAGE}#1.{}.{}.{}", URL_SAFE_NO_PAD.encode(name), ids.concat(), ids.len());
    (link.len() <= LONGEST_LINK).then_some(link)
}

pub fn read(text: &str) -> Option<Handed> {
    let found = PACKED.captures(text)?;
    let name = String::from_utf8(URL_SAFE_NO_PAD.decode(&found[1]).ok()?).ok()?;
    let count: usize = found[3].parse().ok()?;
    if count.checked_mul(ID) != Some(found[2].len()) {
        return None;
    }
    let ids = found[2].as_bytes().chunks(ID).map(|id| String::from_utf8_lossy(id).into_owned()).collect();
    Some(Handed { name: name.trim().to_string(), ids })
}

pub fn list(name: String, songs: Vec<SongItem>) -> ImportList {
    let tracks = songs
        .into_iter()
        .map(|song| ImportTrack {
            title: song.title.clone(),
            artist: song.artist_names(),
            album: song.album.as_ref().map(|a| a.name.clone()),
            duration_ms: song.duration.map(|d| d * 1000),
            song: Some(song),
            ..ImportTrack::default()
        })
        .collect();
    ImportList { name, tracks, ..ImportList::default() }
}

fn cell(text: &str) -> String {
    if text.contains(['"', ',', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

pub fn file(name: &str, songs: &[SongItem]) -> Option<Vec<u8>> {
    let rows: String = songs
        .iter()
        .filter(|s| is_song(&s.id))
        .map(|s| {
            let album = s.album.as_ref().map_or("", |a| a.name.as_str());
            let length = s.duration.map_or(String::new(), |d| (d * 1000).to_string());
            let cover = if s.thumbnail.starts_with("https://") { s.thumbnail.as_str() } else { "" };
            let cells = ["Playlist", name.trim(), &s.title, &s.artist_names(), album, &length, &s.id, cover].map(cell);
            format!("{}\r\n", cells.join(","))
        })
        .collect();
    (!rows.is_empty()).then(|| format!("\u{feff}{COLUMNS}{rows}").into_bytes())
}

pub fn file_name(name: &str) -> String {
    let plain: String = name.trim().chars().take(LONGEST_NAME).map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let plain = plain.trim().trim_end_matches('.').trim();
    format!("{}.{EXTENSION}", if plain.is_empty() { "Vinyl" } else { plain })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::csv;
    use crate::youtube::models::ArtistRef;

    fn song(id: &str, title: &str) -> SongItem {
        SongItem {
            id: id.into(),
            title: title.into(),
            artists: vec![ArtistRef { name: "Ana, \"la\" Ñusta".into(), id: None }],
            album: None,
            duration: Some(185),
            thumbnail: "https://i.ytimg.com/vi/x/hqdefault.jpg".into(),
            explicit: false,
            music_video_type: None,
            source: None,
        }
    }

    #[test]
    fn a_list_goes_into_a_link_and_back() {
        let songs = [song("dQw4w9WgXcQ", "Uno"), song("file:abc", "Mía"), song("-_aB3456789", "Dos")];
        let made = link("Viaje al sur ñ 🎵", &songs).unwrap();
        let back = read(&format!("Escucha mi lista: {made} ¡dale!")).unwrap();
        assert_eq!(back, Handed { name: "Viaje al sur ñ 🎵".into(), ids: vec!["dQw4w9WgXcQ".into(), "-_aB3456789".into()] });
        assert_eq!(read(&made.replace(&format!("{PAGE}#"), SCHEME)), Some(back));
        assert_eq!(made, format!("{PAGE}#1.VmlhamUgYWwgc3VyIMOxIPCfjrU.dQw4w9WgXcQ-_aB3456789.2"));
    }

    #[test]
    fn links_from_the_old_page_still_open() {
        let made = link("Viaje", &[song("dQw4w9WgXcQ", "Uno")]).unwrap();
        for page in ["https://eduardo2506.github.io/VinylPC-Phone/lista/", "https://eduardo2506.github.io/VinylPC-Phone/lista", "https://vinylmusic.vercel.app/lista"] {
            let other = made.replace(PAGE, page);
            assert!(is_ours(&other));
            assert_eq!(read(&other), read(&made));
        }
        assert!(read(&made).is_some());
    }

    #[test]
    fn a_cut_or_foreign_link_is_not_read() {
        let made = link("A", &[song("dQw4w9WgXcQ", "Uno"), song("abcdefghijk", "Dos")]).unwrap();
        assert_eq!(read(&made[..made.len() - 2]), None);
        assert_eq!(read(&made.replace("abcdefghijk", "abcdefgh")), None);
        assert_eq!(read("https://open.spotify.com/playlist/1"), None);
        assert!(is_ours(&made) && !is_ours("https://open.spotify.com/playlist/1"));
        assert_eq!(link("A", &[song("file:abc", "Mía")]), None);
    }

    #[test]
    fn long_lists_go_in_a_file_that_reads_back_the_same() {
        let songs: Vec<SongItem> = (0..150).map(|i| song(&format!("abcdefgh{i:03}"), &format!("Canción {i}, \"en vivo\""))).collect();
        assert!(link(&"ñ".repeat(20), &songs).unwrap().len() < ONE_MESSAGE);
        let more: Vec<SongItem> = songs.iter().chain(&songs).cloned().collect();
        assert_eq!(read(&link("Larga", &more).unwrap()).unwrap().ids.len(), 300);
        let huge: Vec<SongItem> = more.iter().cycle().take(900).cloned().collect();
        assert_eq!(link("Enorme", &huge), None);
        assert!(asks_to_paste("vinyl://lista/pegar") && asks_to_paste("vinyl://lista/pegar/") && !asks_to_paste(SCHEME));
        for name in ["Larga, muy larga", "Tus me gusta", "Liked songs"] {
            let lists = csv::parse(&file(name, &more).unwrap(), "otro").unwrap();
            assert_eq!((lists.len(), lists[0].name.as_str(), lists[0].liked, lists[0].tracks.len()), (1, name, false, 300));
            assert_eq!(lists[0].tracks[7].song.as_ref().unwrap().id, "abcdefgh007");
            assert_eq!((lists[0].tracks[7].title.as_str(), lists[0].tracks[7].duration_ms), ("Canción 7, \"en vivo\"", Some(185_000)));
        }
    }

    #[test]
    fn only_a_plain_short_link_is_taken() {
        assert_eq!(short_in(" https://tinyurl.com/27ednh6b\n", "https://tinyurl.com/").as_deref(), Some("https://tinyurl.com/27ednh6b"));
        assert_eq!(short_in("Error: Please enter a valid URL", "https://is.gd/"), None);
        assert_eq!(short_in("https://otro.com/abc", "https://is.gd/"), None);
        assert_eq!(short_in("https://is.gd/<b>", "https://is.gd/"), None);
        assert!(is_short("https://tinyurl.com/27ednh6b") && is_short("is.gd/afAiDp") && !is_short("https://otro.com/is.gd/a"));
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name(" AC/DC: lo mejor? "), "AC DC  lo mejor.vinyl");
        assert_eq!(file_name("..."), "Vinyl.vinyl");
    }
}
