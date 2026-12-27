use super::discord::{activity_json, Activity};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::time::{sleep_until, timeout, Instant};

const SCOPES: &str = "openid identify sdk.social_layer_presence";
const PAGE: &str = "https://discord.com/oauth2/authorize";
const PATIENCE: Duration = Duration::from_secs(15 * 60);
const CALL: Duration = Duration::from_secs(15);
const HELLO: Duration = Duration::from_secs(20);
const LINGER: Duration = Duration::from_secs(30);
const AGAIN: Duration = Duration::from_secs(60);
const FAR: Duration = Duration::from_secs(3600);
const WINDOW: Duration = Duration::from_secs(20);
const BURST: usize = 4;
const DRIFT: i64 = 2500;
const EARLY: i64 = 10 * 60 * 1000;
const BIGGEST: usize = 32 << 20;
const BACKOFF: [u64; 5] = [2, 5, 15, 30, 60];
const REFUSED: u16 = 4004;
const CAPABILITIES: u32 = 1 << 4 | 1 << 5 | 1 << 12 | 1 << 16;
const INTENTS: u32 = 1 << 12 | 1 << 18 | 1 << 19 | 1 << 22 | 1 << 27 | 1 << 28 | 1 << 29;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    access: String,
    refresh: String,
    expires_at: i64,
    pub name: String,
    pub picture: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Out,
    Waiting,
    Finishing,
    In,
    Trouble,
    Expired,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub stage: Stage,
    pub name: String,
    pub picture: Option<String>,
}

#[derive(Clone)]
pub struct Hosts {
    pub api: String,
    pub gateway: String,
}

impl Default for Hosts {
    fn default() -> Self {
        Self { api: "https://discord.com/api/v10".into(), gateway: "https://gateway.discord.gg/?v=9&encoding=json".into() }
    }
}

pub struct Keep {
    pub account: Option<Account>,
    pub save: Box<dyn Fn(Option<&Account>) + Send>,
    pub changed: Arc<dyn Fn() + Send + Sync>,
}

impl Default for Keep {
    fn default() -> Self {
        Self { account: None, save: Box::new(|_| {}), changed: Arc::new(|| {}) }
    }
}

enum Order {
    Show(Option<Activity>),
    Begin(Pending),
    Cancel,
    Finish(String),
    Leave,
}

struct Pending {
    state: String,
    verifier: String,
    at: Instant,
}

pub struct Live {
    app: String,
    orders: UnboundedSender<Order>,
    view: Arc<Mutex<View>>,
    pub signed: Arc<AtomicBool>,
    pub status: Arc<AtomicU8>,
}

pub fn scheme(app: &str) -> String {
    format!("discord-{app}")
}

fn redirect(app: &str) -> String {
    format!("{}:/authorize/callback", scheme(app))
}

fn secret(bytes: usize) -> String {
    let mut room = vec![0u8; bytes];
    if SystemRandom::new().fill(&mut room).is_err() {
        room = uuid::Uuid::new_v4().into_bytes().into_iter().chain(uuid::Uuid::new_v4().into_bytes()).collect();
    }
    URL_SAFE_NO_PAD.encode(room)
}

fn page(app: &str, state: &str, verifier: &str) -> String {
    let challenge = URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()));
    let back = redirect(app);
    let asks = [("client_id", app), ("response_type", "code"), ("redirect_uri", &back), ("scope", SCOPES), ("state", state), ("code_challenge", &challenge), ("code_challenge_method", "S256")];
    url::Url::parse_with_params(PAGE, asks).map(String::from).unwrap_or_default()
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

