use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use vinyl_core::library::Library;
use vinyl_core::youtube::account::{Account, Kept, Person, Session, SIGNED_OUT};
use vinyl_core::youtube::innertube::InnerTube;

const FILE: &str = "YouTubeAccount.dat";
const LIKES: &str = "LM";
const PACE: Duration = Duration::from_millis(160);
pub const REST: i64 = 30 * 60 * 1000;

#[derive(Clone, Debug)]
pub struct Card {
    pub person: Person,
    pub synced_at: i64,
    pub likes: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gains {
    pub likes: usize,
    pub lists: usize,
    pub songs: usize,
}

#[derive(Clone, Debug)]
pub enum News {
    Card(Option<Card>),
    Signing,
    Closed,
    Working,
    Done(Gains),
    Expired,
    Trouble,
}

pub struct Desk {
    path: PathBuf,
    held: Mutex<Option<Account>>,
    run: AtomicU64,
    pub busy: tokio::sync::Mutex<()>,
}

impl Desk {
    pub fn open(folder: &Path) -> Self {
        let path = folder.join(FILE);
        let held = std::fs::read(&path).ok().and_then(|sealed| vault::open(&sealed)).and_then(|plain| serde_json::from_slice(&plain).ok());
        Self { path, held: Mutex::new(held), run: AtomicU64::new(0), busy: tokio::sync::Mutex::new(()) }
    }

    pub fn account(&self) -> Option<Account> {
        self.held.lock().ok()?.clone()
    }

    pub fn card(&self) -> Option<Card> {
        self.account().map(|a| Card { likes: a.lists.get(LIKES).map(|k| k.local.clone()).filter(|id| !id.is_empty()), person: a.person, synced_at: a.synced_at })
    }

    pub fn change(&self, edit: impl FnOnce(&mut Account)) {
        let Ok(mut held) = self.held.lock() else { return };
        if let Some(account) = held.as_mut() {
            edit(account);
            self.keep(account);
        }
    }

    fn keep(&self, account: &Account) {
        let saved = serde_json::to_vec(account).ok().and_then(|plain| vault::seal(&plain)).map(|sealed| std::fs::write(&self.path, sealed));
        if !matches!(saved, Some(Ok(()))) {
            crate::diag::log("youtube account: couldn't be saved");
        }
    }

    pub fn sign(&self, session: Session, person: Person) {
        let Ok(mut held) = self.held.lock() else { return };
        let same = held.take().filter(|old| old.person.handle == person.handle && old.person.name == person.name);
        let account = Account { session, person, ..same.unwrap_or_default() };
        self.keep(&account);
        *held = Some(account);
    }

    pub fn forget(&self) {
        if let Ok(mut held) = self.held.lock() {
            *held = None;
            let _ = std::fs::remove_file(&self.path);
        }
    }

    pub fn cancel(&self) -> u64 {
        self.run.fetch_add(1, Ordering::SeqCst) + 1
    }

    #[cfg(not(windows))]
    pub fn ask(self: &Arc<Self>) -> Result<Option<Session>, String> {
        Err("only on windows".into())
    }

    #[cfg(windows)]
    pub fn ask(self: &Arc<Self>) -> Result<Option<Session>, String> {
        use std::io::BufRead;
        use std::process::{Command, Stdio};
        let run = self.cancel();
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut window = Command::new(exe).arg(crate::youtube_window::FLAG).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        let lines = window.stdout.take().ok_or("no output")?;
        let desk = self.clone();
        let guard = std::thread::spawn(move || loop {
            match window.try_wait() {
                Ok(None) if desk.run.load(Ordering::SeqCst) == run => std::thread::sleep(Duration::from_millis(200)),
                Ok(None) => {
                    let _ = window.kill();
                    let _ = window.wait();
                    return;
                }
                _ => return,
            }
        });
        let mut found = Ok(None);
        for line in std::io::BufReader::new(lines).lines().map_while(Result::ok) {
            let Ok(line) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
            match line.get("kind").and_then(|k| k.as_str()) {
                Some("account") => found = Session::from_page(&line).map(Some).ok_or_else(|| "no session in the page".to_string()),
                Some("failed") => found = Err(line.get("why").and_then(|w| w.as_str()).unwrap_or("window").to_string()),
                _ => {}
            }
        }
        let _ = guard.join();
        if self.run.load(Ordering::SeqCst) != run {
            return Ok(None);
        }
        found
    }

    fn remember(&self, account: &Account, list: &str) {
        if let Some(kept) = account.lists.get(list).cloned() {
            self.change(|a| {
                a.lists.insert(list.to_string(), kept);
            });
        }
    }

