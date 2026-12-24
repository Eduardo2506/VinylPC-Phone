use super::ImportTrack;
use crate::youtube::innertube::InnerTube;
use crate::youtube::models::{SongItem, YTItem};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::time::Duration;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

const SONG_ACCEPT: f64 = 0.62;
const VIDEO_ACCEPT: f64 = 0.7;
const FALLBACK_ACCEPT: f64 = 0.5;
const MIN_TITLE: f64 = 0.45;
const CLOSE_SECONDS: f64 = 3.0;
const VERSION_PENALTY: f64 = 0.3;
const MIN_ARTIST: f64 = 0.6;
const SAME_SECONDS: f64 = 1.5;
pub(super) const PACE: Duration = Duration::from_millis(900);
const STOPPED: &str = "Couldn't reach YouTube Music, so the import was paused. Check your connection and continue.";
const LIMITED: &str = "YouTube Music asked for a break, so the import was paused. Wait at least 30 minutes before continuing.";

const VERSION_WORDS: &[&str] = &[
    "remix", "live", "instrumental", "inst", "acoustic", "karaoke", "cover", "sped up", "slowed", "nightcore", "reverb", "8d", "stage",
    "dance practice", "practice", "performance", "fancam", "concert", "rehearsal", "reaction", "1 hour", "hour", "loop", "extended",
    "japanese", "korean", "english", "chinese", "backing track", "in the style of", "tribute", "made famous",
];
const LIVE_ALBUM_WORDS: &[&str] = &["live", "tour", "concert", "unplugged", "session", "sessions"];

static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[(\[][^)\]]*\b(feat|ft|with|remaster|remastered|version|edit|mono|stereo|deluxe|explicit|clean|bonus|from|official|audio|video|lyrics?|visuali[sz]er|hd|hq|4k)\b[^)\]]*[)\]]").expect("valid pattern")
});
static DASH_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s[-–—]\s.*(remaster|version|edit|mono|stereo|mix\b|from |live at|bonus).*$").expect("valid pattern"));
static FEAT_TAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s(feat\.?|ft\.?|featuring)\s.*$").expect("valid pattern"));
static ARTIST_SPLIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*(,|&|;|\s/\s|\sx\s|\sand\s|\sfeat\.?\s|\sft\.?\s|\sfeaturing\s|\swith\s)\s*").expect("valid pattern"));

fn split_artists(artist: &str) -> Vec<String> {
    ARTIST_SPLIT.split(&artist.replace('\u{a0}', " ")).map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect()
}

fn artist_names(parts: Vec<String>, whole: &str) -> Vec<String> {
    let mut names: Vec<String> = parts.iter().map(String::as_str).chain([whole]).map(normalize).filter(|a| !a.is_empty()).collect();
    names.sort();
    names.dedup();
    names
}

fn main_artist(artist: &str) -> String {
    let artist = artist.replace('\u{a0}', " ");
    let first = artist.split([',', ';']).next().unwrap_or_default().trim();
    FEAT_TAIL.replace(first, "").trim().to_string()
}

fn other_alphabet(a: &[String], b: &[String]) -> bool {
    let latin = |names: &[String]| names.iter().any(|n| n.chars().any(|c| c.is_ascii_alphabetic()));
    latin(a) != latin(b)
}

fn clean_title(title: &str) -> String {
    let cleaned = NOISE.replace_all(title, " ");
    let cleaned = DASH_SUFFIX.replace(&cleaned, "");
    let cleaned = FEAT_TAIL.replace(&cleaned, "").split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        title.to_string()
    } else {
        cleaned
    }
}

pub(crate) fn normalize(text: &str) -> String {
    let folded: String = text.to_lowercase().nfkd().filter(|c| !is_combining_mark(*c)).map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn similarity(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let (words_a, words_b): (HashSet<&str>, HashSet<&str>) = (a.split(' ').collect(), b.split(' ').collect());
    let shared = words_a.intersection(&words_b).count() as f64;
    let overlap = shared / (words_a.len() + words_b.len()) as f64;
    let overlap = overlap / (1.0 - overlap);
    let (joined_a, joined_b) = (a.replace(' ', ""), b.replace(' ', ""));
    let (chars_a, chars_b): (Vec<char>, Vec<char>) = (joined_a.chars().collect(), joined_b.chars().collect());
    let edit = 1.0 - distance(&chars_a, &chars_b) as f64 / chars_a.len().max(chars_b.len()) as f64;
    let contained = chars_a.len() >= 3 && chars_b.len() >= 3 && (joined_a.contains(&joined_b) || joined_b.contains(&joined_a));
    overlap.max(edit).max(if contained { 0.8 } else { 0.0 })
}

fn distance(a: &[char], b: &[char]) -> usize {
    if a.len() > 200 || b.len() > 200 {
        return a.len().max(b.len());
    }
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut current = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            current.push((current[j] + 1).min(previous[j + 1] + 1).min(previous[j] + usize::from(x != y)));
        }
        previous = current;
    }
    previous[b.len()]
}