impl Live {
    pub fn start(app: String, hosts: Hosts, keep: Keep) -> Self {
        let (orders, inbox) = unbounded_channel();
        let view = Arc::new(Mutex::new(View::default()));
        let signed = Arc::new(AtomicBool::new(keep.account.is_some()));
        let status = Arc::new(AtomicU8::new(0));
        let worker = Worker::new(app.clone(), hosts, keep, view.clone(), signed.clone(), status.clone());
        worker.tell_stage(if worker.account.is_some() { Stage::In } else { Stage::Out });
        let _ = std::thread::Builder::new().name("vinyl-discord-live".into()).spawn(move || {
            if let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
                runtime.block_on(worker.run(inbox));
            }
        });
        Self { app, orders, view, signed, status }
    }

    pub fn show(&self, activity: Option<Activity>) {
        let _ = self.orders.send(Order::Show(activity));
    }

    pub fn begin(&self) -> String {
        let (state, verifier) = (secret(24), secret(48));
        let page = page(&self.app, &state, &verifier);
        let _ = self.orders.send(Order::Begin(Pending { state, verifier, at: Instant::now() }));
        page
    }

    pub fn cancel(&self) {
        let _ = self.orders.send(Order::Cancel);
    }

    pub fn finish(&self, link: &str) {
        let _ = self.orders.send(Order::Finish(link.to_string()));
    }

    pub fn leave(&self) {
        let _ = self.orders.send(Order::Leave);
    }

    pub fn view(&self) -> View {
        self.view.lock().map(|v| v.clone()).unwrap_or_default()
    }
}

struct Session {
    wire: Wire<reqwest::Upgraded>,
    seq: Option<i64>,
    ready: bool,
    opened: Instant,
    every: Option<Duration>,
    beat: Instant,
    answered: bool,
}

struct Worker {
    app: String,
    hosts: Hosts,
    http: reqwest::Client,
    door: reqwest::Client,
    account: Option<Account>,
    save: Box<dyn Fn(Option<&Account>) + Send>,
    changed: Arc<dyn Fn() + Send + Sync>,
    view: Arc<Mutex<View>>,
    signed: Arc<AtomicBool>,
    status: Arc<AtomicU8>,
    pending: Option<Pending>,
    wanted: Option<Activity>,
    sent: Option<Option<Activity>>,
    session: Option<Session>,
    fails: usize,
    retry: Instant,
    renewal: Instant,
    pictures: HashMap<String, Option<String>>,
    again: Option<Instant>,
    rest: Option<Instant>,
    sends: VecDeque<Instant>,
}

fn alike(a: &Activity, b: &Activity) -> bool {
    let near = |a: Option<i64>, b: Option<i64>| match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() < DRIFT,
        (a, b) => a == b,
    };
    let plain = |a: &Activity| Activity { start_ms: None, end_ms: None, ..a.clone() };
    plain(a) == plain(b) && near(a.start_ms, b.start_ms) && near(a.end_ms, b.end_ms)
}

fn shown(app: &str, activity: &Activity, picture: impl Fn(&str) -> Option<String>) -> Value {
    let asset = |link: &Option<String>| link.as_deref().and_then(&picture);
    let mut v = activity_json(&Activity { large_image: asset(&activity.large_image), small_image: asset(&activity.small_image), ..activity.clone() });
    v["name"] = json!("Vinyl");
    v["application_id"] = json!(app);
    if let Some(all) = v.as_object_mut() {
        all.remove("instance");
    }
    if !activity.buttons.is_empty() {
        let two = || activity.buttons.iter().take(2);
        v["buttons"] = two().map(|(label, _)| json!(label)).collect();
        v["metadata"] = json!({ "button_urls": two().map(|(_, link)| json!(link)).collect::<Vec<_>>() });
    }
    v
}

enum Refresh {
    Kept,
    Gone,
}

impl Worker {
    fn new(app: String, hosts: Hosts, keep: Keep, view: Arc<Mutex<View>>, signed: Arc<AtomicBool>, status: Arc<AtomicU8>) -> Self {
        let now = Instant::now();
        Self {
            app,
            hosts,
            http: reqwest::Client::builder().timeout(CALL).build().unwrap_or_default(),
            door: reqwest::Client::builder().http1_only().connect_timeout(CALL).build().unwrap_or_default(),
            account: keep.account,
            save: keep.save,
            changed: keep.changed,
            view,
            signed,
            status,
            pending: None,
            wanted: None,
            sent: None,
            session: None,
            fails: 0,
            retry: now,
            renewal: now,
            pictures: HashMap::new(),
            again: None,
            rest: None,
            sends: VecDeque::new(),
        }
    }

    fn tell_stage(&self, stage: Stage) {
        self.signed.store(self.account.is_some(), Ordering::Release);
        if let Ok(mut view) = self.view.lock() {
            let account = self.account.clone().unwrap_or_default();
            *view = View { stage, name: account.name, picture: account.picture };
        }
        (self.changed)();
    }

    fn tell_status(&self, status: u8) {
        if self.status.swap(status, Ordering::AcqRel) != status {
            (self.changed)();
        }
    }

