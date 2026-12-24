use super::{matcher, ImportTrack};
use crate::youtube::innertube::InnerTube;
use crate::youtube::models::{AlbumRef, ArtistRef, SongItem};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const PREFIX: &str = "import:";
const FILE: &str = "ImportLinks.json";
const PATIENCE: Duration = Duration::from_secs(8);
const SECOND_TRY: Duration = Duration::from_secs(2);
const BETWEEN: Duration = Duration::from_millis(2500);
const FIRST_REST: Duration = Duration::from_secs(60);
const LONGEST_REST: Duration = Duration::from_secs(1800);
const SAVE_EVERY: usize = 10;

pub const NOT_FOUND: &str = "This song isn't on YouTube Music.";
pub const TRY_AGAIN: &str = "Couldn't load this song. Press play to try again.";

pub fn is_waiting(id: &str) -> bool {
    id.starts_with(PREFIX)
}

fn waiting_id(track: &ImportTrack) -> String {
    origin(&track.title, &track.artist, track.duration_ms)
}

pub fn found_in(folder: &Path) -> Vec<(String, String)> {
    let known: Known = std::fs::read(folder.join(FILE)).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default();
    known.links.into_iter().map(|(origin, song)| (origin, song.id)).collect()
}

pub fn origin(title: &str, artist: &str, duration_ms: Option<i64>) -> String {
    let key = format!("{}|{}|{}", matcher::normalize(title), matcher::normalize(artist), duration_ms.unwrap_or(0) / 5000);
    let hash = ring::digest::digest(&ring::digest::SHA256, key.as_bytes());
    let short: String = hash.as_ref()[..12].iter().map(|b| format!("{b:02x}")).collect();
    format!("{PREFIX}{short}")
}

