use crate::library::{Library, LibrarySnapshot};
use crate::link::LinkHub;
use chrono::{Local, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const STATE: &str = "Backup.json";
const SAFETY: &str = "Library.antes-de-restaurar.json";
const FOLDER: &str = "Vinyl";
const START: &str = "vinyl-copia-";
const END: &str = ".json";
const STAMP: &str = "%Y%m%d-%H%M%S";
const STAMP_LEN: usize = 15;
const KEEP: usize = 10;
const EVERY_MS: i64 = 24 * 60 * 60_000;
const BIGGEST: u64 = 256 * 1024 * 1024;
const DRIVE_ROOTS: [&str; 5] = ["My Drive", "Mi unidad", "Mon Drive", "Meu Drive", "내 드라이브"];
const PRIVATE: [[&str; 3]; 4] = [
    ["integrations", "lastfm", "session"],
    ["integrations", "lastfm", "key"],
    ["integrations", "lastfm", "secret"],
    ["integrations", "listenbrainz", "token"],
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub folder: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    pub file: PathBuf,
    pub from: String,
    pub at: i64,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    name: String,
    folder: Option<PathBuf>,
    by_hand: bool,
    last_at: i64,
    last_bytes: u64,
    mark: String,
    failed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct View {
    pub places: Vec<Place>,
    pub place: Option<Place>,
    pub auto: bool,
    pub last_at: i64,
    pub last_bytes: u64,
    pub failed: bool,
    pub copies: Vec<Copy>,
}

pub struct Keeper {
    data: PathBuf,
    from: String,
    kept: Mutex<Kept>,
    turn: tokio::sync::Mutex<()>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn safe_name(name: &str) -> String {
    let words: Vec<String> = name.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect();
    let joined: String = words.join("-").chars().take(32).collect();
    if joined.is_empty() { "pc".into() } else { joined }
}

fn copy_at(file: &Path) -> Option<Copy> {
    let name = file.file_name()?.to_str()?.strip_prefix(START)?.strip_suffix(END)?;
    let cut = name.len().checked_sub(STAMP_LEN + 1)?;
    let (from, stamp) = (name.get(..cut)?, name.get(cut..)?.strip_prefix('-')?);
    let at = Local.from_local_datetime(&NaiveDateTime::parse_from_str(stamp, STAMP).ok()?).earliest()?.timestamp_millis();
    Some(Copy { from: from.to_string(), at, bytes: std::fs::metadata(file).ok()?.len(), file: file.to_path_buf() })
}

fn copies_in(folder: &Path) -> Vec<Copy> {
    let mut found: Vec<Copy> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|entry| copy_at(&entry.path())).collect();
    found.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.file.cmp(&b.file)));
    found
}

fn dropbox_folder(info: &str) -> Option<PathBuf> {
    let info: Value = serde_json::from_str(info).ok()?;
    ["personal", "business"].iter().find_map(|kind| info.get(kind)?.get("path")?.as_str().map(PathBuf::from))
}

pub fn places() -> Vec<Place> {
    let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = env("USERPROFILE").or_else(|| env("HOME"));
    let mut roots: Vec<PathBuf> = if cfg!(windows) { ('D'..='Z').map(|letter| PathBuf::from(format!("{letter}:\\"))).collect() } else { Vec::new() };
    roots.extend(home.clone());
    let drive = roots.iter().flat_map(|root| DRIVE_ROOTS.iter().map(move |name| root.join(name))).find(|folder| folder.is_dir());
    let one = env("OneDriveConsumer").or_else(|| env("OneDrive")).or_else(|| env("OneDriveCommercial")).filter(|folder| folder.is_dir());
    let dropbox = ["APPDATA", "LOCALAPPDATA"]
        .iter()
        .filter_map(|name| std::fs::read_to_string(env(name)?.join("Dropbox").join("info.json")).ok())
        .find_map(|info| dropbox_folder(&info))
        .filter(|folder| folder.is_dir());
    [("Google Drive", drive), ("OneDrive", one), ("Dropbox", dropbox)].into_iter().filter_map(|(name, folder)| Some(Place { name: name.into(), folder: folder?.join(FOLDER) })).collect()
}