    async fn run(mut self, mut inbox: UnboundedReceiver<Order>) {
        loop {
            let until = self.drive().await;
            let session = &mut self.session;
            let heard = async {
                match session.as_mut() {
                    Some(s) => s.wire.next().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                order = inbox.recv() => {
                    let Some(order) = order else { return self.close().await };
                    self.take(order).await;
                    while let Ok(order) = inbox.try_recv() {
                        self.take(order).await;
                    }
                }
                heard = heard => self.hear(heard).await,
                _ = sleep_until(until) => {}
            }
        }
    }

    async fn take(&mut self, order: Order) {
        match order {
            Order::Show(activity) => self.wanted = activity,
            Order::Begin(pending) => {
                self.pending = Some(pending);
                self.tell_stage(Stage::Waiting);
            }
            Order::Cancel => {
                self.pending = None;
                self.tell_stage(if self.account.is_some() { Stage::In } else { Stage::Out });
            }
            Order::Finish(link) => self.finish(&link).await,
            Order::Leave => self.leave().await,
        }
    }

    async fn finish(&mut self, link: &str) {
        let given: HashMap<String, String> = url::Url::parse(link).map(|u| u.query_pairs().into_owned().collect()).unwrap_or_default();
        let fits = |p: &Pending| p.at.elapsed() < PATIENCE && given.get("state") == Some(&p.state);
        if !self.pending.as_ref().is_some_and(fits) {
            return;
        }
        let Some(pending) = self.pending.take() else { return };
        let Some(code) = given.get("code") else { return self.tell_stage(if given.get("error").is_some_and(|e| e == "access_denied") { Stage::Out } else { Stage::Trouble }) };
        self.tell_stage(Stage::Finishing);
        let back = redirect(&self.app);
        let asks = [("client_id", self.app.as_str()), ("grant_type", "authorization_code"), ("code", code), ("redirect_uri", &back), ("code_verifier", &pending.verifier)];
        let made = match self.ask("/oauth2/token", &asks).await {
            Ok((200, body)) => Account::default().with(&body),
            _ => None,
        };
        let Some(mut account) = made else { return self.tell_stage(Stage::Trouble) };
        self.meet(&mut account).await;
        (self.save)(Some(&account));
        self.account = Some(account);
        self.drop_session();
        (self.fails, self.retry) = (0, Instant::now());
        self.tell_stage(Stage::In);
    }

    async fn ask(&self, path: &str, fields: &[(&str, &str)]) -> Result<(u16, Value), String> {
        let reply = self.http.post(format!("{}{path}", self.hosts.api)).form(fields).send().await.map_err(|e| e.to_string())?;
        let code = reply.status().as_u16();
        Ok((code, reply.json().await.unwrap_or(Value::Null)))
    }

    async fn meet(&self, account: &mut Account) {
        let Ok(reply) = self.http.get(format!("{}/users/@me", self.hosts.api)).bearer_auth(&account.access).send().await else { return };
        let Ok(me) = reply.json::<Value>().await else { return };
        let words = |key: &str| me[key].as_str().filter(|w| !w.is_empty());
        account.name = words("global_name").or(words("username")).unwrap_or("Discord").to_string();
        account.picture = words("id").zip(words("avatar")).map(|(id, face)| format!("https://cdn.discordapp.com/avatars/{id}/{face}.png?size=128"));
    }

    async fn renew(&mut self) -> Refresh {
        let Some(account) = self.account.clone() else { return Refresh::Gone };
        self.renewal = Instant::now() + AGAIN;
        let asks = [("client_id", self.app.as_str()), ("grant_type", "refresh_token"), ("refresh_token", account.refresh.as_str())];
        match self.ask("/oauth2/token", &asks).await {
            Ok((200, body)) => {
                if let Some(fresh) = account.with(&body) {
                    (self.save)(Some(&fresh));
                    self.account = Some(fresh);
                }
                Refresh::Kept
            }
            Ok((400 | 401, body)) if body["error"] == "invalid_grant" => {
                self.account = None;
                (self.save)(None);
                self.drop_session();
                self.tell_status(0);
                self.tell_stage(Stage::Expired);
                Refresh::Gone
            }
            _ => Refresh::Kept,
        }
    }

    async fn leave(&mut self) {
        self.close().await;
        self.pending = None;
        let gone = self.account.take();
        (self.save)(None);
        self.tell_status(0);
        self.tell_stage(Stage::Out);
        let Some(account) = gone else { return };
        for (token, kind) in [(&account.refresh, "refresh_token"), (&account.access, "access_token")] {
            let _ = self.ask("/oauth2/token/revoke", &[("client_id", &self.app), ("token", token), ("token_type_hint", kind)]).await;
        }
    }

    fn drop_session(&mut self) {
        self.session = None;
        self.sent = None;
        self.rest = None;
        self.again = None;
    }

    async fn close(&mut self) {
        if self.session.as_ref().is_some_and(|s| s.ready) && self.sent.as_ref().is_some_and(Option::is_some) {
            self.publish(None).await;
        }
        if let Some(session) = self.session.as_mut() {
            let _ = session.wire.send(8, &1000u16.to_be_bytes()).await;
        }
        self.drop_session();
    }

    async fn lost(&mut self, code: u16) {
        self.drop_session();
        self.retry = Instant::now() + Duration::from_secs(BACKOFF[self.fails.min(BACKOFF.len() - 1)]);
        self.fails += 1;
        self.tell_status(1);
        if code == REFUSED {
            self.renew().await;
        }
    }

    async fn say(&mut self, op: u8, d: Value) -> bool {
        let Some(session) = self.session.as_mut() else { return false };
        session.wire.send(1, json!({ "op": op, "d": d }).to_string().as_bytes()).await.is_ok()
    }

    async fn publish(&mut self, activity: Option<Value>) -> bool {
        self.sends.push_back(Instant::now());
        self.say(3, json!({ "since": null, "activities": activity.into_iter().collect::<Vec<_>>(), "status": "online", "afk": false })).await
    }

    async fn beat(&mut self) -> bool {
        let seq = self.session.as_ref().and_then(|s| s.seq);
        self.say(1, json!(seq)).await
    }

    async fn hear(&mut self, heard: Result<Heard, u16>) {
        let words = match heard {
            Err(code) => return self.lost(code).await,
            Ok(Heard::Ping(echo)) => {
                if let Some(session) = self.session.as_mut() {
                    let _ = session.wire.send(10, &echo).await;
                }
                return;
            }
            Ok(Heard::Words(words)) => words,
        };
        #[derive(Deserialize)]
        struct News {
            op: u8,
            s: Option<i64>,
            t: Option<String>,
            d: Option<Value>,
        }
        let Ok(news) = serde_json::from_slice::<News>(&words) else { return };
        let Some(session) = self.session.as_mut() else { return };
        session.seq = news.s.or(session.seq);
        match news.op {
            10 => {
                let every = Duration::from_millis(news.d.and_then(|d| d["heartbeat_interval"].as_u64()).unwrap_or(41_250).max(100));
                let first = every.mul_f32(f32::from(uuid::Uuid::new_v4().into_bytes()[0]) / 255.0);
                (session.every, session.beat) = (Some(every), Instant::now() + first);
                let token = format!("Bearer {}", self.account.as_ref().map_or("", |a| &a.access));
                let me = json!({ "token": token, "capabilities": CAPABILITIES, "intents": INTENTS, "properties": { "os": std::env::consts::OS, "browser": "Vinyl", "device": "Vinyl" } });
                if !self.say(2, me).await {
                    self.lost(0).await;
                }
            }
            11 => session.answered = true,
            1 => {
                self.beat().await;
            }
            7 | 9 => self.lost(0).await,
            0 if news.t.as_deref() == Some("READY") => {
                session.ready = true;
                self.fails = 0;
            }
            _ => {}
        }
    }

    async fn open(&mut self) {
        let key = STANDARD.encode(uuid::Uuid::new_v4().into_bytes());
        let ask = self.door.get(&self.hosts.gateway).header("Connection", "Upgrade").header("Upgrade", "websocket").header("Sec-WebSocket-Version", "13").header("Sec-WebSocket-Key", &key);
        let opened = timeout(HELLO, async {
            let reply = ask.send().await.ok()?;
            let agreed = reply.status().as_u16() == 101 && reply.headers().get("sec-websocket-accept").is_some_and(|a| a.as_bytes() == agreement(&key).as_bytes());
            if agreed { reply.upgrade().await.ok() } else { None }
        });
        match opened.await.ok().flatten() {
            Some(stream) => {
                let now = Instant::now();
                self.session = Some(Session { wire: Wire::new(stream), seq: None, ready: false, opened: now, every: None, beat: now, answered: true });
            }
            None => self.lost(0).await,
        }
    }

    async fn learn(&mut self, links: Vec<String>) {
        let asked = json!({ "urls": links });
        for turn in 0..2 {
            let Some(account) = &self.account else { return };
            let ask = self.http.post(format!("{}/applications/{}/external-assets", self.hosts.api, self.app)).bearer_auth(&account.access).json(&asked);
            let Ok(reply) = ask.send().await else { return };
            match reply.status().as_u16() {
                401 if turn == 0 => {
                    self.renew().await;
                }
                200..=299 => {
                    let Ok(Value::Array(found)) = reply.json::<Value>().await else { return };
                    if self.pictures.len() > 256 {
                        self.pictures.clear();
                    }
                    for (i, link) in links.into_iter().enumerate() {
                        let path = found.get(i).and_then(|f| f["external_asset_path"].as_str()).map(|p| format!("mp:{p}"));
                        self.pictures.insert(link, path);
                    }
                    return;
                }
                _ => return,
            }
        }
    }

    async fn update(&mut self, activity: Activity) {
        let links: Vec<String> = [&activity.large_image, &activity.small_image].into_iter().flatten().cloned().collect();
        let unknown: Vec<String> = links.iter().filter(|l| !self.pictures.contains_key(*l)).cloned().collect();
        if !unknown.is_empty() {
            self.learn(unknown).await;
        }
        if self.session.is_none() {
            return;
        }
        let whole = links.iter().all(|l| self.pictures.contains_key(l));
        let told = shown(&self.app, &activity, |link| self.pictures.get(link).cloned().flatten());
        if self.publish(Some(told)).await {
            self.sent = Some(Some(activity));
            self.again = (!whole).then(|| Instant::now() + AGAIN);
            self.tell_status(2);
        } else {
            self.lost(0).await;
        }
    }

    async fn drive(&mut self) -> Instant {
        let now = Instant::now();
        let mut wake = now + FAR;
        if self.account.is_none() {
            self.drop_session();
            return wake;
        }
        let busy = self.wanted.is_some() || self.session.is_some();
        if busy && now >= self.renewal && self.account.as_ref().is_some_and(|a| a.expires_at > 0 && a.expires_at - now_ms() < EARLY) && matches!(self.renew().await, Refresh::Gone) {
            return wake;
        }
        if let Some(session) = self.session.as_mut() {
            if !session.ready && session.opened.elapsed() > HELLO {
                self.lost(0).await;
            } else if session.every.is_some() && now >= session.beat {
                let alive = std::mem::replace(&mut session.answered, false);
                session.beat = now + session.every.unwrap_or(FAR);
                if !alive || !self.beat().await {
                    self.lost(0).await;
                }
            }
        }
        if let Some(session) = &self.session {
            wake = wake.min(if session.ready { session.beat } else { session.opened + HELLO + Duration::from_millis(50) });
            if session.every.is_some() {
                wake = wake.min(session.beat);
            }
        }
        let ready = self.session.as_ref().is_some_and(|s| s.ready);
        match self.wanted.clone() {
            None => {
                self.tell_status(0);
                if ready && self.sent.as_ref().is_some_and(Option::is_some) {
                    if self.publish(None).await {
                        self.sent = Some(None);
                    } else {
                        self.lost(0).await;
                    }
                }
                if self.session.is_some() {
                    let rest = *self.rest.get_or_insert(now + LINGER);
                    if now >= rest {
                        self.close().await;
                    }
                    wake = wake.min(rest);
                }
            }
            Some(wanted) => {
                self.rest = None;
                if self.session.is_none() {
                    self.tell_status(1);
                    if now < self.retry {
                        return wake.min(self.retry);
                    }
                    self.open().await;
                    return Instant::now() + if self.session.is_some() { HELLO } else { Duration::ZERO };
                }
                if self.again.is_some_and(|at| now >= at) {
                    (self.again, self.sent) = (None, None);
                }
                wake = self.again.map_or(wake, |at| wake.min(at));
                let same = matches!(&self.sent, Some(Some(sent)) if alike(sent, &wanted));
                if ready && !same {
                    while self.sends.front().is_some_and(|at| now.duration_since(*at) > WINDOW) {
                        self.sends.pop_front();
                    }
                    match self.sends.front().filter(|_| self.sends.len() >= BURST) {
                        Some(first) => wake = wake.min(*first + WINDOW + Duration::from_millis(50)),
                        None => self.update(wanted).await,
                    }
                }
            }
        }
        wake
    }
}

impl Account {
    fn with(&self, body: &Value) -> Option<Self> {
        let access = body["access_token"].as_str()?.to_string();
        let lasts = body["expires_in"].as_i64().unwrap_or(0);
        let refresh = body["refresh_token"].as_str().unwrap_or(&self.refresh).to_string();
        Some(Self { access, refresh, expires_at: if lasts > 0 { now_ms() + lasts * 1000 } else { 0 }, ..self.clone() })
    }
}

fn agreement(key: &str) -> String {
    let words = format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    STANDARD.encode(ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, words.as_bytes()))
}

