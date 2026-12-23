use super::{PlayEvent, TopSongEntry};
use crate::library::LibrarySong;
use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const LEAST_SONGS: usize = 15;
pub const LEAST_ARTISTS: usize = 7;
const MONTH_COUNTS_FROM: i64 = 20 * 60_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YearArtist {
    pub name: String,
    pub id: Option<String>,
    pub plays: usize,
    pub minutes: usize,
    pub cover: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YearAlbum {
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub plays: usize,
    pub first: (u32, u32),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct YearRecap {
    pub year: i32,
    pub plays: usize,
    pub minutes: usize,
    pub songs: usize,
    pub artists: usize,
    pub top_songs: Vec<TopSongEntry>,
    pub top_artists: Vec<YearArtist>,
    pub top_albums: Vec<YearAlbum>,
    pub biggest_day: (u32, u32),
    pub busiest_hour: u32,
    pub streak: Option<(String, u32, u32)>,
}

impl YearRecap {
    pub fn unlocked(&self) -> bool {
        self.songs >= LEAST_SONGS && self.artists >= LEAST_ARTISTS
    }
}

#[derive(Default)]
struct Tally {
    plays: usize,
    leads: usize,
    ms: i64,
    first: i64,
    songs: HashMap<String, usize>,
    names: (String, String),
}

impl Tally {
    fn add(&mut self, song: &str, ms: i64, at: i64) {
        self.first = if self.plays == 0 { at } else { self.first.min(at) };
        self.plays += 1;
        self.ms += ms;
        *self.songs.entry(song.to_string()).or_default() += 1;
    }

    fn best_song(&self) -> Option<&String> {
        self.songs.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|s| s.0)
    }
}

fn ranked(tallies: HashMap<String, Tally>) -> Vec<(String, Tally)> {
    let mut all: Vec<(String, Tally)> = tallies.into_iter().collect();
    all.sort_by(|a, b| b.1.plays.cmp(&a.1.plays).then(b.1.leads.cmp(&a.1.leads)).then(b.1.ms.cmp(&a.1.ms)).then(a.0.cmp(&b.0)));
    all
}

fn when(ms: i64) -> Option<DateTime<Local>> {
    Local.timestamp_millis_opt(ms).single()
}

fn longest_streak(months: &[HashMap<String, i64>; 12]) -> Option<(String, u32, u32)> {
    let leaders: Vec<Option<&String>> =
        months.iter().map(|m| m.iter().filter(|(_, ms)| **ms >= MONTH_COUNTS_FROM).max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|m| m.0)).collect();
    let mut best: Option<(String, u32, u32)> = None;
    let mut from = 0;
    while from < 12 {
        let mut to = from;
        while to + 1 < 12 && leaders[from].is_some() && leaders[to + 1] == leaders[from] {
            to += 1;
        }
        let longest = best.as_ref().map_or(2, |b| b.2 - b.1 + 1);
        if let Some(name) = leaders[from].filter(|_| to - from + 1 >= longest as usize) {
            best = Some((name.clone(), from as u32 + 1, to as u32 + 1));
        }
        from = to + 1;
    }
    best
}

pub fn year_recap(year: i32, events: &[PlayEvent], songs: &HashMap<String, LibrarySong>) -> Option<YearRecap> {
    let (mut by_song, mut by_artist, mut by_album) = (HashMap::<String, Tally>::new(), HashMap::<String, Tally>::new(), HashMap::<String, Tally>::new());
    let mut ids: HashMap<String, String> = HashMap::new();
    let mut days: BTreeMap<(u32, u32), i64> = BTreeMap::new();
    let mut hours = [0i64; 24];
    let mut months: [HashMap<String, i64>; 12] = Default::default();
    let (mut plays, mut total) = (0, 0);
    for event in events {
        let (Some(song), Some(at)) = (songs.get(&event.song_id), when(event.played_at)) else { continue };
        if at.year() != year {
            continue;
        }
        let item = &song.item;
        let ms = if event.play_time > 0 { event.play_time } else { item.duration.unwrap_or(200).max(0) * 1000 };
        plays += 1;
        total += ms;
        *days.entry((at.month(), at.day())).or_default() += ms;
        hours[at.hour() as usize] += ms;
        by_song.entry(event.song_id.clone()).or_default().add(&event.song_id, ms, event.played_at);
        let mut met = HashSet::new();
        for artist in &item.artists {
            let name = artist.name.trim();
            let key = name.to_lowercase();
            if key.is_empty() || !met.insert(key.clone()) {
                continue;
            }
            if let Some(id) = artist.id.as_ref().filter(|id| !id.is_empty()) {
                ids.entry(key.clone()).or_insert_with(|| id.clone());
            }
            *months[at.month0() as usize].entry(key.clone()).or_default() += ms + i64::from(met.len() == 1);
            let tally = by_artist.entry(key).or_default();
            tally.names.0 = name.to_string();
            tally.leads += usize::from(met.len() == 1);
            tally.add(&event.song_id, ms, event.played_at);
        }
        if let Some(album) = item.album.as_ref().filter(|a| !a.name.trim().is_empty()) {
            let key = format!("{}|{}", album.id, album.name);
            let tally = by_album.entry(key).or_default();
            tally.names = (album.name.clone(), item.artists.first().map(|a| a.name.clone()).unwrap_or_default());
            tally.add(&event.song_id, ms, event.played_at);
        }
    }
    if plays == 0 {
        return None;
    }
    let cover = |tally: &Tally| tally.best_song().and_then(|id| songs.get(id)).map(|s| s.item.thumbnail.clone()).unwrap_or_default();
    let streak = longest_streak(&months).map(|(key, from, to)| (by_artist.get(&key).map_or(key, |t| t.names.0.clone()), from, to));
    let (song_count, artist_count) = (by_song.len(), by_artist.len());
    let top_songs = ranked(by_song).into_iter().filter_map(|(id, t)| Some(TopSongEntry { song: songs.get(&id)?.item.clone(), plays: t.plays })).take(30).collect();
    let artist = |(key, t): (String, Tally)| YearArtist { cover: cover(&t), id: ids.get(&key).cloned(), name: t.names.0, plays: t.plays, minutes: (t.ms / 60_000) as usize };
    let top_artists = ranked(by_artist).into_iter().take(14).map(artist).collect();
    let album = |(_, t): (String, Tally)| YearAlbum {
        cover: cover(&t),
        first: when(t.first).map_or((1, 1), |d| (d.month(), d.day())),
        title: t.names.0,
        artist: t.names.1,
        plays: t.plays,
    };
    let top_albums = ranked(by_album).into_iter().take(12).map(album).collect();
    Some(YearRecap {
        year,
        plays,
        minutes: (total / 60_000) as usize,
        songs: song_count,
        artists: artist_count,
        top_songs,
        top_artists,
        top_albums,
        biggest_day: days.iter().max_by_key(|d| *d.1).map_or((1, 1), |d| *d.0),
        busiest_hour: (0..24).max_by_key(|h| hours[*h]).unwrap_or(0) as u32,
        streak,
    })
}