    pub async fn clear_out(&self, library: &Library) -> Result<(), String> {
        let Some(account) = self.account() else { return Ok(()) };
        for kept in account.lists.values() {
            let Some((.., songs)) = library.playlist_songs(&kept.local).await else { continue };
            if account.leaves_with(kept, &songs) {
                library.delete_playlist(&kept.local).await?;
            }
        }
        Ok(())
    }

    pub fn is_someone_else(&self, person: &Person) -> bool {
        self.account().is_some_and(|a| a.person.handle != person.handle || a.person.name != person.name)
    }

    pub async fn keep_apart(&self, library: &Library) {
        let made: Vec<String> = self.account().into_iter().flat_map(|a| a.lists.into_values()).filter(|k| k.made && !k.local.is_empty()).map(|k| k.local).collect();
        if let Err(why) = library.keep_apart(&made).await {
            crate::diag::log(&format!("youtube lists: {why}"));
        }
    }

    pub async fn push(&self, innertube: &InnerTube) -> Result<(), String> {
        let Some(account) = self.account() else { return Ok(()) };
        for (id, liked) in account.pending {
            innertube.set_like(&account.session, &id, liked).await?;
            self.change(|a| {
                if a.pending.get(&id) == Some(&liked) {
                    a.pending.remove(&id);
                }
            });
            tokio::time::sleep(PACE).await;
        }
        Ok(())
    }