#[derive(Debug, PartialEq)]
enum Heard {
    Words(Vec<u8>),
    Ping(Vec<u8>),
}

struct Wire<S> {
    stream: S,
    inbox: Vec<u8>,
    whole: Vec<u8>,
}

struct Frame {
    last: bool,
    op: u8,
    body: Vec<u8>,
}

fn frame(inbox: &mut Vec<u8>) -> Result<Option<Frame>, u16> {
    let Some(head) = inbox.first_chunk::<2>() else { return Ok(None) };
    let (last, op, masked, short) = (head[0] & 0x80 != 0, head[0] & 0x0f, head[1] & 0x80 != 0, usize::from(head[1] & 0x7f));
    let wide = match short {
        126 => 2,
        127 => 8,
        _ => 0,
    };
    let start = 2 + wide + if masked { 4 } else { 0 };
    if inbox.len() < start {
        return Ok(None);
    }
    let long = if wide == 0 { short } else { inbox[2..2 + wide].iter().fold(0usize, |n, b| n << 8 | usize::from(*b)) };
    if long > BIGGEST {
        return Err(1009);
    }
    if inbox.len() < start + long {
        return Ok(None);
    }
    let mut body = inbox[start..start + long].to_vec();
    if masked {
        let mask = &inbox[start - 4..start];
        body.iter_mut().enumerate().for_each(|(i, b)| *b ^= mask[i % 4]);
    }
    inbox.drain(..start + long);
    Ok(Some(Frame { last, op, body }))
}

