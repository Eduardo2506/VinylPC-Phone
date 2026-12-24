use super::{LibrarySong, PlayEvent};
use crate::youtube::models::SongItem;
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, TimeZone, Timelike};
use std::collections::{BTreeMap, HashMap, HashSet};

const TOP: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Period {
    pub year: i32,
    pub month: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    pub ms: i64,
    pub plays: usize,
}

#[derive(Clone, Debug)]
pub struct Stats {
    pub period: Period,
    pub total_ms: i64,
    pub plays: usize,
    pub songs: usize,
    pub artists: usize,
    pub top_songs: Vec<(SongItem, Heard)>,
    pub top_artists: Vec<(String, String, Heard)>,
    pub weekdays: [i64; 7],
    pub hours: [i64; 24],
    pub buckets: Vec<i64>,
    pub active_days: usize,
    pub streak: usize,
    pub biggest_day: Option<(u32, u32)>,
    pub before_ms: i64,
    pub first: Option<Period>,
}

impl Period {
    pub fn now() -> Self {
        let today = Local::now().date_naive();
        Self { year: today.year(), month: Some(today.month()) }
    }

    fn start(&self) -> NaiveDate {
        NaiveDate::from_ymd_opt(self.year, self.month.unwrap_or(1), 1).unwrap_or_default()
    }

    pub fn next(&self) -> Self {
        match self.month {
            None => Self { year: self.year + 1, month: None },
            Some(12) => Self { year: self.year + 1, month: Some(1) },
            Some(month) => Self { year: self.year, month: Some(month + 1) },
        }
    }

    pub fn previous(&self) -> Self {
        match self.month {
            None => Self { year: self.year - 1, month: None },
            Some(1) => Self { year: self.year - 1, month: Some(12) },
            Some(month) => Self { year: self.year, month: Some(month - 1) },
        }
    }

    pub fn is_after(&self, other: &Self) -> bool {
        self.start() > other.start()
    }

    fn holds(&self, day: NaiveDate) -> bool {
        day >= self.start() && day < self.next().start()
    }
}

fn when(ms: i64) -> Option<DateTime<Local>> {
    Local.timestamp_millis_opt(ms).single()
}

pub(super) fn heard_ms(event: &PlayEvent, songs: &HashMap<String, LibrarySong>) -> i64 {
    if event.play_time > 0 { event.play_time } else { songs.get(&event.song_id).and_then(|s| s.item.duration).unwrap_or(200).max(0) * 1000 }
}

fn longest_run(days: impl Iterator<Item = NaiveDate>) -> usize {
    let (mut best, mut run, mut last) = (0, 0, None::<NaiveDate>);
    for day in days {
        run = if last.and_then(|d| d.checked_add_days(Days::new(1))) == Some(day) { run + 1 } else { 1 };
        best = best.max(run);
        last = Some(day);
    }
    best
}

fn best_first(a: &Heard, b: &Heard) -> std::cmp::Ordering {
    b.plays.cmp(&a.plays).then(b.ms.cmp(&a.ms))
}

