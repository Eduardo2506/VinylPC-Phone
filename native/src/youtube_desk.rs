use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use vinyl_core::library::Library;
use vinyl_core::youtube::account::{Account, Person, Session, SIGNED_OUT};
use vinyl_core::youtube::innertube::InnerTube;

const FILE: &str = "YouTubeAccount.dat";
const PACE: Duration = Duration::from_millis(160);
pub const REST: i64 = 30 * 60 * 1000;

#[derive(Clone, Debug)]
pub struct Card {
    pub person: Person,
    pub synced_at: i64,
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
        self.account().map(|a| Card { person: a.person, synced_at: a.synced_at })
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

    pub async fn push(&self, innertube: &InnerTube) -> Result<(), String> {
        let Some(account) = self.account() else { return Ok(()) };
        for (id, liked) in account.pending {
            innertube.set_like(&account.session, &id, liked).await?;
            self.change(|a| {
                if a.pending.get(&id) == Some(&liked) {
                    a.pending.remove(&id);
                }
                if liked {
                    a.seen_likes.insert(id.clone());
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
        let likes = account.fresh_likes(innertube.own_songs(&session, "LM").await?);
        gains.likes = likes.len();
        if !likes.is_empty() {
            library.like_all(likes).await?;
        }
        let seen = account.seen_likes.clone();
        self.change(|a| a.seen_likes = seen);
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
                        gains.lists += 1;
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
                let kept = kept.clone();
                self.change(|a| {
                    a.lists.insert(list.id.clone(), kept);
                });
            }
        }
        self.change(|a| (a.person, a.synced_at) = (person, now_ms()));
        Ok(gains)
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

#[cfg(not(windows))]
mod vault {
    pub fn seal(_: &[u8]) -> Option<Vec<u8>> {
        None
    }

    pub fn open(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(windows)]
mod vault {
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
        desk.change(|a| a.synced_at = now_ms() - 60_000);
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
        desk.change(|a| a.seen_likes = ["aaaaaaaaaaa".to_string()].into());
        desk.sign(session.clone(), person);
        assert_eq!(Desk::open(&folder).account().unwrap().seen_likes.len(), 1);
        desk.sign(session, Person { name: "Other".into(), ..Person::default() });
        assert!(desk.account().unwrap().seen_likes.is_empty());
        desk.forget();
        assert!(!folder.join(FILE).exists() && Desk::open(&folder).account().is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