fn has_word(padded: &str, word: &str) -> bool {
    padded.contains(&format!(" {word} "))
}

fn duration_score(source_ms: Option<i64>, seconds: Option<i64>) -> f64 {
    let (Some(source), Some(seconds)) = (source_ms.filter(|d| *d > 0), seconds.filter(|d| *d > 0)) else { return 0.5 };
    match (source as f64 / 1000.0 - seconds as f64).abs() {
        d if d <= CLOSE_SECONDS => 1.0,
        d if d <= 8.0 => 0.6,
        d if d <= 20.0 => 0.1,
        d if d <= 60.0 => -0.3,
        _ => -1.0,
    }
}

fn album_score(source: Option<&str>, found: Option<&str>) -> f64 {
    let Some(found) = found.map(normalize).filter(|a| !a.is_empty()) else { return 0.0 };
    let source = normalize(source.unwrap_or_default());
    let (found_words, source_words) = (format!(" {found} "), format!(" {source} "));
    if LIVE_ALBUM_WORDS.iter().any(|w| has_word(&found_words, w) && !has_word(&source_words, w)) {
        return -VERSION_PENALTY;
    }
    if similarity(&source, &found) >= 0.8 {
        0.05
    } else {
        0.0
    }
}

fn upload_score(song: &SongItem) -> f64 {
    match song.music_video_type.as_deref() {
        Some("MUSIC_VIDEO_TYPE_ATV") => 0.05,
        Some("MUSIC_VIDEO_TYPE_UGC") => -0.08,
        None if song.album.is_some() => 0.05,
        _ => 0.0,
    }
}

fn score(track: &ImportTrack, song: &SongItem) -> f64 {
    let wanted = normalize(&clean_title(&track.title));
    let found = normalize(&clean_title(&song.title));
    let mut title = similarity(&wanted, &found);
    let wanted_artists = artist_names(split_artists(&track.artist), &track.artist);
    let found_artists = artist_names(song.artists.iter().map(|a| a.name.clone()).collect(), &song.artist_names());
    let mut artist = if wanted_artists.is_empty() {
        0.5
    } else {
        wanted_artists.iter().flat_map(|w| found_artists.iter().map(move |f| similarity(w, f))).fold(0.0, f64::max)
    };
    if artist < 0.6 && wanted_artists.iter().any(|a| has_word(&format!(" {found} "), a)) {
        artist = 0.8;
        let bare = wanted_artists.iter().fold(format!(" {found} "), |text, a| text.replace(&format!(" {a} "), " "));
        title = title.max(similarity(&wanted, &bare.split_whitespace().collect::<Vec<_>>().join(" ")));
    }
    if title < MIN_TITLE {
        return 0.0;
    }
    let same_recording = title >= 0.95 && other_alphabet(&wanted_artists, &found_artists) && gap(track, song).is_some_and(|g| g <= SAME_SECONDS);
    if !wanted_artists.is_empty() && !found_artists.is_empty() && artist < MIN_ARTIST && !same_recording {
        return 0.0;
    }
    let raw_wanted = format!(" {} {} ", normalize(&track.title), wanted_artists.join(" "));
    let raw_found = format!(" {} {} ", normalize(&song.title), found_artists.join(" "));
    let versions = VERSION_WORDS.iter().filter(|w| has_word(&raw_wanted, w) != has_word(&raw_found, w)).count() as f64;
    title * 0.5 + artist * 0.25 + duration_score(track.duration_ms, song.duration) * 0.25
        + album_score(track.album.as_deref(), song.album.as_ref().map(|a| a.name.as_str()))
        + upload_score(song)
        - versions * VERSION_PENALTY
}

fn gap(track: &ImportTrack, song: &SongItem) -> Option<f64> {
    let ms = track.duration_ms.filter(|d| *d > 0)?;
    Some((ms as f64 / 1000.0 - song.duration? as f64).abs())
}

fn pick(track: &ImportTrack, songs: &[SongItem], accept: f64) -> Option<SongItem> {
    let best = |only_close: bool| {
        songs
            .iter()
            .filter(|s| !only_close || gap(track, s).is_some_and(|g| g <= CLOSE_SECONDS))
            .map(|s| (s, score(track, s)))
            .filter(|(_, points)| *points >= accept)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(s, _)| s.clone())
    };
    best(true).or_else(|| best(false))
}