fn without_private(mut library: Value) -> Value {
    if let Some(all) = library.as_object_mut() {
        all.remove("session");
    }
    for [group, site, field] in PRIVATE {
        let site = library.pointer_mut(&format!("/settings/prefs/{group}/{site}")).and_then(Value::as_object_mut);
        if let Some(site) = site {
            site.remove(field);
            if field == "session" || field == "token" {
                site.remove("user");
            }
        }
    }
    library
}

fn with_private_from(mut copy: Value, now: &Value) -> Value {
    for [group, site, field] in PRIVATE {
        for name in [field, "user"] {
            let Some(value) = now.pointer(&format!("/settings/prefs/{group}/{site}/{name}")).filter(|v| v.as_str().is_some_and(|v| !v.is_empty())).cloned() else { continue };
            let mut at = &mut copy;
            for step in ["settings", "prefs", group, site] {
                if !at.get(step).is_some_and(Value::is_object) {
                    at[step] = serde_json::json!({});
                }
                at = &mut at[step];
            }
            at[name] = value;
        }
    }
    copy
}

fn mark_of(text: &str) -> String {
    ring::digest::digest(&ring::digest::SHA256, text.as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

impl Keeper {
    pub fn open(data: &Path, computer: &str) -> Self {
        let kept = std::fs::read(data.join(STATE)).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default();
        Self { data: data.to_path_buf(), from: safe_name(computer), kept: Mutex::new(kept), turn: tokio::sync::Mutex::new(()) }
    }

    fn kept(&self) -> Kept {
        self.kept.lock().map(|k| k.clone()).unwrap_or_default()
    }

    fn change(&self, edit: impl FnOnce(&mut Kept)) {
        let Ok(mut kept) = self.kept.lock() else { return };
        edit(&mut kept);
        if let Ok(raw) = serde_json::to_vec_pretty(&*kept) {
            let _ = crate::storage::atomic_write(&self.data.join(STATE), &raw);
        }
    }

    pub fn view(&self) -> View {
        let kept = self.kept();
        let place = kept.folder.map(|folder| Place { name: kept.name, folder });
        View {
            places: if place.is_none() { places() } else { Vec::new() },
            copies: place.as_ref().map(|p| copies_in(&p.folder)).unwrap_or_default(),
            place,
            auto: !kept.by_hand,
            last_at: kept.last_at,
            last_bytes: kept.last_bytes,
            failed: kept.failed,
        }
    }

    pub fn choose(&self, place: Option<Place>) {
        self.change(|kept| {
            *kept = match place {
                Some(place) => Kept { name: place.name, folder: Some(place.folder), by_hand: kept.by_hand, ..Kept::default() },
                None => Kept { by_hand: kept.by_hand, ..Kept::default() },
            }
        });
    }

    pub fn set_auto(&self, on: bool) {
        self.change(|kept| kept.by_hand = !on);
    }

    pub fn is_due(&self) -> bool {
        let kept = self.kept();
        kept.folder.is_some() && !kept.by_hand && (kept.failed || now_ms() - kept.last_at >= EVERY_MS)
    }

    pub async fn save(&self, library: &Library, even_if_same: bool) -> Result<bool, String> {
        let _turn = self.turn.lock().await;
        let kept = self.kept();
        let Some(folder) = kept.folder else { return Ok(false) };
        let whole: Value = serde_json::from_str(&library.export_json().await?).map_err(|e| e.to_string())?;
        let text = serde_json::to_string(&without_private(whole)).map_err(|e| e.to_string())?;
        let mark = mark_of(&text);
        if !even_if_same && mark == kept.mark && !kept.failed {
            self.change(|kept| kept.last_at = now_ms());
            return Ok(false);
        }
        let (from, bytes) = (self.from.clone(), text.len() as u64);
        let written = tokio::task::spawn_blocking(move || write_copy(&folder, &from, text.as_bytes())).await.map_err(|e| e.to_string()).and_then(|done| done);
        self.change(|kept| {
            kept.failed = written.is_err();
            if written.is_ok() {
                (kept.last_at, kept.last_bytes, kept.mark) = (now_ms(), bytes, mark);
            }
        });
        written.map(|()| true)
    }

    pub async fn restore(&self, library: &Library, link: &LinkHub, file: &Path) -> Result<LibrarySnapshot, String> {
        let _turn = self.turn.lock().await;
        let known = self.kept().folder.is_some_and(|folder| file.parent() == Some(folder.as_path())) && copy_at(file).is_some_and(|copy| copy.bytes <= BIGGEST);
        if !known {
            return Err("not one of the copies".into());
        }
        let wanted = file.to_path_buf();
        let raw = tokio::task::spawn_blocking(move || std::fs::read(wanted)).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let copy: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        if !copy.get("songs").is_some_and(Value::is_object) || !copy.get("settings").is_some_and(Value::is_object) {
            return Err("the copy is incomplete".into());
        }
        let now = library.export_json().await?;
        crate::storage::atomic_write(&self.data.join(SAFETY), now.as_bytes()).map_err(|e| e.to_string())?;
        let now: Value = serde_json::from_str(&now).map_err(|e| e.to_string())?;
        let text = with_private_from(copy, &now).to_string();
        link.starting_over(library.import_json(&text)).await
    }
}

fn write_copy(folder: &Path, from: &str, bytes: &[u8]) -> Result<(), String> {
    let above = folder.parent().ok_or("no folder")?;
    if !above.is_dir() {
        return Err(format!("{} isn't there", above.display()));
    }
    let file = folder.join(format!("{START}{from}-{}{END}", Local::now().format(STAMP)));
    crate::storage::atomic_write(&file, bytes).map_err(|e| e.to_string())?;
    for old in copies_in(folder).into_iter().filter(|copy| copy.from == from).skip(KEEP) {
        let _ = std::fs::remove_file(old.file);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::LocalMusic;
    use crate::youtube::models::SongItem;
    use serde_json::json;
    use std::sync::Arc;

    fn song(id: &str) -> SongItem {
        serde_json::from_value(json!({ "id": id, "title": id, "artists": [], "thumbnail": "" })).unwrap()
    }

    struct Home {
        root: PathBuf,
        library: Arc<Library>,
        link: Arc<LinkHub>,
        keeper: Keeper,
    }

    async fn home() -> Home {
        let root = std::env::temp_dir().join(format!("vinyl-backup-{}", uuid::Uuid::new_v4()));
        let (data, cloud) = (root.join("data"), root.join("cloud"));
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&cloud).unwrap();
        let library = Library::open(data.join("Library.json"));
        let link = LinkHub::new(library.clone(), LocalMusic::new(&data));
        let keeper = Keeper::open(&data, "PC de Edu");
        keeper.choose(Some(Place { name: "Prueba".into(), folder: cloud.join(FOLDER) }));
        Home { root, library, link, keeper }
    }

    async fn sign(library: &Library, token: &str) {
        let mut settings = library.get_settings().await;
        settings.prefs = json!({ "integrations": { "listenbrainz": { "token": token, "user": "edu" } } });
        library.update_settings(settings).await.unwrap();
    }

    #[test]
    fn copies_say_where_and_when_they_came_from() {
        let folder = std::env::temp_dir().join(format!("vinyl-copies-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["vinyl-copia-pc-de-edu-20261224-101112.json", "vinyl-copia-otra-20261225-000000.json", "vinyl-copia-mala.json", "vinyl-copia-ñ.json", "fotos.json"] {
            std::fs::write(folder.join(name), "{}").unwrap();
        }
        let found = copies_in(&folder);
        assert_eq!(found.iter().map(|c| c.from.as_str()).collect::<Vec<_>>(), ["otra", "pc-de-edu"]);
        assert_eq!(found[1].at, Local.with_ymd_and_hms(2026, 12, 24, 10, 11, 12).unwrap().timestamp_millis());
        assert_eq!((safe_name("PC de Edu!"), safe_name("거실")), ("pc-de-edu".into(), "pc".into()));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn dropbox_says_where_it_lives() {
        assert_eq!(dropbox_folder(r#"{"personal":{"path":"D:\\Dropbox"}}"#), Some(PathBuf::from("D:\\Dropbox")));
        assert_eq!(dropbox_folder("{}"), None);
    }

    #[tokio::test]
    async fn a_copy_brings_everything_back() {
        let Home { root, library, link, keeper } = home().await;
        library.like_all(vec![(song("aaaaaaaaaaa"), Some(5)), (song("bbbbbbbbbbb"), Some(9))]).await.unwrap();
        let before = library.snapshot().await.liked_ids;
        sign(&library, "very-private").await;
        assert!(keeper.is_due());
        assert!(keeper.save(&library, false).await.unwrap());
        assert!(!keeper.is_due());
        assert!(!keeper.save(&library, false).await.unwrap());
        let copies = keeper.view().copies;
        assert_eq!(copies.len(), 1);
        assert!(!std::fs::read_to_string(&copies[0].file).unwrap().contains("very-private"));

        let mut empty: Value = serde_json::from_str(&library.export_json().await.unwrap()).unwrap();
        empty["songs"] = json!({});
        library.import_json(&empty.to_string()).await.unwrap();
        sign(&library, "newer").await;
        assert!(library.snapshot().await.liked_ids.is_empty());
        let back = keeper.restore(&library, &link, &copies[0].file).await.unwrap();
        assert_eq!((back.liked_ids.len(), back.liked_ids), (2, before));
        assert_eq!(library.get_settings().await.prefs["integrations"]["listenbrainz"], json!({ "token": "newer", "user": "edu" }));
        assert!(root.join("data").join(SAFETY).is_file());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_bad_copy_changes_nothing() {
        let Home { root, library, link, keeper } = home().await;
        library.like_all(vec![(song("aaaaaaaaaaa"), Some(5))]).await.unwrap();
        let folder = root.join("cloud").join(FOLDER);
        std::fs::create_dir_all(&folder).unwrap();
        let (cut, away) = (folder.join("vinyl-copia-pc-20261224-101112.json"), root.join("vinyl-copia-pc-20261224-101112.json"));
        std::fs::write(&cut, "{\"songs\":{}}").unwrap();
        std::fs::write(&away, "{\"songs\":{},\"settings\":{}}").unwrap();
        for file in [cut, away] {
            assert!(keeper.restore(&library, &link, &file).await.is_err());
        }
        assert_eq!(library.snapshot().await.liked_ids, ["aaaaaaaaaaa"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn old_copies_go_and_a_missing_cloud_is_told() {
        let Home { root, library, keeper, .. } = home().await;
        let folder = root.join("cloud").join(FOLDER);
        std::fs::create_dir_all(&folder).unwrap();
        for day in 1..=12 {
            std::fs::write(folder.join(format!("vinyl-copia-pc-de-edu-202501{day:02}-000000.json")), "{}").unwrap();
        }
        std::fs::write(folder.join("vinyl-copia-otra-20240101-000000.json"), "{}").unwrap();
        keeper.save(&library, true).await.unwrap();
        let copies = keeper.view().copies;
        assert_eq!(copies.iter().filter(|c| c.from == "pc-de-edu").count(), KEEP);
        assert!(copies.iter().any(|c| c.from == "otra"));
        std::fs::remove_dir_all(root.join("cloud")).unwrap();
        assert!(keeper.save(&library, true).await.is_err());
        assert!(keeper.view().failed && keeper.is_due());
        assert!(!root.join("cloud").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