fn track_of(song: &SongItem, isrc: Option<String>) -> ImportTrack {
    ImportTrack {
        title: song.title.clone(),
        artist: song.artist_names(),
        album: song.album.as_ref().map(|a| a.name.clone()),
        duration_ms: song.duration.map(|s| s * 1000),
        isrc,
        ..ImportTrack::default()
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    links: BTreeMap<String, SongItem>,
    codes: BTreeMap<String, String>,
    missing: BTreeSet<String>,
}

pub struct Links {
    path: PathBuf,
    known: Mutex<Known>,
    run: AtomicU64,
}

impl Links {
    pub fn open(folder: &Path) -> Self {
        let path = folder.join(FILE);
        let known = std::fs::read(&path).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default();
        Self { path, known: Mutex::new(known), run: AtomicU64::new(0) }
    }

    fn known(&self) -> std::sync::MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self) {
        if let Ok(raw) = serde_json::to_vec(&*self.known()) {
            let _ = crate::storage::atomic_write(&self.path, &raw);
        }
    }

    pub fn all(&self) -> BTreeMap<String, SongItem> {
        self.known().links.clone()
    }

    pub fn songs_for(&self, tracks: &[ImportTrack], held: &HashSet<String>) -> Vec<SongItem> {
        let mut known = self.known();
        let songs = tracks.iter().map(|track| {
            if let Some(song) = &track.song {
                return song.clone();
            }
            let id = waiting_id(track);
            let found = known.links.get(&id).filter(|_| !held.contains(&id));
            if let Some(song) = found {
                return song.clone();
            }
            known.missing.remove(&id);
            if let Some(code) = &track.isrc {
                known.codes.insert(id.clone(), code.clone());
            }
            SongItem {
                id,
                title: track.title.clone(),
                artists: vec![ArtistRef { name: track.artist.clone(), id: None }],
                album: track.album.clone().map(|name| AlbumRef { name, id: String::new() }),
                duration: track.duration_ms.map(|ms| (ms + 500) / 1000),
                thumbnail: track.cover.clone().unwrap_or_default(),
                explicit: false,
                music_video_type: None,
                source: None,
            }
        });
        let songs = songs.collect();
        drop(known);
        self.save();
        songs
    }

    pub fn known_id(&self, id: &str) -> Option<String> {
        if is_waiting(id) {
            self.known().links.get(id).map(|song| song.id.clone())
        } else {
            Some(id.to_string())
        }
    }

    pub fn known_song(&self, song: &SongItem) -> Option<SongItem> {
        if is_waiting(&song.id) {
            self.known().links.get(&song.id).cloned()
        } else {
            Some(song.clone())
        }
    }

    fn keep(&self, id: &str, found: Option<&SongItem>) {
        let mut known = self.known();
        known.codes.remove(id);
        match found {
            Some(song) => {
                known.missing.remove(id);
                known.links.insert(id.to_string(), song.clone());
            }
            None => {
                known.missing.insert(id.to_string());
            }
        }
    }

    async fn look(&self, innertube: &InnerTube, song: &SongItem, pace: Duration) -> Result<Option<SongItem>, String> {
        let code = self.known().codes.get(&song.id).cloned();
        let found = matcher::find(innertube, &track_of(song, code), pace).await?;
        self.keep(&song.id, found.as_ref());
        Ok(found)
    }

    pub async fn real_id(&self, innertube: &InnerTube, song: &SongItem) -> Result<String, String> {
        if let Some(id) = self.known_id(&song.id) {
            return Ok(id);
        }
        let search = async {
            match self.look(innertube, song, Duration::ZERO).await {
                Err(_) => {
                    tokio::time::sleep(SECOND_TRY).await;
                    self.look(innertube, song, Duration::ZERO).await
                }
                done => done,
            }
        };
        match tokio::time::timeout(PATIENCE, search).await {
            Ok(Ok(Some(found))) => {
                self.save();
                Ok(found.id)
            }
            Ok(Ok(None)) => Err(NOT_FOUND.into()),
            _ => Err(TRY_AGAIN.into()),
        }
    }

    pub async fn link_all(&self, innertube: &InnerTube, songs: Vec<SongItem>, saved: impl Fn(BTreeMap<String, SongItem>)) {
        let run = self.run.fetch_add(1, Ordering::SeqCst) + 1;
        let mut fresh = BTreeMap::new();
        let mut rest = FIRST_REST;
        for song in songs {
            loop {
                if self.run.load(Ordering::SeqCst) != run {
                    self.save();
                    return;
                }
                let done = !is_waiting(&song.id) || {
                    let known = self.known();
                    known.links.contains_key(&song.id) || known.missing.contains(&song.id)
                };
                if done {
                    break;
                }
                tokio::time::sleep(BETWEEN).await;
                match self.look(innertube, &song, matcher::PACE).await {
                    Ok(found) => {
                        rest = FIRST_REST;
                        fresh.extend(found.map(|real| (song.id.clone(), real)));
                        break;
                    }
                    Err(_) => {
                        self.save();
                        tokio::time::sleep(rest).await;
                        rest = (rest * 2).min(LONGEST_REST);
                    }
                }
            }
            if fresh.len() >= SAVE_EVERY {
                self.save();
                saved(std::mem::take(&mut fresh));
            }
        }
        if !fresh.is_empty() {
            self.save();
            saved(fresh);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        let folder = std::env::temp_dir().join(format!("vinyl-later-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn track(title: &str) -> ImportTrack {
        ImportTrack { title: title.into(), artist: "Feid, Alvaro Diaz".into(), duration_ms: Some(206_400), cover: Some("https://i.scdn.co/image/a".into()), isrc: Some("QM123".into()), ..ImportTrack::default() }
    }

    #[tokio::test]
    async fn songs_are_ready_before_they_are_found() {
        let folder = folder();
        let links = Links::open(&folder);
        let songs = links.songs_for(&[track("Lagrimita"), track("LAGRIMITA"), track("Otra")], &HashSet::new());
        assert_eq!(songs[0].id, songs[1].id);
        assert_ne!(songs[0].id, songs[2].id);
        assert!(is_waiting(&songs[0].id) && songs[0].id.len() == PREFIX.len() + 24);
        assert_eq!((songs[0].duration, songs[0].thumbnail.as_str()), (Some(206), "https://i.scdn.co/image/a"));
        assert_eq!(links.known_id(&songs[0].id), None);
        assert_eq!(links.known_id("abcdefghijk").as_deref(), Some("abcdefghijk"));

        let real = SongItem { id: "abcdefghijk".into(), ..songs[0].clone() };
        links.keep(&songs[0].id, Some(&real));
        links.save();
        let again = Links::open(&folder);
        assert_eq!(again.known_id(&songs[0].id).as_deref(), Some("abcdefghijk"));
        assert_eq!(again.songs_for(&[track("Lagrimita")], &HashSet::new())[0].id, "abcdefghijk");
        let held = HashSet::from([songs[0].id.clone()]);
        assert_eq!(again.songs_for(&[track("Lagrimita")], &held)[0].id, songs[0].id);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn live_songs_are_found_when_played() {
        let folder = folder();
        let links = Links::open(&folder);
        let innertube = InnerTube::new();
        let mut song = links.songs_for(&[track("Lagrimita")], &HashSet::new()).remove(0);
        for _ in 0..2 {
            let start = std::time::Instant::now();
            println!("{:?} in {:?}", links.real_id(&innertube, &song).await, start.elapsed());
        }
        assert!(links.known_id(&song.id).is_some());
        song = links.songs_for(&[ImportTrack { title: "zxqv qqwx 9981 nada".into(), artist: "nadie zzxq".into(), ..ImportTrack::default() }], &HashSet::new()).remove(0);
        assert_eq!(links.real_id(&innertube, &song).await, Err(NOT_FOUND.to_string()));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_big_library_is_instant() {
        let folder = folder();
        let tracks: Vec<_> = (0..5000).map(|i| track(&format!("Canción {i}"))).collect();
        let start = std::time::Instant::now();
        assert_eq!(Links::open(&folder).songs_for(&tracks, &HashSet::new()).len(), 5000);
        assert!(start.elapsed() < Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(folder);
    }
}