fn framed(op: u8, body: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut out = vec![0x80 | op];
    match body.len() {
        n if n < 126 => out.push(0x80 | n as u8),
        n if n < 65536 => {
            out.push(0x80 | 126);
            out.extend((n as u16).to_be_bytes());
        }
        n => {
            out.push(0x80 | 127);
            out.extend((n as u64).to_be_bytes());
        }
    }
    out.extend(mask);
    out.extend(body.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    out
}

impl<S: AsyncRead + AsyncWrite + Unpin> Wire<S> {
    fn new(stream: S) -> Self {
        Self { stream, inbox: Vec::new(), whole: Vec::new() }
    }

    async fn next(&mut self) -> Result<Heard, u16> {
        loop {
            while let Some(frame) = frame(&mut self.inbox)? {
                match frame.op {
                    0..=2 => {
                        self.whole.extend(frame.body);
                        if self.whole.len() > BIGGEST {
                            return Err(1009);
                        }
                        if frame.last {
                            return Ok(Heard::Words(std::mem::take(&mut self.whole)));
                        }
                    }
                    8 => return Err(frame.body.first_chunk::<2>().map_or(1005, |c| u16::from_be_bytes(*c))),
                    9 => return Ok(Heard::Ping(frame.body)),
                    _ => {}
                }
            }
            if !matches!(self.stream.read_buf(&mut self.inbox).await, Ok(n) if n > 0) {
                return Err(1006);
            }
        }
    }

    async fn send(&mut self, op: u8, body: &[u8]) -> Result<(), ()> {
        let [a, b, c, d, ..] = uuid::Uuid::new_v4().into_bytes();
        let out = framed(op, body, [a, b, c, d]);
        let done = async {
            self.stream.write_all(&out).await?;
            self.stream.flush().await
        };
        timeout(CALL, done).await.ok().and_then(Result::ok).ok_or(())
    }
}

#[cfg(test)]
#[path = "discord_live_tests.rs"]
mod tests;
