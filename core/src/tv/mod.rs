mod adb;

use adb::{answers, Key, Trouble, Tv, PORT};
use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const REMOTE: &str = "_androidtvremote2._tcp.local.";
const OPEN_DOOR: &str = "_adb._tcp.local.";
const CODE_DOOR: &str = "_adb-tls-connect._tcp.local.";
const APP: &str = "com.vinyl.pcphone.music";
const KEY: &str = "Televisor.key";
const FORGET: u64 = 8_000;
const LOOK: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub host: String,
    pub ready: bool,
    pub needs_code: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Connecting,
    Allow,
    Downloading(f32),
    Sending(f32),
    Installing,
    Done(String),
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub found: Vec<Found>,
    pub job: Option<(String, Stage)>,
}

type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Desk {
    folder: PathBuf,
    view: Mutex<View>,
    looking: AtomicBool,
    asked: AtomicU64,
    born: Instant,
    run: AtomicU64,
    wake: Wake,
}

#[derive(Default)]
struct Seen {
    name: Option<String>,
    named: bool,
    needs_code: bool,
}

fn told(trouble: Trouble) -> String {
    match trouble {
        Trouble::Away => "The TV didn't answer. Check that debugging is on and that it's on the same Wi-Fi.".into(),
        Trouble::NotAllowed => "The TV didn't allow it. Try again and accept the notice on its screen.".into(),
        Trouble::NeedsCode => "This TV only takes debugging with a pairing code, and Vinyl can't do that yet.".into(),
        Trouble::Stopped => String::new(),
        Trouble::Broken(why) if why.contains("INSUFFICIENT_STORAGE") => "The TV doesn't have enough free space.".into(),
        Trouble::Broken(why) if why.contains("NO_MATCHING_ABIS") => "This TV's processor can't run Vinyl.".into(),
        Trouble::Broken(why) if why.contains("OLDER_SDK") => "This TV's Android is too old for Vinyl. It needs Android 7 or newer.".into(),
        Trouble::Broken(why) if why.contains("UPDATE_INCOMPATIBLE") => "The TV already has another copy of Vinyl. Remove it there and try again.".into(),
        Trouble::Broken(why) if why.contains("VERSION_DOWNGRADE") => "The TV already has a newer Vinyl.".into(),
        Trouble::Broken(why) if why.starts_with("Vinyl couldn't") => why,
        Trouble::Broken(why) => format!("The TV couldn't install it: {why}"),
    }
}

pub fn arch_for(abis: &str) -> Option<&'static str> {
    if abis.contains("arm64-v8a") {
        Some("arm64")
    } else if abis.contains("armeabi-v7a") {
        Some("armeabi")
    } else {
        None
    }
}

impl Desk {
    pub fn new(folder: PathBuf, wake: Wake) -> Arc<Self> {
        Arc::new(Self { folder, view: Mutex::new(View::default()), looking: AtomicBool::new(false), asked: AtomicU64::new(0), born: Instant::now(), run: AtomicU64::new(0), wake })
    }

    pub fn view(&self) -> View {
        self.view.lock().map(|v| v.clone()).unwrap_or_default()
    }

    fn change(&self, edit: impl FnOnce(&mut View)) {
        let changed = self.view.lock().is_ok_and(|mut view| {
            let before = view.clone();
            edit(&mut view);
            *view != before
        });
        if changed {
            (self.wake)();
        }
    }

    pub fn look(self: &Arc<Self>) {
        self.asked.store(self.born.elapsed().as_millis() as u64, Ordering::SeqCst);
        if self.looking.swap(true, Ordering::SeqCst) {
            return;
        }
        let desk = self.clone();
        std::thread::spawn(move || desk.search());
    }

    fn wanted(&self) -> bool {
        self.born.elapsed().as_millis() as u64 - self.asked.load(Ordering::SeqCst) < FORGET
    }

    fn search(&self) {
        let Ok(daemon) = ServiceDaemon::new() else {
            self.looking.store(false, Ordering::SeqCst);
            return;
        };
        let doors: Vec<_> = [REMOTE, OPEN_DOOR, CODE_DOOR].into_iter().filter_map(|kind| Some((kind, daemon.browse(kind).ok()?))).collect();
        let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
        while self.wanted() {
            let until = Instant::now() + LOOK;
            for (kind, events) in doors.iter().cycle() {
                if Instant::now() > until || !self.wanted() {
                    break;
                }
                let Ok(ServiceEvent::ServiceResolved(info)) = events.recv_timeout(Duration::from_millis(120)) else { continue };
                let Some(host) = crate::link::mdns::pick_best_ipv4(info.get_addresses_v4()) else { continue };
                let entry = seen.entry(host.to_string()).or_default();
                entry.needs_code |= *kind == CODE_DOOR;
                let name = info.fullname.strip_suffix(&format!(".{kind}")).unwrap_or(&info.fullname).replace("\\", "");
                if !entry.named {
                    (entry.name, entry.named) = (Some(name), *kind == REMOTE);
                }
            }
            let found = seen
                .iter()
                .map(|(host, tv)| {
                    let ready = answers(host, PORT, Duration::from_millis(500));
                    Found { name: tv.name.clone().filter(|_| tv.named).unwrap_or_else(|| "Android TV".into()), host: host.clone(), ready, needs_code: !ready && tv.needs_code }
                })
                .collect();
            self.change(|v| v.found = found);
        }
        let _ = daemon.shutdown();
        self.looking.store(false, Ordering::SeqCst);
    }

