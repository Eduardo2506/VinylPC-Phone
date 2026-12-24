use crate::youtube::client::YouTubeClient;
use crate::youtube::innertube::InnerTube;
use crate::youtube::json::Json;
use crate::youtube::models::{PlaylistItem, SongItem, YTItem};
use crate::youtube::renderers;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const SIGNED_OUT: &str = "signed out";
const ORIGIN: &str = "https://music.youtube.com";
const PAGES: usize = 120;
const PACE: Duration = Duration::from_millis(140);

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub cookie: String,
    #[serde(default)]
    pub visitor: Option<String>,
    #[serde(default)]
    pub page: Option<String>,
    #[serde(default)]
    pub index: Option<String>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Session(..)")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    #[serde(default)]
    pub handle: Option<String>,
    #[serde(default)]
    pub photo: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub local: String,
    pub seen: BTreeSet<String>,
    #[serde(default)]
    pub made: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub session: Session,
    #[serde(default)]
    pub person: Person,
    #[serde(default)]
    pub synced_at: i64,
    #[serde(default)]
    pub lists: BTreeMap<String, Kept>,
    #[serde(default)]
    pub pending: BTreeMap<String, bool>,
}

fn sha1(bytes: &[u8]) -> String {
    let mut h = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let mut data = bytes.to_vec();
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend((bytes.len() as u64 * 8).to_be_bytes());
    for block in data.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let next = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*word);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
        }
        for (old, new) in h.iter_mut().zip([a, b, c, d, e]) {
            *old = old.wrapping_add(new);
        }
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}

impl Session {
    fn key(&self) -> Option<&str> {
        let named = |name: &str| self.cookie.split(';').filter_map(|pair| pair.trim().split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v);
        named("SAPISID").or_else(|| named("__Secure-3PAPISID")).filter(|v| !v.is_empty())
    }

    pub fn usable(&self) -> bool {
        self.key().is_some()
    }

    fn proof(&self, now: u64) -> Option<String> {
        Some(format!("SAPISIDHASH {now}_{}", sha1(format!("{now} {} {ORIGIN}", self.key()?).as_bytes())))
    }

    pub fn from_page(line: &Value) -> Option<Self> {
        let word = |key: &str| line.get(key).and_then(Value::as_str).map(str::trim).filter(|w| !w.is_empty() && *w != "null").map(str::to_string);
        let both = word("sync").and_then(|sync| sync.split_once("||").map(|(a, b)| (a.trim().to_string(), b.trim().to_string())));
        let brand = both.filter(|(a, b)| !a.is_empty() && !b.is_empty()).map(|(a, _)| a);
        let session = Self {
            cookie: word("cookie")?,
            visitor: word("visitor"),
            page: word("page").or(brand),
            index: word("index").filter(|i| i.chars().all(|c| c.is_ascii_digit())),
        };
        session.usable().then_some(session)
    }
}