fn is_limit(trouble: &str) -> bool {
    ["403", "429"].iter().any(|code| trouble.contains(&format!("({code})")))
}

async fn search(innertube: &InnerTube, query: &str, filter: &str, pace: Duration) -> Result<Vec<SongItem>, String> {
    let mut trouble = String::new();
    for attempt in 0..3u64 {
        tokio::time::sleep(pace).await;
        match innertube.search(query, filter).await {
            Ok(result) => {
                let songs = result.items.into_iter().filter_map(|item| match item {
                    YTItem::Song(song) => Some(song),
                    _ => None,
                });
                return Ok(songs.take(10).collect());
            }
            Err(e) if is_limit(&e) => return Err(e),
            Err(e) => trouble = e,
        }
        tokio::time::sleep(Duration::from_secs(2 * attempt)).await;
    }
    Err(trouble)
}

fn artist_in_title(track: &ImportTrack) -> Option<ImportTrack> {
    let (title, artist) = track.title.split_once(" - ")?;
    let (title, artist) = (title.trim(), artist.trim());
    if title.is_empty() || artist.is_empty() || clean_title(&track.title) != track.title.trim() {
        return None;
    }
    Some(ImportTrack { title: title.to_string(), artist: artist.to_string(), album: None, ..track.clone() })
}

pub(super) async fn find(innertube: &InnerTube, track: &ImportTrack, pace: Duration) -> Result<Option<SongItem>, String> {
    if let Some(song) = find_as_written(innertube, track, pace).await? {
        return Ok(Some(song));
    }
    let Some(other) = artist_in_title(track) else { return Ok(None) };
    let found = find_as_written(innertube, &other, pace).await?;
    Ok(found.filter(|song| gap(track, song).is_some_and(|g| g <= CLOSE_SECONDS)))
}

async fn find_as_written(innertube: &InnerTube, track: &ImportTrack, pace: Duration) -> Result<Option<SongItem>, String> {
    let first_artist = main_artist(&track.artist);
    let query = format!("{} {first_artist}", clean_title(&track.title)).trim().to_string();
    let mut songs = search(innertube, &query, "songs", pace).await?;
    if let Some(song) = pick(track, &songs, SONG_ACCEPT) {
        return Ok(Some(song));
    }
    if let Some(isrc) = track.isrc.as_deref().filter(|i| i.len() >= 10) {
        let by_code = search(innertube, isrc, "songs", pace).await?;
        if let Some(song) = pick(track, &by_code, FALLBACK_ACCEPT) {
            return Ok(Some(song));
        }
    }
    let raw = format!("{} {first_artist}", track.title).trim().to_string();
    let other = if !raw.eq_ignore_ascii_case(&query) {
        Some(raw)
    } else {
        track.album.as_deref().filter(|a| !a.eq_ignore_ascii_case(&track.title)).map(|album| format!("{} {album}", clean_title(&track.title)))
    };
    if let Some(other) = other {
        let more = search(innertube, &other, "songs", pace).await?;
        if let Some(song) = pick(track, &more, SONG_ACCEPT) {
            return Ok(Some(song));
        }
        songs.extend(more);
    }
    let videos = search(innertube, &query, "videos", pace).await?;
    Ok(pick(track, &videos, VIDEO_ACCEPT).or_else(|| pick(track, &songs, FALLBACK_ACCEPT)))
}

pub async fn one(innertube: &InnerTube, track: &ImportTrack) -> Result<Option<SongItem>, String> {
    find(innertube, track, Duration::ZERO).await
}

pub struct Matched {
    pub songs: Vec<Option<SongItem>>,
    pub trouble: Option<String>,
}