pub fn stats(period: Period, events: &[PlayEvent], songs: &HashMap<String, LibrarySong>, today: NaiveDate) -> Stats {
    let slots = if period.month.is_some() { (period.next().start() - period.start()).num_days() as usize } else { 12 };
    let mut out = Stats {
        period,
        total_ms: 0,
        plays: 0,
        songs: 0,
        artists: 0,
        top_songs: Vec::new(),
        top_artists: Vec::new(),
        weekdays: [0; 7],
        hours: [0; 24],
        buckets: vec![0; slots],
        active_days: 0,
        streak: 0,
        biggest_day: None,
        before_ms: 0,
        first: events.iter().filter_map(|e| when(e.played_at)).min().map(|at| Period { year: at.year(), month: Some(at.month()) }),
    };
    let before = period.previous();
    let elapsed = if period.holds(today) { (today - period.start()).num_days() + 1 } else { i64::MAX };
    let mut by_song: HashMap<&str, Heard> = HashMap::new();
    let mut by_artist: HashMap<String, (String, String, Heard, usize)> = HashMap::new();
    let mut days: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    for event in events {
        let (Some(at), Some(song)) = (when(event.played_at), songs.get(&event.song_id)) else { continue };
        let day = at.date_naive();
        let ms = heard_ms(event, songs);
        if before.holds(day) && (day - before.start()).num_days() < elapsed {
            out.before_ms += ms;
        }
        if !period.holds(day) {
            continue;
        }
        out.total_ms += ms;
        out.plays += 1;
        out.weekdays[at.weekday().num_days_from_monday() as usize] += ms;
        out.hours[at.hour() as usize] += ms;
        out.buckets[if period.month.is_some() { at.day0() } else { at.month0() } as usize] += ms;
        *days.entry(day).or_default() += ms;
        let heard = by_song.entry(event.song_id.as_str()).or_default();
        heard.ms += ms;
        heard.plays += 1;
        let mut met = HashSet::new();
        for name in song.item.artists.iter().map(|a| a.name.trim()).filter(|n| !n.is_empty()) {
            if !met.insert(name.to_lowercase()) {
                continue;
            }
            let entry = by_artist.entry(name.to_lowercase()).or_insert_with(|| (name.to_string(), String::new(), Heard::default(), 0));
            entry.2.ms += ms;
            entry.2.plays += 1;
        }
    }
    out.songs = by_song.len();
    out.artists = by_artist.len();
    out.active_days = days.len();
    out.streak = longest_run(days.keys().copied());
    out.biggest_day = days.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|(day, _)| (day.month(), day.day()));

    let mut ranked: Vec<(&str, Heard)> = by_song.into_iter().collect();
    ranked.sort_by(|a, b| best_first(&a.1, &b.1).then(a.0.cmp(b.0)));
    for (id, _) in &ranked {
        let item = &songs[*id].item;
        for artist in &item.artists {
            if let Some(entry) = by_artist.get_mut(&artist.name.trim().to_lowercase()).filter(|e| e.1.is_empty()) {
                entry.1 = item.thumbnail.clone();
            }
        }
    }
    out.top_songs = ranked.into_iter().take(TOP).map(|(id, heard)| (songs[id].item.clone(), heard)).collect();
    let mut artists: Vec<(String, String, Heard)> = by_artist.into_values().map(|(name, cover, heard, _)| (name, cover, heard)).collect();
    artists.sort_by(|a, b| b.2.ms.cmp(&a.2.ms).then(a.0.cmp(&b.0)));
    artists.truncate(TOP);
    out.top_artists = artists;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::models::ArtistRef;

    fn at(month: u32, day: u32, hour: u32) -> i64 {
        Local.with_ymd_and_hms(2026, month, day, hour, 0, 0).unwrap().timestamp_millis()
    }

    fn song(id: &str, artist: &str) -> (String, LibrarySong) {
        let item = SongItem { id: id.into(), title: id.into(), artists: vec![ArtistRef { name: artist.into(), id: None }], album: None, duration: Some(180), thumbnail: format!("https://{id}"), explicit: false, music_video_type: None, source: None };
        (id.to_string(), LibrarySong { id: id.into(), item, liked_at: None, last_played_at: None, play_count: 0, listened_ms: 0 })
    }

    fn play(id: &str, played_at: i64, play_time: i64) -> PlayEvent {
        PlayEvent { song_id: id.into(), played_at, play_time }
    }

    #[test]
    fn a_month_adds_up_the_way_the_phone_does() {
        let songs: HashMap<_, _> = [song("a", "Adele"), song("b", "Beck"), song("c", " adele")].into_iter().collect();
        let events = [
            play("a", at(11, 3, 9), 50_000),
            play("a", at(11, 28, 9), 70_000),
            play("a", at(12, 1, 10), 60_000),
            play("a", at(12, 2, 10), 60_000),
            play("b", at(12, 2, 22), 200_000),
            play("c", at(12, 4, 22), 0),
            play("gone", at(12, 4, 22), 9),
        ];
        let december = Period { year: 2026, month: Some(12) };
        let out = stats(december, &events, &songs, NaiveDate::from_ymd_opt(2026, 12, 5).unwrap());
        assert_eq!((out.total_ms, out.plays, out.songs, out.artists), (500_000, 4, 3, 2));
        assert_eq!(out.top_songs.iter().map(|s| s.0.id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!((out.top_artists[0].0.to_lowercase(), out.top_artists[0].1.as_str(), out.top_artists[0].2.ms), ("adele".into(), "https://a", 300_000));
        assert_eq!((out.hours[10], out.hours[22], out.buckets.len(), out.buckets[1]), (120_000, 380_000, 31, 260_000));
        assert_eq!((out.active_days, out.streak, out.biggest_day), (3, 2, Some((12, 2))));
        assert_eq!((out.before_ms, out.first), (50_000, Some(Period { year: 2026, month: Some(11) })));
        let year = stats(Period { year: 2026, month: None }, &events, &songs, NaiveDate::from_ymd_opt(2026, 12, 5).unwrap());
        assert_eq!((year.total_ms, year.buckets[10], year.buckets.len()), (620_000, 120_000, 12));
    }

    #[test]
    fn months_step_over_the_new_year() {
        let january = Period { year: 2027, month: Some(1) };
        assert_eq!(january.previous(), Period { year: 2026, month: Some(12) });
        assert_eq!(january.previous().next(), january);
        assert!(january.is_after(&january.previous()));
    }
}