fn is_song(id: &str) -> bool {
    id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn person_in(answer: &Json) -> Option<Person> {
    let menu = answer.get("actions").at(0).get("openPopupAction").get("popup").get("multiPageMenuRenderer");
    let header = menu.get("header").get("activeAccountHeaderRenderer");
    let photo = header.get("accountPhoto").get("thumbnails").last().get("url").string();
    Some(Person {
        name: header.get("accountName").text()?,
        handle: header.get("channelHandle").text(),
        photo: photo.map(|url| if url.starts_with("//") { format!("https:{url}") } else { url }),
    })
}

fn lists_in(grid: &Json) -> (Vec<PlaylistItem>, Option<String>) {
    let items = grid.get("items").array().iter().filter_map(|item| match renderers::two_row_item(item.get("musicTwoRowItemRenderer")) {
        Some(YTItem::Playlist(list)) => Some(list),
        _ => None,
    });
    let own = |list: &PlaylistItem| !matches!(list.id.trim_start_matches("VL"), "LM" | "SE" | "");
    (items.filter(own).collect(), grid.continuation())
}

fn read_lists(answer: &Json) -> (Vec<PlaylistItem>, Option<String>) {
    let more = answer.get("continuationContents").get("gridContinuation");
    if more.exists() {
        return lists_in(more);
    }
    let tab = answer.get("contents").get("singleColumnBrowseResultsRenderer").get("tabs").at(0).get("tabRenderer");
    let sections = tab.get("content").get("sectionListRenderer").get("contents");
    sections.array().iter().map(|s| s.get("gridRenderer")).find(|g| g.exists()).map(lists_in).unwrap_or_default()
}

impl InnerTube {
    pub async fn ask_as(&self, session: &Session, endpoint: &str, mut body: Value, query: &[(&str, &str)]) -> Result<Json, String> {
        let client = &YouTubeClient::WEB_REMIX;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let proof = session.proof(now).ok_or(SIGNED_OUT)?;
        let mut context = client.context(session.visitor.as_deref());
        if let Some(page) = &session.page {
            context["user"] = json!({ "onBehalfOfUser": page });
        }
        body["context"] = context;
        let mut ask = self
            .http
            .post(format!("{ORIGIN}/youtubei/v1/{endpoint}"))
            .query(&[("prettyPrint", "false")])
            .query(query)
            .header("User-Agent", client.user_agent)
            .header("Accept-Language", "en-US,en;q=0.9")
            .header("X-Goog-Api-Format-Version", client.api_format_version)
            .header("X-YouTube-Client-Name", client.id)
            .header("X-YouTube-Client-Version", client.version)
            .header("Origin", ORIGIN)
            .header("X-Origin", ORIGIN)
            .header("Referer", format!("{ORIGIN}/"))
            .header("X-Goog-AuthUser", session.index.as_deref().unwrap_or("0"))
            .header("Cookie", &session.cookie)
            .header("Authorization", proof);
        if let Some(visitor) = &session.visitor {
            ask = ask.header("X-Goog-Visitor-Id", visitor);
        }
        let answer = ask.json(&body).send().await.map_err(|e| e.without_url().to_string())?;
        match answer.status().as_u16() {
            401 | 403 => return Err(SIGNED_OUT.into()),
            200..=299 => {}
            code => return Err(format!("YouTube answered with an error ({code}).")),
        }
        Json::from_slice(&answer.bytes().await.map_err(|e| e.without_url().to_string())?)
    }

    pub async fn person(&self, session: &Session) -> Result<Person, String> {
        let answer = self.ask_as(session, "account/account_menu", json!({}), &[]).await?;
        person_in(&answer).ok_or_else(|| SIGNED_OUT.into())
    }

    pub async fn set_like(&self, session: &Session, id: &str, liked: bool) -> Result<(), String> {
        let endpoint = if liked { "like/like" } else { "like/removelike" };
        self.ask_as(session, endpoint, json!({ "target": { "videoId": id } }), &[]).await.map(|_| ())
    }

    pub async fn own_lists(&self, session: &Session) -> Result<Vec<PlaylistItem>, String> {
        let answer = self.ask_as(session, "browse", json!({ "browseId": "FEmusic_liked_playlists" }), &[]).await?;
        let (mut lists, mut next) = read_lists(&answer);
        let mut met = HashSet::new();
        while let Some(token) = next.filter(|t| met.len() < PAGES && met.insert(t.clone())) {
            tokio::time::sleep(PACE).await;
            let answer = self.ask_as(session, "browse", json!({}), &[("continuation", &token), ("ctoken", &token)]).await?;
            let (more, after) = read_lists(&answer);
            lists.extend(more);
            next = after;
        }
        Ok(lists)
    }

    pub async fn own_songs(&self, session: &Session, list: &str) -> Result<Vec<SongItem>, String> {
        let id = list.trim_start_matches("VL");
        let answer = self.ask_as(session, "browse", json!({ "browseId": format!("VL{id}") }), &[]).await?;
        let page = Self::read_playlist(id, &answer)?;
        let (mut songs, mut next) = (page.songs, page.continuation);
        let mut met = HashSet::new();
        while let Some(token) = next.filter(|t| met.len() < PAGES && met.insert(t.clone())) {
            tokio::time::sleep(PACE).await;
            let answer = self.ask_as(session, "browse", json!({}), &[("continuation", &token), ("ctoken", &token)]).await?;
            let (more, after) = Self::read_playlist_page(&answer)?;
            songs.extend(more);
            next = after;
        }
        let mut had = HashSet::new();
        songs.retain(|s| is_song(&s.id) && had.insert(s.id.clone()));
        Ok(songs)
    }
}

impl Account {
    pub fn wants(&mut self, id: &str, liked: bool) -> bool {
        if !is_song(id) {
            return false;
        }
        self.pending.insert(id.to_string(), liked);
        true
    }

    pub fn mirrored(&self, list: &str, theirs: &[SongItem], ours: &[SongItem]) -> Vec<SongItem> {
        let seen = self.lists.get(list).map(|k| &k.seen);
        let there: HashSet<&str> = theirs.iter().map(|s| s.id.as_str()).collect();
        let added_here = |s: &&SongItem| !there.contains(s.id.as_str()) && !seen.is_some_and(|k| k.contains(&s.id));
        theirs.iter().chain(ours.iter().filter(added_here)).cloned().collect()
    }

    pub fn leaves_with(&self, kept: &Kept, songs: &[SongItem]) -> bool {
        kept.made && songs.iter().all(|s| kept.seen.contains(&s.id))
    }

    pub fn fresh_songs(&mut self, list: &str, songs: Vec<SongItem>) -> Vec<SongItem> {
        let kept = self.lists.entry(list.to_string()).or_default();
        let fresh: Vec<SongItem> = songs.iter().filter(|s| !kept.seen.contains(&s.id)).cloned().collect();
        kept.seen = songs.into_iter().map(|s| s.id).collect();
        fresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> SongItem {
        SongItem { id: id.into(), title: id.into(), artists: Vec::new(), album: None, duration: None, thumbnail: String::new(), explicit: false, music_video_type: None, source: None }
    }

    #[test]
    fn sha1_matches_the_published_answers() {
        assert_eq!(sha1(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(sha1(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(sha1(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
    }

    #[test]
    fn a_page_becomes_a_session_only_with_its_key() {
        let page = json!({ "cookie": "A=1; SAPISID=key; B=2", "visitor": "Cgt", "sync": "77||", "index": "1" });
        let session = Session::from_page(&page).unwrap();
        assert_eq!((session.page.clone(), session.index.as_deref()), (None, Some("1")));
        assert_eq!(session.proof(10).unwrap(), format!("SAPISIDHASH 10_{}", sha1(b"10 key https://music.youtube.com")));
        let brand = json!({ "cookie": "__Secure-3PAPISID=key", "sync": "55||77" });
        assert_eq!(Session::from_page(&brand).unwrap().page.as_deref(), Some("55"));
        assert!(Session::from_page(&json!({ "cookie": "A=1" })).is_none());
        assert_eq!(format!("{session:?}"), "Session(..)");
    }

    #[tokio::test]
    #[ignore]
    async fn live_a_wrong_session_is_signed_out() {
        let session = Session { cookie: "SID=x; SAPISID=wrong/key".into(), ..Session::default() };
        let innertube = InnerTube::new();
        assert_eq!(innertube.person(&session).await, Err(SIGNED_OUT.to_string()));
        assert!(innertube.own_songs(&session, "LM").await.is_err());
        assert!(innertube.set_like(&session, "dQw4w9WgXcQ", true).await.is_err());
    }

    #[test]
    fn the_likes_list_follows_the_account_and_keeps_what_was_added_here() {
        let mut account = Account::default();
        account.lists.insert("LM".into(), Kept { local: "x".into(), seen: ["a", "b"].map(String::from).into(), made: true });
        let list = account.mirrored("LM", &[song("c"), song("a")], &[song("a"), song("b"), song("mine")]);
        assert_eq!(list.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["c", "a", "mine"]);
        assert!(account.wants("ddddddddddd", false) && !account.wants("local:1", true));
    }

    #[test]
    fn signing_out_only_takes_lists_that_came_from_the_account() {
        let account = Account::default();
        let kept = |made: bool| Kept { local: "x".into(), seen: ["a", "b"].map(String::from).into(), made };
        assert!(account.leaves_with(&kept(true), &[song("a")]) && !account.leaves_with(&kept(false), &[song("a")]));
        assert!(!account.leaves_with(&kept(true), &[song("a"), song("mine")]));
    }

    #[test]
    fn the_account_and_its_lists_are_read() {
        let menu = Json::from_str(r#"{"actions":[{"openPopupAction":{"popup":{"multiPageMenuRenderer":{"header":{"activeAccountHeaderRenderer":{
            "accountName":{"runs":[{"text":"Edu"}]},"channelHandle":{"runs":[{"text":"@edu"}]},"accountPhoto":{"thumbnails":[{"url":"//a/s.jpg"},{"url":"//a/b.jpg"}]}}}}}}}]}"#).unwrap();
        let person = person_in(&menu).unwrap();
        assert_eq!((person.name.as_str(), person.handle.as_deref(), person.photo.as_deref()), ("Edu", Some("@edu"), Some("https://a/b.jpg")));
        assert!(person_in(&Json::from_str("{}").unwrap()).is_none());
        let card = |id: &str, name: &str| format!(r#"{{"musicTwoRowItemRenderer":{{"title":{{"runs":[{{"text":"{name}"}}]}},"navigationEndpoint":{{"browseEndpoint":{{"browseId":"{id}","browseEndpointContextSupportedConfigs":{{"browseEndpointContextMusicConfig":{{"pageType":"MUSIC_PAGE_TYPE_PLAYLIST"}}}}}}}},"subtitle":{{"runs":[{{"text":"Edu"}}]}}}}}}"#);
        let page = format!(r#"{{"contents":{{"singleColumnBrowseResultsRenderer":{{"tabs":[{{"tabRenderer":{{"content":{{"sectionListRenderer":{{"contents":[{{"itemSectionRenderer":{{}}}},{{"gridRenderer":{{"items":[{},{}]}}}}]}}}}}}}}]}}}}}}"#, card("VLLM", "Liked Music"), card("VLPL123", "Gym"));
        let (lists, next) = read_lists(&Json::from_str(&page).unwrap());
        assert_eq!((lists.len(), lists[0].title.as_str(), next), (1, "Gym", None));
    }
}