    pub fn stop(&self) {
        self.run.fetch_add(1, Ordering::SeqCst);
        self.change(|v| v.job = None);
    }

    pub async fn send(self: Arc<Self>, http: reqwest::Client, name: String, host: String) {
        let run = self.run.fetch_add(1, Ordering::SeqCst) + 1;
        let ended = self.clone().work(http, run, name.clone(), host).await;
        let stage = match ended {
            Ok(version) => Stage::Done(version),
            Err(Trouble::Stopped) => return,
            Err(why) => Stage::Failed(told(why)),
        };
        self.say(run, &name, stage);
    }

    fn current(&self, run: u64) -> bool {
        self.run.load(Ordering::SeqCst) == run
    }

    fn say(&self, run: u64, name: &str, stage: Stage) {
        if self.current(run) {
            self.change(|v| v.job = Some((name.to_string(), stage)));
        }
    }

    async fn work(self: Arc<Self>, http: reqwest::Client, run: u64, name: String, host: String) -> Result<String, Trouble> {
        let (host, port) = match host.rsplit_once(':') {
            Some((ip, port)) => (ip.to_string(), port.parse().map_err(|_| Trouble::Away)?),
            None => (host, PORT),
        };
        self.say(run, &name, Stage::Connecting);
        let (desk, label, at) = (self.clone(), name.clone(), host.clone());
        let abis = blocking(move || {
            let key = Key::load(&desk.folder.join(KEY)).map_err(Trouble::Broken)?;
            let stopped = || !desk.current(run);
            let mut tv = Tv::connect(&at, port, &key, &stopped, || desk.say(run, &label, Stage::Allow))?;
            tv.run("getprop ro.product.cpu.abilist")
        })
        .await?;
        let arch = arch_for(&abis).ok_or_else(|| Trouble::Broken("NO_MATCHING_ABIS".into()))?;

        self.say(run, &name, Stage::Downloading(0.0));
        let (version, app) = self.fetch(&http, run, &name, arch).await?;

        self.say(run, &name, Stage::Sending(0.0));
        let desk = self.clone();
        blocking(move || {
            let key = Key::load(&desk.folder.join(KEY)).map_err(Trouble::Broken)?;
            let stopped = || !desk.current(run);
            let mut tv = Tv::connect(&host, port, &key, &stopped, || desk.say(run, &name, Stage::Allow))?;
            tv.install(&app, |share| desk.say(run, &name, if share >= 1.0 { Stage::Installing } else { Stage::Sending((share * 100.0).floor() / 100.0) }))?;
            let _ = tv.run(&format!("am start -a android.intent.action.MAIN -c android.intent.category.LEANBACK_LAUNCHER -p {APP}"));
            Ok(())
        })
        .await?;
        Ok(version)
    }

    async fn fetch(&self, http: &reqwest::Client, run: u64, name: &str, arch: &str) -> Result<(String, Vec<u8>), Trouble> {
        let lost = || Trouble::Broken("Vinyl couldn't be downloaded. Check your connection.".into());
        let (version, url) = crate::updater::phone_app(http, arch).await.ok_or_else(lost)?;
        let mut answer = http.get(url).header("User-Agent", "Vinyl-Desktop").timeout(Duration::from_secs(900)).send().await.and_then(|r| r.error_for_status()).map_err(|_| lost())?;
        let total = answer.content_length().unwrap_or(0);
        let mut app = Vec::with_capacity(total as usize);
        while let Some(piece) = answer.chunk().await.map_err(|_| lost())? {
            if !self.current(run) {
                return Err(Trouble::Stopped);
            }
            app.extend_from_slice(&piece);
            if total > 0 {
                self.say(run, name, Stage::Downloading((app.len() as f32 / total as f32 * 100.0).floor() / 100.0));
            }
        }
        if !app.starts_with(b"PK") || (total > 0 && app.len() as u64 != total) {
            return Err(lost());
        }
        Ok((version, app))
    }
}

async fn blocking<T: Send + 'static>(job: impl FnOnce() -> Result<T, Trouble> + Send + 'static) -> Result<T, Trouble> {
    tokio::task::spawn_blocking(job).await.map_err(|e| Trouble::Broken(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_tv_gets_the_app_it_can_run() {
        assert_eq!(arch_for("arm64-v8a,armeabi-v7a,armeabi"), Some("arm64"));
        assert_eq!(arch_for("armeabi-v7a,armeabi"), Some("armeabi"));
        assert_eq!(arch_for("x86_64,x86"), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn the_published_app_reaches_a_pretend_tv() {
        let (port, _got) = adb::tests::pretend_tv(false, true, "arm64-v8a,armeabi-v7a", "Success");
        let folder = std::env::temp_dir().join(format!("vinyl-tv-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let desk = Desk::new(folder.clone(), Arc::new(|| {}));
        desk.clone().send(reqwest::Client::new(), "Sala".into(), format!("127.0.0.1:{port}")).await;
        println!("{:?}", desk.view().job);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