pub fn latest(events: &[PlayEvent], songs: &HashMap<String, LibrarySong>) -> Option<YearRecap> {
    let year = Local::now().year();
    [year, year - 1].into_iter().filter_map(|y| year_recap(y, events, songs)).find(YearRecap::unlocked)
}

pub fn unlocked_year(events: &[PlayEvent], songs: &HashMap<String, LibrarySong>) -> Option<i32> {
    let now = Local::now().year();
    [now, now - 1].into_iter().find(|year| {
        let mut heard = HashSet::new();
        for event in events {
            if !heard.contains(event.song_id.as_str()) && songs.contains_key(&event.song_id) && when(event.played_at).is_some_and(|d| d.year() == *year) {
                heard.insert(event.song_id.as_str());
            }
        }
        let artists: HashSet<String> = heard.iter().filter_map(|id| songs.get(*id)).flat_map(|s| s.item.artists.iter().map(|a| a.name.trim().to_lowercase())).collect();
        heard.len() >= LEAST_SONGS && artists.len() >= LEAST_ARTISTS
    })
}

pub fn in_season() -> bool {
    let now = Local::now();
    now.month() == 12 || (now.month() == 1 && now.day() <= 6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn song(id: &str, artist: &str, album: &str) -> (String, LibrarySong) {
        let song = json!({
            "id": id, "likedAt": null, "lastPlayedAt": null, "playCount": 0,
            "item": { "id": id, "title": id, "artists": [{ "name": artist, "id": format!("UC{artist}") }], "album": { "name": album, "id": album }, "duration": 180, "thumbnail": format!("cover-{id}"), "explicit": false }
        });
        (id.to_string(), serde_json::from_value(song).unwrap())
    }

    fn at(month: u32, day: u32, hour: u32) -> i64 {
        Local.with_ymd_and_hms(2025, month, day, hour, 0, 0).unwrap().timestamp_millis()
    }

    fn play(id: &str, when: i64, minutes: i64) -> PlayEvent {
        PlayEvent { song_id: id.into(), played_at: when, play_time: minutes * 60_000 }
    }

    #[test]
    fn a_year_is_counted_ranked_and_kept_apart() {
        let songs: HashMap<_, _> = [song("a", "Ana", "One"), song("b", "ana", "One"), song("c", "Beto", "Two")].into_iter().collect();
        let mut events = vec![play("a", at(3, 5, 22), 30), play("a", at(4, 1, 22), 30), play("b", at(4, 2, 22), 25), play("c", at(7, 9, 9), 90)];
        events.push(PlayEvent { played_at: at(3, 5, 22) - 400 * 86_400_000, ..play("c", 0, 500) });
        events.push(PlayEvent { play_time: 0, ..play("c", at(8, 1, 9), 0) });
        events.push(play("gone", at(8, 1, 9), 10));
        let y = year_recap(2025, &events, &songs).unwrap();
        assert_eq!((y.plays, y.minutes, y.songs, y.artists), (5, 178, 3, 2));
        assert_eq!((y.top_songs[0].song.id.as_str(), y.top_songs[0].plays), ("c", 2));
        assert_eq!((y.top_artists[0].plays, y.top_artists[0].minutes, y.top_artists[0].cover.as_str()), (3, 85, "cover-a"));
        assert_eq!((y.top_albums[0].title.as_str(), y.top_albums[0].plays, y.top_albums[0].first), ("One", 3, (3, 5)));
        assert_eq!((y.biggest_day, y.busiest_hour), ((7, 9), 9));
        assert!(!y.unlocked() && year_recap(2019, &events, &songs).is_none());
    }

    #[test]
    fn the_longest_run_on_top_wins() {
        let mut months: [HashMap<String, i64>; 12] = Default::default();
        for (m, name, minutes) in [(0, "x", 30), (1, "x", 40), (3, "y", 50), (4, "y", 50), (5, "y", 21), (6, "y", 5), (8, "z", 90)] {
            months[m].insert(name.into(), minutes * 60_000);
        }
        assert_eq!(longest_streak(&months), Some(("y".into(), 4, 6)));
        assert_eq!(longest_streak(&Default::default()), None);
    }
}
