use super::shared::{body, plan, Shared, Side};
use super::{now_ms, LinkHub, LiveDevice};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const FILE: &str = "Shared.json";
const WAIT: u64 = 20;
const REST: Duration = Duration::from_secs(2);
const TRIES: u32 = 4;

pub(super) fn load(folder: &Path) -> HashMap<String, Shared> {
    std::fs::read(folder.join(FILE)).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

impl LinkHub {
    pub(super) async fn shares(&self, id: &str) -> Option<LiveDevice> {
        let on = self.store.read().await.devices.iter().any(|d| d.id == id && d.mirror_library);
        self.live_device(id).await.filter(|live| on && live.lists && live.mirror != Some(false))
    }

    pub(super) async fn shares_lists_with(&self, id: &str) -> bool {
        self.shared.lock().await.get(id).is_some_and(|s| s.begun)
    }

    pub(super) async fn apart_there(&self, id: &str) -> Vec<String> {
        self.shared.lock().await.get(id).map(|s| s.apart.clone()).unwrap_or_default()
    }

    pub(super) async fn forget_shared(&self, id: &str) {
        let mut all = self.shared.lock().await;
        if all.remove(id).is_some() {
            self.keep_shared(&all);
        }
        self.share_marks.lock().await.remove(id);
    }

    pub(crate) async fn starting_over<T>(&self, change: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
        let _turn = self.sharing.lock().await;
        let done = change.await?;
        let mut all = self.shared.lock().await;
        all.clear();
        self.keep_shared(&all);
        for (done, _) in self.share_marks.lock().await.values_mut() {
            done.clear();
        }
        Ok(done)
    }

    fn keep_shared(&self, all: &HashMap<String, Shared>) {
        let saved = serde_json::to_vec(all).map_err(|e| e.to_string()).and_then(|raw| crate::storage::atomic_write(&self.library.data_dir().join(FILE), &raw).map_err(|e| e.to_string()));
        if let Err(why) = saved {
            self.note(format!("shared lists weren't saved: {why}"));
        }
    }

    pub(super) async fn share_tick(self: &Arc<Self>) {
        let ids: Vec<String> = self.store.read().await.devices.iter().filter(|d| d.kind != "tv" && d.kind != super::KIND).map(|d| d.id.clone()).collect();
        for id in ids {
            if self.shares(&id).await.is_none() {
                continue;
            }
            if self.listening.lock().await.insert(id.clone()) {
                let hub = self.clone();
                tokio::spawn(async move {
                    hub.listen(&id).await;
                    hub.listening.lock().await.remove(&id);
                });
                continue;
            }
            let mark = self.library.shared_mark().await;
            let before = self.share_marks.lock().await.get(&id).cloned();
            if before.is_some_and(|(done, seen)| done != mark && seen == mark) {
                let hub = self.clone();
                tokio::spawn(async move {
                    if let Err(why) = hub.share_now(&id).await {
                        hub.note(format!("shared lists: {why}"));
                    }
                });
            } else if let Some((_, seen)) = self.share_marks.lock().await.get_mut(&id) {
                *seen = mark;
            }
        }
    }

    async fn listen(self: &Arc<Self>, id: &str) {
        let mut known = String::new();
        let mut failed = 0;
        while failed < TRIES {
            let Some(live) = self.shares(id).await else { return };
            let heard = match self.ask_lists(&live, &known, WAIT).await {
                Ok(None) => {
                    failed = 0;
                    continue;
                }
                Ok(Some(side)) => {
                    let mark = side.mark.clone();
                    self.share_with(&live, side).await.map(|_| mark)
                }
                Err(why) => Err(why),
            };
            match heard {
                Ok(mark) => (known, failed) = (mark, 0),
                Err(why) => {
                    failed += 1;
                    self.note(format!("shared lists with {id}: {why}"));
                    tokio::time::sleep(REST).await;
                }
            }
        }
    }

    pub(super) async fn share_now(&self, id: &str) -> Result<(), String> {
        let Some(live) = self.shares(id).await else { return Ok(()) };
        let Ok(_turn) = self.sharing.try_lock() else { return Ok(()) };
        let side = self.ask_lists(&live, "", 0).await?.ok_or("nothing came back")?;
        self.share_side(&live, side).await
    }

    async fn share_with(&self, live: &LiveDevice, side: Side) -> Result<(), String> {
        let _turn = self.sharing.lock().await;
        self.share_side(live, side).await
    }

    async fn ask_lists(&self, live: &LiveDevice, known: &str, wait: u64) -> Result<Option<Side>, String> {
        let url = format!("{}/lists?known={known}&wait={wait}", live.base());
        let answer = self.signed(&self.client, url, (&live.id, &live.key), None).timeout(Duration::from_secs(wait + 20)).send().await.map_err(|e| e.without_url().to_string())?;
        if !answer.status().is_success() {
            return Err(format!("answered {}", answer.status().as_u16()));
        }
        let answer: Value = answer.json().await.map_err(|e| e.without_url().to_string())?;
        if answer.get("same").and_then(Value::as_bool) == Some(true) {
            return Ok(None);
        }
        Side::from_phone(&answer, &live.id).map(Some).ok_or_else(|| "unreadable lists".to_string())
    }

    async fn share_side(&self, live: &LiveDevice, mut there: Side) -> Result<(), String> {
        let base = self.shared.lock().await.get(&live.id).cloned().unwrap_or_default();
        if !base.begun && !self.shared.lock().await.contains_key(&live.id) {
            self.library.keep_copy("Library.antes-de-compartir.json").await?;
        }
        let mut here = self.library.shared_side().await;
        here.files &= self.store.read().await.devices.iter().any(|d| d.id == live.id && d.stream_local);
        here.came = crate::import::later::found_in(&self.library.data_dir());
        there.files = live.stream != Some(false);
        let made = plan(base.clone(), &here, &there, now_ms());
        let mut next = made.next;
        let mut refused = std::collections::HashSet::new();
        if !made.here.is_empty() {
            refused = self.library.apply_shared(&made.here).await?;
            self.emit("library://changed", Value::Null);
        }
        if !made.there.is_empty() {
            let answer = self.signed(&self.client, format!("{}/lists", live.base()), (&live.id, &live.key), Some(&body(&made.there))).timeout(Duration::from_secs(60)).send().await.map_err(|e| e.without_url().to_string())?;
            if !answer.status().is_success() {
                return Err(format!("didn't take the lists ({})", answer.status().as_u16()));
            }
            let answer: Value = answer.json().await.map_err(|e| e.without_url().to_string())?;
            for (key, id) in answer.get("made").and_then(Value::as_object).into_iter().flatten() {
                if let Some(pair) = next.lists.iter_mut().find(|p| p.here == *key && p.there.is_empty()) {
                    pair.there = id.as_str().unwrap_or_default().to_string();
                }
            }
            refused.extend(answer.get("refused").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string));
        }
        let old = |id: &str| base.lists.iter().find(|p| p.here == id || p.there == id).cloned();
        next.lists = next.lists.into_iter().filter_map(|pair| if refused.contains(&pair.here) || refused.contains(&pair.there) { old(&pair.here) } else { Some(pair) }).filter(|p| !p.there.is_empty()).collect();
        for id in made.here.drops.iter().chain(&made.there.drops).map(|(id, _)| id).filter(|id| refused.contains(*id)) {
            next.lists.extend(old(id));
        }
        {
            let mut all = self.shared.lock().await;
            if all.get(&live.id) != Some(&next) {
                all.insert(live.id.clone(), next);
                self.keep_shared(&all);
            }
        }
        let done = if made.here.is_empty() && refused.is_empty() { here.mark } else { String::new() };
        self.share_marks.lock().await.insert(live.id.clone(), (done.clone(), done));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::PairedDevice;
    use super::*;
    use crate::library::Library;
    use crate::local::LocalMusic;
    use crate::youtube::models::{ArtistRef, SongItem};
    use serde_json::json;
    use std::time::Instant;

    fn song(id: &str, title: &str) -> SongItem {
        SongItem { id: id.into(), title: title.into(), artists: vec![ArtistRef { name: "Feid".into(), id: None }], album: None, duration: Some(200), thumbnail: String::new(), explicit: false, music_video_type: None, source: None }
    }

    struct Phone(String, reqwest::Client);

    impl Phone {
        async fn run(&self, sql: &str) {
            let answer: Value = self.1.post(format!("{}/sql", self.0)).body(sql.to_string()).send().await.unwrap().json().await.unwrap();
            assert!(answer.get("error").is_none(), "{answer}");
        }

        async fn one(&self, sql: &str) -> Vec<String> {
            let answer: Value = self.1.post(format!("{}/ask", self.0)).body(sql.to_string()).send().await.unwrap().json().await.unwrap();
            answer["rows"].as_array().unwrap_or_else(|| panic!("{answer}")).iter().map(|r| r["v"].to_string().trim_matches('"').to_string()).collect()
        }

        async fn list(&self, name: &str) -> Vec<String> {
            self.one(&format!("SELECT m.songId AS v FROM playlist_song_map m JOIN playlist p ON p.id = m.playlistId WHERE p.name = '{name}' ORDER BY m.position")).await
        }
    }

    async fn until(what: &str, mut ready: impl AsyncFnMut() -> bool) {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(15) {
            if ready().await {
                println!("{what}: {:.1}s", begun.elapsed().as_secs_f32());
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{what}");
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn a_real_phone_and_this_computer_share_their_lists() {
        let port: u16 = std::env::var("VINYL_PHONE").unwrap().parse().unwrap();
        let folder = std::env::temp_dir().join(format!("vinyl-share-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        if let Ok(copy) = std::env::var("VINYL_COPY") {
            std::fs::copy(copy, folder.join("Library.json")).unwrap();
        }
        let library = Library::open(folder.join("Library.json"));
        let hub = LinkHub::new(library.clone(), LocalMusic::new(&folder));
        let device: PairedDevice = serde_json::from_value(json!({ "id": "android", "name": "Celular", "key": "secret", "kind": "phone", "pairedAt": 0, "lastSeenAt": 0, "port": port })).unwrap();
        hub.store.write().await.devices.push(device);
        let alive = hub.clone();
        tokio::spawn(async move {
            loop {
                alive.mark_live("android", "127.0.0.1", port, Some(&json!({ "lists": 1, "mirror": true }))).await;
                alive.share_tick().await;
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        });
        let phone = Phone(format!("http://127.0.0.1:{port}"), reqwest::Client::new());
        let before = library.shared_side().await;
        let first = before.lists.iter().find(|l| l.songs.len() > 5).cloned();
        if let Some(first) = &first {
            let twin = &before.songs[&first.songs[0]];
            let title = twin.title.replace('\'', "''");
            let artist = twin.artists[0].name.replace('\'', "''");
            phone.run(&format!("INSERT INTO artist (id, name, lastUpdateTime) VALUES ('AR', '{artist}', 0);;INSERT INTO song (id, title, duration, liked, likedDate, totalPlayTime) VALUES ('gemela', '{title}', {}, 1, 5, 0);;INSERT INTO song (id, title, duration, liked, totalPlayTime) VALUES ('import:x', 'pendiente', 9, 0, 0);;INSERT INTO song_artist_map (songId, artistId, position) VALUES ('gemela', 'AR', 0);;INSERT INTO playlist (id, name, bookmarkedAt, isEditable) VALUES ('LPa', '{}', 1, 1), ('pc:pc:zz', 'vieja copia', 1, 1);;INSERT INTO playlist (id, name, bookmarkedAt, isEditable, browseId) VALUES ('LPyt', 'De YouTube', 1, 1, 'PLx');;INSERT INTO playlist_song_map (playlistId, songId, position) VALUES ('LPa', 'import:x', 0), ('LPa', 'gemela', 1)", twin.duration.unwrap_or(-1), first.name.replace('\'', "''"))).await;
            let total = before.lists.len() + 1;
            until("primera vez", async || phone.one("SELECT id AS v FROM playlist").await.len() == total && phone.list(&first.name.replace('\'', "''")).await.len() == first.songs.len() + 1).await;
            assert_eq!(phone.one("SELECT COUNT(*) AS v FROM song WHERE liked = 1").await[0], library.shared_side().await.likes.len().to_string());
            assert_eq!(library.shared_side().await.lists.len(), before.lists.len());
            assert!(phone.one("SELECT name AS v FROM playlist WHERE id LIKE 'pc:%'").await.is_empty());
        }

        let origins = crate::import::later::origin("Canción", "Uno, Dos", Some(200_000));
        std::fs::write(folder.join("ImportLinks.json"), json!({ "links": { origins: song("pcv", "Canción") } }).to_string()).unwrap();
        let answer: Value = phone.1.post(format!("{}/from", phone.0)).body(json!({ "celv": [{ "title": "Canción", "artist": "Uno, Dos", "ms": 200_000 }] }).to_string()).send().await.unwrap().json().await.unwrap();
        assert!(answer.get("error").is_none());
        phone.run("INSERT INTO song (id, title, duration, liked, likedDate, totalPlayTime) VALUES ('celv', 'Uno - Canción (Official Video)', 230, 1, 1700000000000, 0)").await;
        library.like_all(vec![(song("pcv", "Canción"), None)]).await.unwrap();
        let real = super::super::snapshot::phone_to_utc(1_700_000_000_000);
        until("misma fecha para la misma canción", async || library.shared_side().await.likes.iter().any(|(id, at)| id == "pcv" && *at == real)).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        let ours: Vec<String> = library.shared_side().await.likes.into_iter().map(|(id, _)| id).collect();
        let theirs = phone.one("SELECT id AS v FROM song WHERE liked = 1 ORDER BY likedDate DESC, id").await;
        assert_eq!(ours.len(), theirs.len());
        let dates: HashMap<String, i64> = library.shared_side().await.likes.into_iter().collect();
        let near = |a: &str, b: &str| dates[a] >= dates[b];
        let same = hub.shared.lock().await["android"].same.clone();
        let theirs: Vec<String> = theirs.into_iter().map(|id| same.get(&id).cloned().unwrap_or(id)).collect();
        assert!(theirs.windows(2).all(|w| near(&w[0], &w[1])));
        assert!(phone.one("SELECT id AS v FROM song WHERE id = 'pcv' AND liked = 1").await.is_empty());
        println!("mismo orden: {} Me gusta", ours.len());

        phone.run("INSERT INTO song (id, title, duration, liked, totalPlayTime, isLocal) VALUES ('LOCAL_suyo', 'Suyo', 9, 0, 0, 1);;INSERT INTO playlist (id, name, bookmarkedAt, isEditable) VALUES ('LParch', 'Archivos', 1, 1);;INSERT INTO playlist_song_map (playlistId, songId, position) VALUES ('LParch', 'LOCAL_suyo', 0)").await;
        let find = async |name: &str| library.shared_side().await.lists.into_iter().find(|l| l.name == name);
        until("archivo del celular en la PC", async || find("Archivos").await.is_some_and(|l| l.songs == ["LOCAL_suyo"])).await;
        let mut mine = song("pc0123456789abcdef", "Mio");
        (mine.source, mine.thumbnail) = (Some("local".into()), "local-art:x".into());
        library.add_all_to_playlist(vec![mine], &find("Archivos").await.unwrap().id).await.unwrap();
        until("archivo de la PC en el celular", async || phone.list("Archivos").await == ["LOCAL_suyo", "pc0123456789abcdef"]).await;
        assert_eq!(phone.one("SELECT isLocal AS v FROM song WHERE id = 'pc0123456789abcdef'").await, ["1"]);
        assert_eq!(library.shared_side().await.songs["LOCAL_suyo"].source.as_deref(), Some("link:android"));

        library.create_playlist("nueva".into(), "Nueva".into(), None, None).await.unwrap();
        library.add_all_to_playlist(vec![song("uno", "Uno"), song("dos", "Dos")], "nueva").await.unwrap();
        until("lista nueva de la PC al celular", async || phone.list("Nueva").await == ["uno", "dos"]).await;
        phone.run("INSERT INTO song (id, title, duration, liked, totalPlayTime) VALUES ('tres', 'Tres', 9, 0, 0);;INSERT INTO playlist_song_map (playlistId, songId, position) SELECT id, 'tres', 2 FROM playlist WHERE name = 'Nueva'").await;
        let here = async |id: &str| library.playlist_songs(id).await.map(|p| p.3.into_iter().map(|s| s.id).collect::<Vec<_>>()).unwrap_or_default();
        until("canción agregada en el celular", async || here("nueva").await == ["uno", "dos", "tres"]).await;
        library.add_all_to_playlist(vec![song("cuatro", "Cuatro")], "nueva").await.unwrap();
        phone.run("DELETE FROM playlist_song_map WHERE songId = 'uno'").await;
        until("cambios a la vez en los dos", async || here("nueva").await == ["dos", "tres", "cuatro"] && phone.list("Nueva").await == ["dos", "tres", "cuatro"]).await;
        library.toggle_like(song("cuatro", "Cuatro")).await.unwrap();
        until("Me gusta de la PC", async || phone.one("SELECT liked AS v FROM song WHERE id = 'cuatro'").await == ["1"]).await;
        phone.run("UPDATE song SET liked = 0, likedDate = NULL WHERE id = 'cuatro'").await;
        until("quitar Me gusta en el celular", async || !library.is_liked("cuatro").await).await;
        phone.run("UPDATE playlist SET name = 'Otro nombre' WHERE name = 'Nueva'").await;
        until("cambio de nombre", async || library.playlist_songs("nueva").await.is_some_and(|p| p.0 == "Otro nombre")).await;
        library.delete_playlist("nueva").await.unwrap();
        until("lista borrada", async || phone.one("SELECT id AS v FROM playlist WHERE name = 'Otro nombre'").await.is_empty()).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        let last = library.shared_side().await;
        let made = plan(hub.shared.lock().await["android"].clone(), &last, &hub.ask_lists(&hub.live_device("android").await.unwrap(), "", 0).await.unwrap().unwrap(), 1);
        assert!(made.here.is_empty() && made.there.is_empty(), "{:?} {:?}", made.here, made.there);

        let keeper = crate::backup::Keeper::open(&folder, "prueba");
        std::fs::create_dir_all(folder.join("nube")).unwrap();
        keeper.choose(Some(crate::backup::Place { name: String::new(), folder: folder.join("nube").join("Vinyl") }));
        assert!(keeper.save(&library, true).await.unwrap());
        library.create_playlist("luego".into(), "Luego".into(), None, None).await.unwrap();
        library.add_all_to_playlist(vec![song("cinco", "Cinco")], "luego").await.unwrap();
        library.toggle_like(song("cinco", "Cinco")).await.unwrap();
        until("lista hecha después de la copia", async || phone.list("Luego").await == ["cinco"] && phone.one("SELECT liked AS v FROM song WHERE id = 'cinco'").await == ["1"]).await;
        let copy = keeper.view().copies[0].file.clone();
        assert!(!keeper.restore(&library, &hub, &copy).await.unwrap().liked_ids.iter().any(|id| id == "cinco"));
        until("vuelve del celular tras restaurar", async || library.is_liked("cinco").await && find("Luego").await.is_some_and(|l| l.songs == ["cinco"])).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(phone.list("Luego").await, ["cinco"]);
        assert_eq!(phone.one("SELECT COUNT(*) AS v FROM song WHERE liked = 1").await[0], library.shared_side().await.likes.len().to_string());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