    pub async fn sync(&self, innertube: &InnerTube, library: &Library) -> Result<Gains, String> {
        let Some(mut account) = self.account() else { return Err(SIGNED_OUT.into()) };
        let session = account.session.clone();
        self.push(innertube).await?;
        let person = innertube.person(&session).await?;
        let mut gains = Gains::default();
        let likes = innertube.own_songs(&session, LIKES).await?;
        let local = match account.lists.get(LIKES).map(|k| k.local.clone()) {
            Some(local) => local,
            None => {
                let id = vinyl_core::library::new_playlist_id();
                library.create_playlist(id.clone(), crate::i18n::tr_str("YouTube Music likes").to_string(), None, None).await?;
                library.keep_apart(std::slice::from_ref(&id)).await?;
                account.lists.insert(LIKES.into(), Kept { local: id.clone(), made: true, ..Kept::default() });
                id
            }
        };
        if let Some((.., ours)) = library.playlist_songs(&local).await {
            let list = account.mirrored(LIKES, &likes, &ours);
            if list.iter().map(|s| &s.id).ne(ours.iter().map(|s| &s.id)) {
                library.set_playlist_songs(&local, list).await?;
            }
        }
        gains.likes = account.fresh_songs(LIKES, likes).len();
        self.remember(&account, LIKES);
        for list in innertube.own_lists(&session).await? {
            tokio::time::sleep(PACE).await;
            let songs = match innertube.own_songs(&session, &list.id).await {
                Ok(songs) => songs,
                Err(why) if why == SIGNED_OUT => return Err(why),
                Err(why) => {
                    crate::diag::log(&format!("youtube list skipped: {why}"));
                    continue;
                }
            };
            let mut made = false;
            let known = account.lists.get(&list.id).map(|k| k.local.clone()).filter(|id| !id.is_empty());
            if songs.is_empty() && known.is_none() {
                continue;
            }
            let local = match known {
                Some(local) => local,
                None => match library.same_playlist(&list.title, &songs).await {
                    Some(local) => local,
                    None => {
                        let id = vinyl_core::library::new_playlist_id();
                        library.create_playlist(id.clone(), list.title.clone(), None, None).await?;
                        library.keep_apart(std::slice::from_ref(&id)).await?;
                        gains.lists += 1;
                        made = true;
                        id
                    }
                },
            };
            let fresh = account.fresh_songs(&list.id, songs);
            if !fresh.is_empty() && library.playlist_songs(&local).await.is_some() {
                gains.songs += fresh.len();
                library.add_all_to_playlist(fresh, &local).await?;
            }
            if let Some(kept) = account.lists.get_mut(&list.id) {
                kept.local = local;
                kept.made |= made;
            }
            self.remember(&account, &list.id);
        }
        self.change(|a| (a.person, a.synced_at) = (person, now_ms()));
        Ok(gains)
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

#[cfg(not(windows))]
pub(crate) mod vault {
    pub fn seal(_: &[u8]) -> Option<Vec<u8>> {
        None
    }

    pub fn open(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(windows)]
pub(crate) mod vault {
    use std::ffi::c_void;
    use std::ptr::null;

    #[repr(C)]
    struct Blob {
        size: u32,
        data: *mut u8,
    }

    type Turn = unsafe extern "system" fn(*const Blob, *const c_void, *const Blob, *const c_void, *const c_void, u32, *mut Blob) -> i32;

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(input: *const Blob, note: *const c_void, extra: *const Blob, held: *const c_void, prompt: *const c_void, flags: u32, out: *mut Blob) -> i32;
        fn CryptUnprotectData(input: *const Blob, note: *const c_void, extra: *const Blob, held: *const c_void, prompt: *const c_void, flags: u32, out: *mut Blob) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    const QUIET: u32 = 1;

    fn turn(bytes: &[u8], with: Turn) -> Option<Vec<u8>> {
        let input = Blob { size: u32::try_from(bytes.len()).ok()?, data: bytes.as_ptr().cast_mut() };
        let mut out = Blob { size: 0, data: std::ptr::null_mut() };
        unsafe {
            if with(&input, null(), null(), null(), null(), QUIET, &mut out) == 0 || out.data.is_null() {
                return None;
            }
            let turned = std::slice::from_raw_parts(out.data, out.size as usize).to_vec();
            LocalFree(out.data.cast());
            Some(turned)
        }
    }

    pub fn seal(plain: &[u8]) -> Option<Vec<u8>> {
        turn(plain, CryptProtectData)
    }

    pub fn open(sealed: &[u8]) -> Option<Vec<u8>> {
        turn(sealed, CryptUnprotectData)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn a_pretend_account_for_pictures() {
        let folder = PathBuf::from(std::env::var("VINYL_FOLDER").unwrap());
        let desk = Desk::open(&folder);
        desk.sign(Session { cookie: "SAPISID=none".into(), ..Session::default() }, Person { name: "Eduardo".into(), handle: Some("@eduardo".into()), photo: None });
        desk.change(|a| {
            a.synced_at = now_ms() - 60_000;
            if let Ok(local) = std::env::var("VINYL_LIKES") {
                a.lists.insert(LIKES.into(), Kept { local, ..Kept::default() });
            }
        });
    }

    #[test]
    fn the_account_is_sealed_on_disk_and_comes_back() {
        let folder = std::env::temp_dir().join(format!("vinyl-desk-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let session = Session { cookie: "SAPISID=very-secret".into(), ..Session::default() };
        let person = Person { name: "Edu".into(), ..Person::default() };
        Desk::open(&folder).sign(session.clone(), person.clone());
        let raw = std::fs::read(folder.join(FILE)).unwrap();
        assert!(!raw.windows(11).any(|w| w == b"very-secret"));
        let desk = Desk::open(&folder);
        assert_eq!(desk.account().unwrap().session, session);
        desk.change(|a| {
            a.lists.insert(LIKES.into(), Kept::default());
        });
        assert_eq!(desk.card().unwrap().likes, None);
        desk.change(|a| {
            a.lists.insert(LIKES.into(), Kept { local: "here".into(), ..Kept::default() });
        });
        assert_eq!(desk.card().unwrap().likes.as_deref(), Some("here"));
        desk.sign(session.clone(), person);
        assert_eq!(Desk::open(&folder).account().unwrap().lists.len(), 1);
        desk.sign(session, Person { name: "Other".into(), ..Person::default() });
        assert!(desk.account().unwrap().lists.is_empty());
        desk.forget();
        assert!(!folder.join(FILE).exists() && Desk::open(&folder).account().is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn signing_out_takes_back_only_what_the_account_brought() {
        let folder = std::env::temp_dir().join(format!("vinyl-leave-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let song = |id: &str| -> vinyl_core::youtube::models::SongItem { serde_json::from_value(serde_json::json!({ "id": id, "title": id, "artists": [], "thumbnail": "", "explicit": false })).unwrap() };
        let library = Library::open(folder.join("Library.json"));
        library.like_all(vec![(song("mine"), None)]).await.unwrap();
        for (id, songs) in [("likes", vec![song("a")]), ("edited", vec![song("b"), song("mine")]), ("spotify", vec![song("c")])] {
            library.create_playlist(id.into(), id.into(), None, None).await.unwrap();
            library.set_playlist_songs(id, songs).await.unwrap();
        }
        let desk = Desk::open(&folder);
        desk.sign(Session::default(), Person { name: "Edu".into(), ..Person::default() });
        let kept = |local: &str, seen: &str, made: bool| Kept { local: local.into(), seen: [seen.to_string()].into(), made };
        desk.change(|a| a.lists = [("LM".into(), kept("likes", "a", true)), ("P1".into(), kept("edited", "b", true)), ("P2".into(), kept("spotify", "c", false))].into());
        desk.clear_out(&library).await.unwrap();
        let left = library.snapshot().await;
        let mut names: Vec<_> = left.playlists.iter().map(|p| p.name.clone()).collect();
        names.sort();
        assert_eq!((names, left.liked_ids), (vec!["edited".to_string(), "spotify".to_string()], vec!["mine".to_string()]));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