pub async fn match_all(innertube: &InnerTube, tracks: &[ImportTrack], progress: impl Fn(usize, usize), cancelled: impl Fn() -> bool) -> Matched {
    let mut known: HashMap<String, Option<SongItem>> = HashMap::new();
    let mut songs: Vec<Option<SongItem>> = Vec::with_capacity(tracks.len());
    let mut found = 0;
    for track in tracks {
        if cancelled() {
            break;
        }
        let key = format!("{}|{}|{:?}", normalize(&track.title), normalize(&track.artist), track.duration_ms.map(|d| d / 5000));
        let song = match (&track.song, known.get(&key)) {
            (Some(song), _) => Some(song.clone()),
            (None, Some(answer)) => answer.clone(),
            (None, None) => match find(innertube, track, PACE).await {
                Ok(answer) => {
                    known.insert(key, answer.clone());
                    answer
                }
                Err(trouble) => {
                    let message = if is_limit(&trouble) { LIMITED } else { STOPPED };
                    return Matched { songs, trouble: Some(message.into()) };
                }
            },
        };
        found += usize::from(song.is_some());
        songs.push(song);
        progress(songs.len(), found);
    }
    Matched { songs, trouble: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::models::ArtistRef;

    fn song(id: &str, title: &str, artist: &str, seconds: i64) -> SongItem {
        SongItem {
            id: id.into(),
            title: title.into(),
            artists: vec![ArtistRef { name: artist.into(), id: None }],
            album: None,
            duration: Some(seconds),
            thumbnail: String::new(),
            explicit: false,
            music_video_type: Some("MUSIC_VIDEO_TYPE_ATV".into()),
            source: None,
        }
    }

    fn track(title: &str, artist: &str, seconds: i64) -> ImportTrack {
        ImportTrack { title: title.into(), artist: artist.into(), duration_ms: Some(seconds * 1000), ..ImportTrack::default() }
    }

    #[test]
    fn prefers_the_studio_take() {
        let options = [song("live", "Hello (Live)", "Adele", 330), song("remix", "Hello (Remix)", "Adele", 296), song("ok", "Hello", "Adele", 296)];
        assert_eq!(pick(&track("Hello", "Adele", 295), &options, SONG_ACCEPT).unwrap().id, "ok");
    }

    #[test]
    fn refuses_other_artists_and_other_songs() {
        assert!(pick(&track("Hello", "Adele", 295), &[song("x", "Hello", "Lionel Richie", 250)], SONG_ACCEPT).is_none());
        assert!(pick(&track("Hello", "Adele", 295), &[song("x", "Skyfall", "Adele", 295)], FALLBACK_ACCEPT).is_none());
        let covers = [song("x", "Christmas Wrapping", "The Hit Crew", 322)];
        assert!(pick(&track("Christmas Wrapping", "The Waitresses", 325), &covers, FALLBACK_ACCEPT).is_none());
        let karaoke = [song("x", "Little Saint Nick (In The Style Of The Beach Boys) [Professional Backing Track]", "Avid Professional Karaoke", 119)];
        assert!(pick(&track("Little Saint Nick", "The Beach Boys", 120), &karaoke, FALLBACK_ACCEPT).is_none());
    }

    #[test]
    fn knows_when_youtube_asks_for_a_break() {
        assert!(is_limit("YouTube answered with an error (403)."));
        assert!(is_limit("YouTube answered with an error (429)."));
        assert!(!is_limit("Network error: timed out"));
    }

    #[test]
    fn keeps_names_with_separators_whole() {
        let original = song("ok", "Back In Black", "AC/DC", 256);
        let tribute = song("x", "Back in Black", "Aussie Rock All Stars", 254);
        assert_eq!(pick(&track("Back In Black", "AC/DC", 255), &[tribute.clone(), original], SONG_ACCEPT).unwrap().id, "ok");
        assert!(pick(&track("Back In Black", "AC/DC", 255), &[tribute], FALLBACK_ACCEPT).is_none());
        for name in ["Tyler, The Creator", "Earth, Wind & Fire", "Simon & Garfunkel"] {
            assert!(pick(&track("Uno", name, 200), &[song("ok", "Uno", name, 200)], SONG_ACCEPT).is_some(), "{name}");
        }
        assert!(pick(&track("Lemon", "Kenshi Yonezu", 255), &[song("ok", "Lemon", "米津玄師", 256)], FALLBACK_ACCEPT).is_some());
    }

    #[test]
    fn reads_the_artist_out_of_the_title() {
        let other = artist_in_title(&track("Demasiau - Alvar0 Days", "SSAU", 134)).unwrap();
        assert_eq!((other.title.as_str(), other.artist.as_str()), ("Demasiau", "Alvar0 Days"));
        let official = song("ok", "Álvaro Díaz x Sousa - DEMASIAU [Official Audio]", "Alvaro Diaz", 134);
        assert!(pick(&other, &[official], VIDEO_ACCEPT).is_some());
        assert!(artist_in_title(&track("Song - Remastered 2011 version", "Ana", 200)).is_none());
        assert!(artist_in_title(&track("Song", "Ana", 200)).is_none());
    }

    #[test]
    fn ignores_accents_and_extra_words() {
        let options = [song("ok", "Corazon Partio", "Alejandro Sanz", 345)];
        assert!(pick(&track("Corazón Partío - Remastered 2006 version", "Alejandro Sanz", 346), &options, SONG_ACCEPT).is_some());
        assert_eq!(clean_title("Song (feat. Luis) [Official Video]"), "Song");
        assert_eq!(split_artists("Ana, Luis & Eva"), ["Ana", "Luis", "Eva"]);
    }
}
