use super::*;
use std::sync::mpsc::{channel, Receiver, Sender};
use tokio::net::{TcpListener, TcpStream};

const APP: &str = "1585";

#[derive(Debug, PartialEq)]
enum Seen {
    Call(String, String),
    Told(Value),
    Hung,
}

struct Pretend {
    hosts: Hosts,
    seen: Receiver<Seen>,
    kicks: tokio::sync::broadcast::Sender<u16>,
}

fn song(title: &str, start: i64) -> Activity {
    Activity {
        kind: 2,
        details: Some(title.into()),
        state: Some("Randy".into()),
        large_image: Some(format!("https://pictures/{title}.jpg")),
        large_text: None,
        small_image: Some("https://pictures/badge.png".into()),
        small_text: Some("Vinyl".into()),
        start_ms: Some(start),
        end_ms: Some(start + 200_000),
        buttons: vec![("Listen".into(), "https://music/1".into())],
    }
}

async fn serve(mut stream: TcpStream, seen: Sender<Seen>, mut kicks: tokio::sync::broadcast::Receiver<u16>) {
    let mut room = Vec::new();
    loop {
        let split = loop {
            if let Some(at) = room.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            if !matches!(stream.read_buf(&mut room).await, Ok(n) if n > 0) {
                return;
            }
        };
        let head = String::from_utf8_lossy(&room[..split]).to_string();
        let find = |name: &str| head.lines().find_map(|l| l.split_once(": ").filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_string()));
        let long: usize = find("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
        while room.len() < split + long {
            if !matches!(stream.read_buf(&mut room).await, Ok(n) if n > 0) {
                return;
            }
        }
        let body = String::from_utf8_lossy(&room[split..split + long]).to_string();
        room.drain(..split + long);
        let path = head.split(' ').nth(1).unwrap().to_string();
        if let Some(key) = find("sec-websocket-key") {
            let hello = format!("HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: {}\r\n\r\n", agreement(&key));
            stream.write_all(hello.as_bytes()).await.unwrap();
            let mut wire = Wire::new(stream);
            let say = |v: Value| v.to_string();
            wire.send(1, say(json!({ "op": 10, "d": { "heartbeat_interval": 300 } })).as_bytes()).await.unwrap();
            loop {
                tokio::select! {
                    code = kicks.recv() => {
                        wire.send(8, &code.unwrap().to_be_bytes()).await.unwrap();
                        return;
                    }
                    heard = wire.next() => {
                        let Ok(Heard::Words(words)) = heard else {
                            let _ = seen.send(Seen::Hung);
                            return;
                        };
                        let news: Value = serde_json::from_slice(&words).unwrap();
                        match news["op"].as_u64() {
                            Some(1) => wire.send(1, say(json!({ "op": 11 })).as_bytes()).await.unwrap(),
                            Some(2) => {
                                let _ = seen.send(Seen::Call("identify".into(), news["d"]["token"].as_str().unwrap().into()));
                                let ready = say(json!({ "op": 0, "s": 1, "t": "READY", "d": { "filler": "x".repeat(70_000) } })).into_bytes();
                                let (a, b) = ready.split_at(30_000);
                                let mut first = framed(1, a, [1, 2, 3, 4]);
                                first[0] = 1;
                                wire.stream.write_all(&first).await.unwrap();
                                wire.send(9, b"hola").await.unwrap();
                                wire.send(0, b).await.unwrap();
                            }
                            Some(3) => {
                                let _ = seen.send(Seen::Told(news["d"].clone()));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        let (code, reply) = match path.as_str() {
            "/api/oauth2/token" if body.contains("refresh_token=dead") => ("400 Bad Request", json!({ "error": "invalid_grant" })),
            "/api/oauth2/token" => ("200 OK", json!({ "access_token": if body.contains("grant_type=refresh") { "second" } else { "first" }, "refresh_token": "r2", "expires_in": 604_800 })),
            "/api/users/@me" => ("200 OK", json!({ "id": "7", "username": "eddy", "global_name": "Eddy", "avatar": "abc" })),
            "/api/applications/1585/external-assets" => {
                let asked: Value = serde_json::from_str(&body).unwrap();
                ("200 OK", asked["urls"].as_array().unwrap().iter().map(|u| json!({ "url": u, "external_asset_path": format!("external/{}", u.as_str().unwrap().rsplit('/').next().unwrap()) })).collect())
            }
            _ => ("200 OK", json!({})),
        };
        let _ = seen.send(Seen::Call(path, body));
        let reply = reply.to_string();
        stream.write_all(format!("HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}", reply.len()).as_bytes()).await.unwrap();
    }
}

fn pretend() -> Pretend {
    let (tell, seen) = channel();
    let (kicks, _) = tokio::sync::broadcast::channel(4);
    let (at, port) = channel();
    let kick = kicks.clone();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async move {
            let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
            at.send(door.local_addr().unwrap().port()).unwrap();
            while let Ok((stream, _)) = door.accept().await {
                tokio::spawn(serve(stream, tell.clone(), kick.subscribe()));
            }
        });
    });
    let port = port.recv().unwrap();
    Pretend { hosts: Hosts { api: format!("http://127.0.0.1:{port}/api"), gateway: format!("http://127.0.0.1:{port}/live?v=9") }, seen, kicks }
}

impl Pretend {
    fn next(&self) -> Seen {
        self.seen.recv_timeout(Duration::from_secs(8)).expect("discord heard nothing")
    }

    fn told(&self) -> Value {
        loop {
            if let Seen::Told(v) = self.next() {
                return v;
            }
        }
    }
}

fn kept(account: Option<Account>) -> (Keep, Receiver<Option<Account>>) {
    let (tell, saved) = channel();
    (Keep { account, save: Box::new(move |a| tell.send(a.cloned()).unwrap()), changed: Arc::new(|| {}) }, saved)
}

fn known(refresh: &str, expires_at: i64) -> Option<Account> {
    Some(Account { access: "first".into(), refresh: refresh.into(), expires_at, name: "Eddy".into(), picture: None })
}

fn wait(live: &Live, stage: Stage) {
    for _ in 0..200 {
        if live.view().stage == stage {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("{:?} never became {stage:?}", live.view());
}

fn query(page: &str) -> HashMap<String, String> {
    url::Url::parse(page).unwrap().query_pairs().into_owned().collect()
}

#[test]
fn signing_in_brings_the_song_up_and_pausing_takes_it_down() {
    let discord = pretend();
    let (keep, saved) = kept(None);
    let live = Live::start(APP.into(), discord.hosts.clone(), keep);
    live.show(Some(song("Skokka", 1_000_000)));
    let page = live.begin();
    let asked = query(&page);
    assert!(page.starts_with("https://discord.com/oauth2/authorize?") && asked["redirect_uri"] == "discord-1585:/authorize/callback" && asked["code_challenge_method"] == "S256");
    wait(&live, Stage::Waiting);
    live.finish("discord-1585:/authorize/callback?code=stolen&state=wrong");
    live.finish(&format!("discord-1585:/authorize/callback?code=good&state={}", asked["state"]));
    let Seen::Call(path, body) = discord.next() else { panic!() };
    let sent = query(&format!("http://x/?{body}"));
    assert!(path == "/api/oauth2/token" && sent["code"] == "good");
    assert_eq!(asked["code_challenge"], URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, sent["code_verifier"].as_bytes())));
    wait(&live, Stage::In);
    assert_eq!((live.view().name.as_str(), live.view().picture.unwrap().contains("/7/abc.png")), ("Eddy", true));
    assert_eq!(saved.recv().unwrap().unwrap().access, "first");
    let told = discord.told();
    let shown = &told["activities"][0];
    assert_eq!((&shown["name"], &shown["type"], &shown["details"], &shown["application_id"]), (&json!("Vinyl"), &json!(2), &json!("Skokka"), &json!(APP)));
    assert_eq!((&shown["assets"]["large_image"], &shown["assets"]["small_image"]), (&json!("mp:external/Skokka.jpg"), &json!("mp:external/badge.png")));
    assert_eq!((&shown["buttons"], &shown["metadata"]["button_urls"]), (&json!(["Listen"]), &json!(["https://music/1"])));
    live.show(Some(song("Skokka", 1_001_000)));
    live.show(None);
    assert_eq!(discord.told()["activities"], json!([]));
    std::thread::sleep(Duration::from_millis(900));
    live.show(Some(song("Lagrimita", 2_000_000)));
    assert_eq!(discord.told()["activities"][0]["details"], json!("Lagrimita"));
    live.leave();
    wait(&live, Stage::Out);
    assert_eq!(saved.recv().unwrap(), None);
    assert_eq!(discord.told()["activities"], json!([]));
    let rest: Vec<Seen> = (0..3).map(|_| discord.next()).collect();
    assert_eq!(rest.iter().filter(|s| matches!(s, Seen::Call(path, _) if path.ends_with("/revoke"))).count(), 2, "{rest:?}");
}

#[test]
fn it_comes_back_after_being_cut_and_renews_a_refused_key() {
    let discord = pretend();
    let (keep, saved) = kept(known("r1", 0));
    let live = Live::start(APP.into(), discord.hosts.clone(), keep);
    live.show(Some(song("Dualingo", 1_000_000)));
    discord.told();
    discord.kicks.send(REFUSED).unwrap();
    assert_eq!(saved.recv_timeout(Duration::from_secs(5)).unwrap().unwrap().access, "second");
    let mut names = Vec::new();
    loop {
        match discord.next() {
            Seen::Call(path, body) if path == "identify" => names.push(body),
            Seen::Told(v) => {
                assert_eq!(v["activities"][0]["details"], json!("Dualingo"));
                break;
            }
            _ => {}
        }
    }
    assert_eq!(names, ["Bearer second"]);
}

#[test]
fn a_dead_sign_in_is_forgotten() {
    let discord = pretend();
    let (keep, saved) = kept(known("dead", now_ms() + 1000));
    let live = Live::start(APP.into(), discord.hosts.clone(), keep);
    live.show(Some(song("Skokka", 1_000_000)));
    wait(&live, Stage::Expired);
    assert!(saved.recv().unwrap().is_none() && !live.signed.load(Ordering::Acquire));
}

#[test]
fn fast_changes_stay_under_discords_limit() {
    let discord = pretend();
    let (keep, _saved) = kept(known("r1", 0));
    let live = Live::start(APP.into(), discord.hosts.clone(), keep);
    for i in 0..12 {
        live.show(Some(song(&format!("Song{i}"), 1_000_000)));
        std::thread::sleep(Duration::from_millis(150));
    }
    let mut told = 0;
    while let Ok(seen) = discord.seen.recv_timeout(Duration::from_millis(700)) {
        told += usize::from(matches!(seen, Seen::Told(_)));
    }
    assert!((1..=BURST).contains(&told), "{told}");
}

#[test]
fn frames_of_every_size_arrive_whole() {
    for long in [0usize, 5, 125, 126, 65_535, 65_536, 90_000] {
        let body: Vec<u8> = (0..long).map(|i| i as u8).collect();
        let whole = framed(1, &body, [9, 8, 7, 6]);
        let mut inbox = whole[..whole.len() - 1].to_vec();
        assert!(frame(&mut inbox).unwrap().is_none());
        inbox.push(whole[whole.len() - 1]);
        inbox.extend([0x89, 0]);
        let got = frame(&mut inbox).unwrap().unwrap();
        assert!(got.last && got.op == 1 && got.body == body && inbox == [0x89, 0]);
    }
    assert_eq!(frame(&mut vec![0x81, 127, 0, 0, 1, 0, 0, 0, 0, 0]).err(), Some(1009));
}

#[test]
#[ignore]
fn the_real_door_says_hello() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let mut worker = Worker::new(APP.into(), Hosts::default(), Keep::default(), Arc::default(), Arc::default(), Arc::default());
        worker.open().await;
        let Ok(Heard::Words(words)) = worker.session.unwrap().wire.next().await else { panic!() };
        let hello: Value = serde_json::from_slice(&words).unwrap();
        assert!(hello["op"] == 10 && hello["d"]["heartbeat_interval"].as_u64().unwrap() > 1000, "{hello}");
    });
}
