use crate::import::{later::{is_waiting, origin}, matcher::normalize};
use crate::youtube::models::{AlbumRef, ArtistRef, SongItem};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const CLOSE_ENOUGH: i64 = 5;
const MANY_LISTS: usize = 3;
const MANY_LIKES: usize = 20;
const OWN: &str = "local";
const COMPUTER: &str = "pc";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shared {
    pub begun: bool,
    pub same: HashMap<String, String>,
    pub lists: Vec<Pair>,
    pub likes: Vec<String>,
    pub apart: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pair {
    pub here: String,
    pub there: String,
    pub name: String,
    pub songs: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub songs: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Side {
    pub mark: String,
    pub songs: HashMap<String, SongItem>,
    pub lists: Vec<List>,
    pub apart: HashSet<String>,
    pub likes: Vec<(String, i64)>,
    pub waiting: HashSet<String>,
    pub device: String,
    pub files: bool,
    pub dated: bool,
    pub came: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub was: Option<Vec<String>>,
    pub songs: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    pub songs: Vec<SongItem>,
    pub lists: Vec<Change>,
    pub drops: Vec<(String, Vec<String>)>,
    pub likes: Vec<(String, i64)>,
    pub unlikes: Vec<String>,
    pub dates: Vec<(String, i64)>,
}

impl Work {
    pub fn is_empty(&self) -> bool {
        self.lists.is_empty() && self.drops.is_empty() && self.likes.is_empty() && self.unlikes.is_empty() && self.dates.is_empty()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub next: Shared,
    pub here: Work,
    pub there: Work,
}

impl Side {
    fn ids(&self) -> Vec<&str> {
        let mut seen = HashSet::new();
        self.lists.iter().flat_map(|l| l.songs.iter()).chain(self.likes.iter().map(|(id, _)| id)).map(String::as_str).filter(|id| seen.insert(*id)).collect()
    }

    fn knows(&self, id: &str) -> bool {
        self.songs.contains_key(id)
    }

    fn own_file(&self, id: &str) -> bool {
        self.songs.get(id).is_some_and(|s| s.source.as_deref() == Some(OWN))
    }

    fn waits(&self, id: &str) -> bool {
        is_waiting(id) || self.waiting.contains(id)
    }

    pub fn from_phone(answer: &Value, device: &str) -> Option<Self> {
        let word = |v: &Value, name: &str| v.get(name).and_then(Value::as_str).unwrap_or_default().to_string();
        let words = |v: &Value, name: &str| v.get(name).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
        let mut side = Side { mark: answer.get("mark")?.as_str()?.to_string(), apart: words(answer, "apart").into_iter().collect(), device: device.to_string(), dated: answer.get("dated").and_then(Value::as_bool) == Some(true), ..Side::default() };
        for song in answer.get("songs")?.as_array()? {
            let id = word(song, "id");
            if id.is_empty() {
                continue;
            }
            if song.get("waiting").and_then(Value::as_bool) == Some(true) {
                side.waiting.insert(id.clone());
            }
            for from in song.get("from").and_then(Value::as_array).into_iter().flatten() {
                side.came.push((origin(&word(from, "title"), &word(from, "artist"), from.get("ms").and_then(Value::as_i64)), id.clone()));
            }
            let artists = song.get("artists").and_then(Value::as_array).into_iter().flatten();
            let album = word(song, "album");
            let cover = word(song, "cover");
            let file = song.get("file").and_then(Value::as_bool) == Some(true);
            let marker = if file { format!("link-art:{device}:{id}") } else { String::new() };
            let item = SongItem {
                id: id.clone(),
                title: word(song, "title"),
                artists: artists
                    .map(|a| ArtistRef { name: word(a, "name"), id: Some(word(a, "id")).filter(|id| id.starts_with("UC") || id.starts_with("MPLA")) })
                    .collect(),
                album: (!album.is_empty()).then(|| AlbumRef { name: album, id: Some(word(song, "albumId")).filter(|id| id.starts_with("MPRE")).unwrap_or_default() }),
                duration: song.get("duration").and_then(Value::as_i64).filter(|d| *d > 0),
                thumbnail: if cover.starts_with("http") { cover } else { marker },
                explicit: song.get("explicit").and_then(Value::as_bool).unwrap_or(false),
                music_video_type: None,
                source: file.then(|| format!("link:{device}")),
            };
            side.songs.insert(id, item);
        }
        for list in answer.get("lists")?.as_array()? {
            side.lists.push(List { id: word(list, "id"), name: word(list, "name"), created_at: list.get("createdAt").and_then(Value::as_i64).map_or(0, super::snapshot::phone_to_utc), songs: words(list, "songs") });
        }
        for like in answer.get("likes")?.as_array()? {
            side.likes.push((word(like, "id"), like.get("at").and_then(Value::as_i64).filter(|at| *at > 0).map_or(0, super::snapshot::phone_to_utc)));
        }
        Some(side)
    }
}

pub fn body(work: &Work) -> Value {
    let files: HashSet<&str> = work.songs.iter().filter(|s| s.source.as_deref() == Some(OWN)).map(|s| s.id.as_str()).collect();
    let plain: Vec<SongItem> = work
        .songs
        .iter()
        .cloned()
        .map(|mut song| {
            if files.contains(song.id.as_str()) {
                (song.source, song.thumbnail) = (None, String::new());
            }
            song
        })
        .collect();
    let mut rows = super::snapshot::song_rows(&plain);
    for row in rows["song"].as_array_mut().into_iter().flatten() {
        if row["id"].as_str().is_some_and(|id| files.contains(id)) {
            row["isLocal"] = json!(1);
        }
    }
    json!({
        "rows": rows,
        "lists": work.lists.iter().map(|l| json!({ "id": l.id, "name": l.name, "createdAt": super::snapshot::utc_to_phone(l.created_at), "was": l.was, "songs": l.songs })).collect::<Vec<_>>(),
        "drops": work.drops.iter().map(|(id, was)| json!({ "id": id, "was": was })).collect::<Vec<_>>(),
        "likes": work.likes.iter().map(|(id, at)| json!({ "id": id, "at": super::snapshot::utc_to_phone(*at) })).collect::<Vec<_>>(),
        "unlikes": work.unlikes,
        "dates": work.dates.iter().map(|(id, at)| json!({ "id": id, "at": super::snapshot::utc_to_phone(*at) })).collect::<Vec<_>>(),
    })
}

fn plain_title(title: &str) -> String {
    let lower = title.to_lowercase();
    let cut = ["(feat", "[feat", "(ft", "[ft", "(with ", " feat. ", " ft. "].iter().filter_map(|w| lower.find(w)).min().filter(|at| *at > 0);
    normalize(cut.map_or(lower.as_str(), |at| &lower[..at]))
}

fn twins(a: &SongItem, b: &SongItem) -> bool {
    let near = match (a.duration, b.duration) {
        (Some(x), Some(y)) => Some((x - y).abs() <= CLOSE_ENOUGH),
        _ => None,
    };
    if near == Some(false) || a.source.is_some() || b.source.is_some() {
        return false;
    }
    let names = |s: &SongItem| s.artists.iter().flat_map(|a| a.name.split([',', '&']).map(normalize).collect::<Vec<_>>()).filter(|n| !n.is_empty()).collect::<HashSet<_>>();
    let (left, right) = (names(a), names(b));
    if left.is_empty() || right.is_empty() { near == Some(true) } else { !left.is_disjoint(&right) }
}

pub fn agreed(ours: i64, theirs: i64) -> i64 {
    let shifted = (ours - super::snapshot::utc_to_phone(theirs)).abs() < 1000 && (ours - theirs).abs() >= 1000;
    match (ours > 0, theirs > 0) {
        (true, true) if shifted => theirs,
        (true, true) => ours.min(theirs),
        (true, false) => ours,
        _ => theirs,
    }
}

fn by_origin(side: &Side) -> HashMap<&str, Vec<&str>> {
    let used: HashSet<&str> = side.ids().into_iter().filter(|id| side.knows(id)).collect();
    let mut out: HashMap<&str, Vec<&str>> = HashMap::new();
    let waiting = used.iter().filter(|id| is_waiting(id)).map(|id| (*id, *id));
    for (from, id) in side.came.iter().map(|(from, id)| (from.as_str(), id.as_str())).filter(|(_, id)| used.contains(id)).chain(waiting) {
        let all = out.entry(from).or_default();
        if !all.contains(&id) {
            all.push(id);
        }
    }
    out
}

fn tidied(side: &Side, instead: &HashMap<String, String>) -> Work {
    let mut work = Work::default();
    for list in side.lists.iter().filter(|l| l.songs.iter().any(|id| instead.contains_key(id))) {
        let mut songs: Vec<String> = Vec::new();
        for id in &list.songs {
            match instead.get(id) {
                Some(better) if list.songs.contains(better) || songs.contains(better) => {}
                Some(better) => songs.push(better.clone()),
                None => songs.push(id.clone()),
            }
        }
        work.lists.push(Change { id: list.id.clone(), name: list.name.clone(), created_at: list.created_at, was: Some(list.songs.clone()), songs });
    }
    let mut liked: HashSet<&str> = side.likes.iter().map(|(id, _)| id.as_str()).collect();
    for (id, at) in &side.likes {
        if let Some(better) = instead.get(id) {
            work.unlikes.push(id.clone());
            if liked.insert(better) {
                work.likes.push((better.clone(), *at));
            }
        }
    }
    work
}

fn tidy(here: &Side, there: &Side) -> (Work, Work) {
    let (ours, theirs) = (by_origin(here), by_origin(there));
    let owners = |all: &HashMap<&str, Vec<&str>>| {
        let mut out: HashMap<String, HashSet<String>> = HashMap::new();
        for (from, ids) in all {
            for id in ids {
                out.entry(id.to_string()).or_default().insert(from.to_string());
            }
        }
        out
    };
    let (own_here, own_there) = (owners(&ours), owners(&theirs));
    let free = |owned: &HashMap<String, HashSet<String>>, id: &str, from: &str| owned.get(id).is_none_or(|all| all.iter().all(|one| one == from));
    let (used_here, used_there): (HashSet<&str>, HashSet<&str>) = (here.ids().into_iter().collect(), there.ids().into_iter().collect());
    let (mut fix_here, mut fix_there) = (HashMap::new(), HashMap::new());
    for (from, mine) in &ours {
        let (Some(a), Some(others)) = (mine.first(), theirs.get(from)) else { continue };
        let b = if others.contains(a) { a } else { &others[0] };
        for id in others.iter().filter(|id| *id != a && used_here.contains(*id) && free(&own_here, id, from)) {
            fix_here.insert(id.to_string(), a.to_string());
        }
        for id in others.iter().chain([a]).filter(|id| *id != b && used_there.contains(*id) && free(&own_there, id, from)) {
            fix_there.insert(id.to_string(), b.to_string());
        }
    }
    (tidied(here, &fix_here), tidied(there, &fix_there))
}

fn match_songs(base: &mut Shared, here: &Side, there: &Side) {
    let pool: HashSet<&str> = here.ids().into_iter().filter(|id| here.knows(id)).collect();
    let mut theirs: Vec<&str> = there.ids().into_iter().filter(|id| there.knows(id)).collect();
    theirs.sort_by_key(|id| there.waits(id));
    let mut titled: HashMap<String, Vec<&str>> = HashMap::new();
    for id in here.ids().into_iter().filter(|id| pool.contains(id)) {
        titled.entry(plain_title(&here.songs[id].title)).or_default().push(id);
    }
    let mut taken: HashSet<String> = theirs.iter().filter(|id| pool.contains(**id)).map(|id| id.to_string()).collect();
    let mut same: HashMap<String, String> = HashMap::new();
    let mut open = Vec::new();
    for id in &theirs {
        if pool.contains(id) {
            continue;
        }
        match base.same.get(*id).filter(|a| pool.contains(a.as_str())) {
            Some(known) if taken.insert(known.clone()) => {
                same.insert(id.to_string(), known.clone());
            }
            _ => open.push(*id),
        }
    }
    let known: HashSet<&str> = base.lists.iter().flat_map(|l| l.songs.iter()).chain(&base.likes).map(String::as_str).collect();
    let ours = by_origin(here);
    let mut from: HashMap<&str, Vec<&str>> = HashMap::new();
    for (origin, ids) in by_origin(there) {
        ids.into_iter().for_each(|id| from.entry(id).or_default().push(origin));
    }
    open.retain(|id| {
        let found = from.get(id).into_iter().flatten().filter_map(|origin| ours.get(origin)).flatten().find(|a| !taken.contains(**a));
        if let Some(found) = found {
            taken.insert(found.to_string());
            same.insert(id.to_string(), found.to_string());
        }
        found.is_none()
    });
    for id in open {
        let song = &there.songs[id];
        let found = titled.get(&plain_title(&song.title)).into_iter().flatten().find(|a| !taken.contains(**a) && twins(&here.songs[**a], song));
        let remembered = || base.same.get(id).filter(|a| here.songs.contains_key(a.as_str()) && known.contains(a.as_str()) && !taken.contains(a.as_str())).map(String::as_str);
        if let Some(found) = found.copied().or_else(remembered) {
            taken.insert(found.to_string());
            same.insert(id.to_string(), found.to_string());
        }
    }
    let mut renamed: HashMap<String, String> = HashMap::new();
    for (id, old) in &base.same {
        let now = same.get(id).cloned().or_else(|| pool.contains(id.as_str()).then(|| id.clone()));
        if let Some(now) = now.filter(|now| now != old) {
            renamed.insert(old.clone(), now);
        }
    }
    let rename = |id: &mut String| {
        if let Some(now) = renamed.get(id) {
            *id = now.clone();
        }
    };
    base.lists.iter_mut().flat_map(|l| l.songs.iter_mut()).chain(base.likes.iter_mut()).for_each(rename);
    base.same = same;
}

fn numbered(list: &[String]) -> Vec<(&str, usize)> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    list.iter()
        .map(|id| {
            let n = count.entry(id).or_default();
            *n += 1;
            (id.as_str(), *n)
        })
        .collect()
}

fn fold<'a>(into: &[(&'a str, usize)], before: &HashSet<(&'a str, usize)>, other: &[(&'a str, usize)]) -> Vec<(&'a str, usize)> {
    let kept: HashSet<_> = other.iter().copied().collect();
    let mut out: Vec<_> = into.iter().copied().filter(|x| kept.contains(x) || !before.contains(x)).collect();
    let mut present: HashSet<_> = into.iter().copied().collect();
    for (i, x) in other.iter().enumerate() {
        if before.contains(x) || !present.insert(*x) {
            continue;
        }
        let after = other[..i].iter().rev().find_map(|p| out.iter().position(|o| o == p));
        out.insert(after.map_or(0, |at| at + 1), *x);
    }
    out
}

pub fn merge(before: Option<&[String]>, here: &[String], there: &[String]) -> Vec<String> {
    if here == there || before == Some(there) {
        return here.to_vec();
    }
    if before == Some(here) {
        return there.to_vec();
    }
    let (h, t) = (numbered(here), numbered(there));
    let b = numbered(before.unwrap_or_default());
    let known: HashSet<_> = b.iter().copied().collect();
    let shuffled = |side: &[(&str, usize)]| {
        let has: HashSet<_> = side.iter().copied().collect();
        !side.iter().filter(|x| known.contains(x)).eq(b.iter().filter(|x| has.contains(x)))
    };
    let merged = if shuffled(&t) && !shuffled(&h) { fold(&t, &known, &h) } else { fold(&h, &known, &t) };
    merged.into_iter().map(|(id, _)| id.to_string()).collect()
}

fn weave(whole: &[String], fits: impl Fn(&str) -> bool, merged: &[String]) -> Vec<String> {
    let mut out = merged.to_vec();
    for (i, id) in whole.iter().enumerate().filter(|(_, id)| !fits(id)) {
        let after = whole[..i].iter().rev().find_map(|p| out.iter().rposition(|o| o == p));
        out.insert(after.map_or(0, |at| at + 1), id.clone());
    }
    out
}

fn new_name(before: &str, here: &str, there: &str) -> String {
    if here == before { there.to_string() } else { here.to_string() }
}

struct Desk<'a> {
    here: &'a Side,
    there: &'a Side,
    same: HashMap<String, String>,
    back: HashMap<String, String>,
    plan: Plan,
    now: i64,
}

impl Desk<'_> {
    fn fits_here(&self, id: &str) -> bool {
        match self.here.songs.get(id).map(|s| s.source.as_deref()) {
            Some(None) => !self.here.waits(id) || self.back.contains_key(id),
            Some(Some(OWN)) => self.here.files,
            Some(Some(source)) => self.there.files && source.strip_prefix("link:") == Some(self.there.device.as_str()),
            None => false,
        }
    }

    fn fits_there(&self, id: &str) -> bool {
        match self.there.songs.get(id).map(|s| s.source.is_some()) {
            Some(false) => !self.there.waits(id) || self.same.contains_key(id),
            Some(true) if self.here.own_file(id) => self.here.files,
            Some(true) => self.there.files && !id.starts_with(COMPUTER),
            None => false,
        }
    }

    fn view_here(&self, list: &List) -> Vec<String> {
        list.songs.iter().filter(|id| self.fits_here(id)).cloned().collect()
    }

    fn view_there(&self, list: &List) -> Vec<String> {
        list.songs.iter().filter(|id| self.fits_there(id)).map(|id| self.ours(id)).collect()
    }

    fn ours(&self, id: &str) -> String {
        self.same.get(id).cloned().unwrap_or_else(|| id.to_string())
    }

    fn theirs(&self, id: &str) -> String {
        self.back.get(id).cloned().unwrap_or_else(|| id.to_string())
    }

    fn settle(&mut self, here: Option<&List>, there: Option<&List>, name: String, merged: Vec<String>) {
        let mut pair = Pair { here: String::new(), there: String::new(), name: name.clone(), songs: merged.clone() };
        let created_at = here.or(there).map_or(self.now, |l| l.created_at);
        match here {
            Some(list) => {
                pair.here = list.id.clone();
                let songs = weave(&list.songs, |id| self.fits_here(id), &merged);
                if songs != list.songs || name != list.name {
                    self.plan.here.lists.push(Change { id: list.id.clone(), name: name.clone(), created_at, was: Some(list.songs.clone()), songs });
                }
            }
            None => {
                pair.here = uuid::Uuid::new_v4().to_string();
                self.plan.here.lists.push(Change { id: pair.here.clone(), name: name.clone(), created_at, was: None, songs: merged.clone() });
            }
        }
        let mapped: Vec<String> = merged.iter().map(|id| self.theirs(id)).collect();
        match there {
            Some(list) => {
                pair.there = list.id.clone();
                let songs = weave(&list.songs, |id| self.fits_there(id), &mapped);
                if songs != list.songs || name != list.name {
                    self.plan.there.lists.push(Change { id: list.id.clone(), name, created_at, was: Some(list.songs.clone()), songs });
                }
            }
            None => self.plan.there.lists.push(Change { id: pair.here.clone(), name, created_at, was: None, songs: mapped }),
        }
        self.plan.next.lists.push(pair);
    }
}

pub fn plan(mut base: Shared, here: &Side, there: &Side, now: i64) -> Plan {
    if !base.begun {
        let (ours, theirs) = tidy(here, there);
        if !ours.is_empty() || !theirs.is_empty() {
            return Plan { next: base, here: ours, there: theirs };
        }
    }
    match_songs(&mut base, here, there);
    let same = base.same.clone();
    let back = same.iter().map(|(theirs, ours)| (ours.clone(), theirs.clone())).collect();
    let next = Shared { begun: true, same: same.clone(), apart: there.apart.iter().cloned().collect(), ..Shared::default() };
    let mut desk = Desk { here, there, same, back, plan: Plan { next, ..Plan::default() }, now };

    let find = |side: &'_ Side, id: &str| side.lists.iter().position(|l| l.id == id);
    let gone = |side: &Side, id: fn(&Pair) -> &String| base.lists.len() >= MANY_LISTS && base.lists.iter().all(|p| find(side, id(p)).is_none());
    let (wiped_here, wiped_there) = (gone(here, |p| &p.here), gone(there, |p| &p.there));
    let (mut used_here, mut used_there) = (HashSet::new(), HashSet::new());
    for pair in &base.lists {
        if here.apart.contains(&pair.here) || there.apart.contains(&pair.there) {
            continue;
        }
        let (h, t) = (find(here, &pair.here), find(there, &pair.there));
        used_here.extend(h);
        used_there.extend(t);
        match (h.map(|i| &here.lists[i]), t.map(|i| &there.lists[i])) {
            (Some(h), Some(t)) => {
                let merged = merge(Some(&pair.songs), &desk.view_here(h), &desk.view_there(t));
                desk.settle(Some(h), Some(t), new_name(&pair.name, &h.name, &t.name), merged);
            }
            (Some(h), None) => {
                let songs = desk.view_here(h);
                if !wiped_there && songs == pair.songs && h.name == pair.name {
                    desk.plan.here.drops.push((h.id.clone(), h.songs.clone()));
                } else {
                    desk.settle(Some(h), None, h.name.clone(), songs);
                }
            }
            (None, Some(t)) => {
                let songs = desk.view_there(t);
                if !wiped_here && songs == pair.songs && t.name == pair.name {
                    desk.plan.there.drops.push((t.id.clone(), t.songs.clone()));
                } else {
                    desk.settle(None, Some(t), t.name.clone(), songs);
                }
            }
            (None, None) => {}
        }
    }

    for (i, h) in here.lists.iter().enumerate() {
        if used_here.contains(&i) {
            continue;
        }
        let songs = desk.view_here(h);
        let alike = there.lists.iter().enumerate().filter(|(k, t)| !used_there.contains(k) && normalize(&t.name) == normalize(&h.name)).find_map(|(k, t)| {
            let theirs = desk.view_there(t);
            let shared: HashSet<&String> = songs.iter().collect();
            let common = theirs.iter().filter(|id| shared.contains(id)).count();
            (h.songs.is_empty() || t.songs.is_empty() || (common > 0 && common * 5 >= songs.len().min(theirs.len()))).then_some((k, theirs))
        });
        if let Some((k, theirs)) = alike {
            used_there.insert(k);
            let merged = merge(None, &songs, &theirs);
            desk.settle(Some(h), Some(&there.lists[k]), h.name.clone(), merged);
        } else if !songs.is_empty() || h.songs.is_empty() {
            desk.settle(Some(h), None, h.name.clone(), songs);
        }
    }
    for (k, t) in there.lists.iter().enumerate() {
        if used_there.contains(&k) {
            continue;
        }
        let songs = desk.view_there(t);
        if !songs.is_empty() || t.songs.is_empty() {
            desk.settle(None, Some(t), t.name.clone(), songs);
        }
    }

    likes(&mut desk, &base);
    let wanted = |work: &Work, side: &Side| -> Vec<String> {
        let mut seen = HashSet::new();
        work.lists.iter().flat_map(|l| l.songs.iter()).chain(work.likes.iter().map(|(id, _)| id)).filter(|id| !side.songs.contains_key(*id) && seen.insert((*id).clone())).cloned().collect()
    };
    desk.plan.here.songs = wanted(&desk.plan.here, here).iter().filter_map(|id| there.songs.get(id).cloned()).collect();
    desk.plan.there.songs = wanted(&desk.plan.there, there).iter().filter_map(|id| here.songs.get(id).cloned()).collect();
    desk.plan
}

fn likes(desk: &mut Desk, base: &Shared) {
    let ours: Vec<(String, i64)> = desk.here.likes.iter().filter(|(id, _)| desk.fits_here(id)).cloned().collect();
    let theirs: Vec<(String, i64)> = desk.there.likes.iter().filter(|(id, _)| desk.fits_there(id)).map(|(id, at)| (desk.ours(id), *at)).collect();
    let set = |side: &[(String, i64)]| side.iter().map(|(id, _)| id.clone()).collect::<HashSet<String>>();
    let (h, t) = (set(&ours), set(&theirs));
    let before: HashSet<&String> = base.likes.iter().filter(|_| base.begun).collect();
    let wiped = |side: &HashSet<String>| before.len() >= MANY_LIKES && before.iter().filter(|id| !side.contains(**id)).count() * 2 > before.len();
    let (wiped_h, wiped_t) = (wiped(&h), wiped(&t));
    let stays = |id: &String| {
        let left_here = !h.contains(id) && !wiped_h;
        let left_there = !t.contains(id) && !wiped_t;
        !before.contains(id) || !(left_here || left_there)
    };
    let mut kept: Vec<String> = h.union(&t).filter(|id| stays(id)).cloned().collect();
    kept.sort();
    let (now, last) = (desk.now, &mut desk.plan);
    let at = |at: i64| if at > 0 { at } else { now };
    last.here.likes = theirs.iter().filter(|(id, _)| !h.contains(id) && stays(id)).map(|(id, when)| (id.clone(), at(*when))).collect();
    last.here.unlikes = ours.iter().map(|(id, _)| id).filter(|id| !stays(id)).cloned().collect();
    let back = &desk.back;
    let name = |id: &String| back.get(id).cloned().unwrap_or_else(|| id.clone());
    last.there.likes = ours.iter().filter(|(id, _)| !t.contains(id) && stays(id)).map(|(id, when)| (name(id), at(*when))).collect();
    last.there.unlikes = theirs.iter().map(|(id, _)| id).filter(|id| !stays(id)).map(name).collect();
    if desk.there.dated {
        let held: HashMap<&String, i64> = theirs.iter().map(|(id, at)| (id, *at)).collect();
        for (id, mine) in ours.iter().filter(|(id, _)| stays(id)) {
            let Some(other) = held.get(id) else { continue };
            let best = agreed(*mine, *other);
            if best != *mine {
                last.here.dates.push((id.clone(), best));
            }
            if best != *other {
                last.there.dates.push((name(id), best));
            }
        }
    }
    last.next.likes = kept;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(words: &str) -> Vec<String> {
        words.split_whitespace().map(str::to_string).collect()
    }

    fn song(id: &str, title: &str, artist: &str, duration: i64) -> SongItem {
        SongItem { id: id.into(), title: title.into(), artists: vec![ArtistRef { name: artist.into(), id: None }], album: None, duration: Some(duration), thumbnail: String::new(), explicit: false, music_video_type: None, source: None }
    }

    fn side(lists: &[(&str, &str, &str)], likes: &str) -> Side {
        let mut side = Side::default();
        for (id, name, songs) in lists {
            side.lists.push(List { id: id.to_string(), name: name.to_string(), created_at: 1, songs: v(songs) });
        }
        side.likes = v(likes).into_iter().map(|id| (id, 5)).collect();
        for id in side.lists.iter().flat_map(|l| l.songs.clone()).chain(v(likes)).collect::<Vec<_>>() {
            side.songs.insert(id.clone(), song(&id, &format!("title {id}"), "someone", 100));
        }
        side
    }

    fn apply(side: &mut Side, work: &Work, other: &Side, made: &mut HashMap<String, String>) {
        for song in &work.songs {
            side.songs.insert(song.id.clone(), song.clone());
        }
        assert!(work.lists.iter().flat_map(|l| &l.songs).all(|id| side.songs.contains_key(id)), "{work:?} {:?}", other.mark);
        for change in &work.lists {
            match side.lists.iter_mut().find(|l| l.id == change.id) {
                Some(list) => {
                    assert_eq!(change.was.as_ref(), Some(&list.songs));
                    (list.name, list.songs) = (change.name.clone(), change.songs.clone());
                }
                None => {
                    let id = if made.contains_key("phone") { format!("LP{}", uuid::Uuid::new_v4()) } else { change.id.clone() };
                    made.insert(change.id.clone(), id.clone());
                    side.lists.push(List { id, name: change.name.clone(), created_at: change.created_at, songs: change.songs.clone() });
                }
            }
        }
        side.lists.retain(|l| !work.drops.iter().any(|(id, _)| *id == l.id));
        side.likes.retain(|(id, _)| !work.unlikes.contains(id));
        side.likes.extend(work.likes.clone());
        for (id, at) in &work.dates {
            side.likes.iter_mut().find(|(liked, _)| liked == id).unwrap().1 = *at;
        }
    }

    fn round(base: &mut Shared, here: &mut Side, there: &mut Side) -> bool {
        let made = plan(base.clone(), here, there, 9);
        let quiet = made.here.is_empty() && made.there.is_empty();
        let (mut ours, mut theirs) = (HashMap::new(), HashMap::from([("phone".to_string(), String::new())]));
        let (h, t) = (here.clone(), there.clone());
        apply(here, &made.here, &t, &mut ours);
        apply(there, &made.there, &h, &mut theirs);
        *base = made.next;
        for pair in base.lists.iter_mut().filter(|p| p.there.is_empty()) {
            pair.there = theirs[&pair.here].clone();
        }
        quiet
    }

    fn settle(base: &mut Shared, here: &mut Side, there: &mut Side) {
        round(base, here, there);
        assert!(round(base, here, there), "{:?}\n{:?}", here.lists, there.lists);
    }

    fn songs(side: &Side, name: &str) -> String {
        let all: Vec<&List> = side.lists.iter().filter(|l| l.name == name).collect();
        assert_eq!(all.len(), 1, "{name} {:?}", side.lists);
        all[0].songs.join(" ")
    }

    #[test]
    fn both_sides_changes_are_kept() {
        assert_eq!(merge(Some(&v("a b c")), &v("a b c d"), &v("a b c")), v("a b c d"));
        assert_eq!(merge(Some(&v("a b c")), &v("a c"), &v("a b c e")), v("a c e"));
        assert_eq!(merge(Some(&v("a b c")), &v("a b c d"), &v("a b c e")), v("a b c e d"));
        assert_eq!(merge(Some(&v("a b c")), &v("c b a"), &v("a b c e")), v("c e b a"));
        assert_eq!(merge(Some(&v("a b c")), &v("a b c d"), &v("c a b")), v("c d a b"));
        assert_eq!(merge(None, &v("a b"), &v("b c a")), v("a b c"));
        assert_eq!(merge(Some(&v("a a")), &v("a a a"), &v("a a b")), v("a a b a"));
        assert_eq!(merge(Some(&v("a b")), &v(""), &v("a b x")), v("x"));
    }

    #[test]
    fn the_same_lists_become_one_and_follow_each_other() {
        let mut here = side(&[("1", "Cositas", "a b c"), ("2", "God", "g")], "a g");
        let mut there = side(&[("x", "cositas ", "a b d"), ("y", "Gym", "z")], "b z");
        let mut base = Shared::default();
        settle(&mut base, &mut here, &mut there);
        assert_eq!((here.lists.len(), there.lists.len()), (3, 3));
        assert_eq!((songs(&here, "Cositas"), songs(&there, "Cositas")), ("a b d c".into(), "a b d c".into()));
        assert_eq!((songs(&here, "Gym"), songs(&there, "God")), ("z".into(), "g".into()));
        let likes = |s: &Side| s.likes.iter().map(|(id, _)| id.clone()).collect::<HashSet<_>>();
        assert_eq!(likes(&here), v("a b g z").into_iter().collect());
        assert_eq!(likes(&here), likes(&there));

        here.songs.insert("new".into(), song("new", "nueva", "x", 9));
        here.lists[0].songs.push("new".into());
        there.lists.iter_mut().find(|l| l.name == "Cositas").unwrap().songs.retain(|s| s != "b");
        there.lists.iter_mut().find(|l| l.name == "God").unwrap().name = "Dios".into();
        here.likes.retain(|(id, _)| id != "z");
        settle(&mut base, &mut here, &mut there);
        assert_eq!((songs(&here, "Cositas"), songs(&there, "Cositas")), ("a d c new".into(), "a d c new".into()));
        assert_eq!(songs(&here, "Dios"), "g");
        assert_eq!((likes(&here), likes(&there)), (v("a b g").into_iter().collect(), v("a b g").into_iter().collect()));

        here.lists.retain(|l| l.name != "Gym");
        settle(&mut base, &mut here, &mut there);
        assert!(there.lists.iter().all(|l| l.name != "Gym") && here.lists.len() == 2);
    }

    #[test]
    fn a_list_deleted_on_one_side_but_edited_on_the_other_comes_back() {
        let mut here = side(&[("1", "A", "a b")], "");
        let mut there = side(&[], "");
        let mut base = Shared::default();
        settle(&mut base, &mut here, &mut there);
        here.lists.clear();
        there.songs.insert("c".into(), song("c", "c", "c", 3));
        there.lists[0].songs.push("c".into());
        settle(&mut base, &mut here, &mut there);
        assert_eq!((songs(&here, "A"), songs(&there, "A")), ("a b c".into(), "a b c".into()));
    }

    #[test]
    fn an_emptied_library_is_filled_again_instead_of_emptying_the_other() {
        let many = (0..40).map(|i| format!("s{i}")).collect::<Vec<_>>().join(" ");
        let lists = [("1", "A", "a"), ("2", "B", "b"), ("3", "C", "c")];
        let (mut here, mut there, mut base) = (side(&lists, &many), side(&[], ""), Shared::default());
        settle(&mut base, &mut here, &mut there);
        there = side(&[], "");
        settle(&mut base, &mut here, &mut there);
        assert_eq!((here.lists.len(), there.lists.len(), here.likes.len(), there.likes.len()), (3, 3, 40, 40));
        here = side(&[], "");
        settle(&mut base, &mut here, &mut there);
        assert_eq!((here.lists.len(), there.lists.len(), here.likes.len(), there.likes.len()), (3, 3, 40, 40));
    }

    #[test]
    fn the_same_song_under_two_ids_is_not_repeated() {
        let mut here = side(&[("1", "Cositas", "p1 p2")], "p1");
        let mut there = side(&[("x", "Cositas", "t1 t2")], "t1");
        here.songs.insert("p1".into(), song("p1", "Hola (feat. Otro)", "Feid", 200));
        there.songs.insert("t1".into(), song("t1", "Hóla", "Feid, Otro", 203));
        here.songs.insert("p2".into(), song("p2", "Adios", "Feid", 200));
        there.songs.insert("t2".into(), song("t2", "Adios", "Feid", 290));
        let mut base = Shared::default();
        settle(&mut base, &mut here, &mut there);
        assert_eq!((songs(&here, "Cositas"), songs(&there, "Cositas")), ("p1 t2 p2".into(), "t1 t2 p2".into()));
        assert_eq!((here.likes.len(), there.likes.len()), (1, 1));
        there.likes.clear();
        settle(&mut base, &mut here, &mut there);
        assert!(here.likes.is_empty());
        here.lists[0].songs.retain(|s| s != "p1");
        settle(&mut base, &mut here, &mut there);
        assert_eq!(songs(&there, "Cositas"), "t2 p2");
    }

    #[test]
    fn songs_still_being_found_and_local_files_stay_put() {
        let mut here = side(&[("1", "Cositas", "a b mine")], "");
        here.songs.get_mut("mine").unwrap().source = Some("local".into());
        let mut there = side(&[("x", "Cositas", "wait1 file wait2")], "");
        there.waiting = v("wait1 wait2").into_iter().collect();
        there.songs.get_mut("file").unwrap().source = Some("link:x".into());
        there.songs.insert("wait1".into(), song("wait1", "title a", "someone", 100));
        let mut base = Shared::default();
        settle(&mut base, &mut here, &mut there);
        assert_eq!((songs(&here, "Cositas"), songs(&there, "Cositas")), ("a b mine".into(), "wait1 file wait2 b".into()));
        there.lists[0].songs[0] = "real".into();
        there.songs.insert("real".into(), song("real", "title a", "someone", 101));
        there.lists[0].songs[2] = "found".into();
        there.songs.insert("found".into(), song("found", "otra", "nadie", 50));
        settle(&mut base, &mut here, &mut there);
        assert_eq!((songs(&here, "Cositas"), songs(&there, "Cositas")), ("a found b mine".into(), "real file found b".into()));
    }

    #[test]
    fn each_sides_own_files_show_on_the_other() {
        let mut here = side(&[("1", "Cositas", "a pcmio")], "pcmio");
        let mut there = side(&[("x", "Cositas", "a LOCAL_suyo")], "");
        here.songs.get_mut("pcmio").unwrap().source = Some("local".into());
        there.songs.get_mut("LOCAL_suyo").unwrap().source = Some("link:dev".into());
        (there.device, here.files, there.files) = ("dev".into(), true, true);
        let mut base = Shared::default();
        let first = plan(base.clone(), &here, &there, 1);
        let sent = body(&first.there);
        assert_eq!(sent["rows"]["song"][0]["id"], "pcmio");
        assert_eq!(sent["rows"]["song"][0]["isLocal"], 1);
        round(&mut base, &mut here, &mut there);
        there.songs.get_mut("pcmio").unwrap().source = Some("link:dev".into());
        settle(&mut base, &mut here, &mut there);
        assert_eq!((songs(&here, "Cositas"), songs(&there, "Cositas")), ("a LOCAL_suyo pcmio".into(), "a LOCAL_suyo pcmio".into()));
        assert_eq!((here.songs["LOCAL_suyo"].source.as_deref(), there.likes.len()), (Some("link:dev"), 1));
        there.lists[0].songs.retain(|s| s != "pcmio");
        here.lists[0].songs.retain(|s| s != "LOCAL_suyo");
        settle(&mut base, &mut here, &mut there);
        assert_eq!((songs(&here, "Cositas"), songs(&there, "Cositas")), ("a".into(), "a".into()));

        here.lists[0].songs.push("pcmio".into());
        settle(&mut base, &mut here, &mut there);
        here.files = false;
        settle(&mut base, &mut here, &mut there);
        assert_eq!(songs(&here, "Cositas"), "a pcmio");
        here.files = true;
        settle(&mut base, &mut here, &mut there);
        assert_eq!((songs(&here, "Cositas"), songs(&there, "Cositas")), ("a pcmio".into(), "a pcmio".into()));
    }

    fn order(side: &Side) -> Vec<String> {
        let mut all = side.likes.clone();
        all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        all.into_iter().map(|(id, _)| id).collect()
    }

    #[test]
    fn likes_end_up_in_the_same_order() {
        let day = 86_400_000;
        let (mut here, mut there) = (side(&[], "a b c mine"), side(&[], "a b c yours"));
        there.dated = true;
        here.likes = vec![("a".into(), 900 * day), ("b".into(), 900 * day - 1), ("c".into(), 300 * day), ("mine".into(), 500 * day)];
        there.likes = vec![("a".into(), 100 * day), ("b".into(), 200 * day), ("c".into(), 0), ("yours".into(), 400 * day)];
        let mut base = Shared::default();
        settle(&mut base, &mut here, &mut there);
        assert_eq!(order(&here), v("mine yours c b a"));
        assert_eq!(order(&here), order(&there));
        there.dated = false;
        there.likes[0].1 = 50 * day;
        assert!(round(&mut base, &mut here, &mut there));
    }

    #[test]
    fn a_date_kept_on_the_wrong_clock_is_put_right() {
        let real = 1_778_519_642_000;
        let wrong = super::super::snapshot::utc_to_phone(real);
        assert_eq!(agreed(wrong, real), real);
        assert_eq!(agreed(real - 5_000, real), real - 5_000);
        assert_eq!((agreed(0, real), agreed(real, 0)), (real, real));
    }

    #[test]
    fn a_song_found_twice_is_liked_once() {
        let mut here = side(&[("1", "Cositas", "pc x cel")], "pc cel x");
        let mut there = side(&[("9", "Cositas", "cel x pc")], "cel pc x");
        for side in [&mut here, &mut there] {
            side.songs.insert("pc".into(), song("pc", "JPN", "Alvaro Diaz", 287));
            side.songs.insert("cel".into(), song("cel", "JPN (Official Audio)", "Otro canal", 287));
        }
        here.came = vec![("import:1".into(), "pc".into())];
        there.came = vec![("import:1".into(), "cel".into())];
        let mut base = Shared::default();
        assert!(!round(&mut base, &mut here, &mut there) && !base.begun);
        settle(&mut base, &mut here, &mut there);
        let set = |s: &Side| s.likes.iter().map(|(id, _)| id.clone()).collect::<HashSet<_>>();
        assert_eq!((set(&here), set(&there)), (v("pc x").into_iter().collect(), v("cel x").into_iter().collect()));
        assert_eq!((songs(&here, "Cositas"), songs(&there, "Cositas")), ("pc x".into(), "cel x".into()));
        there.likes.retain(|(id, _)| id != "cel");
        settle(&mut base, &mut here, &mut there);
        assert_eq!(set(&here), v("x").into_iter().collect());
    }

    #[test]
    fn two_songs_of_their_own_are_not_mixed_up() {
        let mut here = side(&[], "a b");
        let mut there = side(&[], "a b");
        here.came = vec![("import:1".into(), "a".into()), ("import:2".into(), "b".into())];
        there.came = vec![("import:1".into(), "b".into()), ("import:2".into(), "a".into())];
        let mut base = Shared::default();
        settle(&mut base, &mut here, &mut there);
        assert_eq!((here.likes.len(), there.likes.len()), (2, 2));
    }

    #[test]
    fn account_lists_stay_out() {
        let mut here = side(&[("1", "A", "a")], "");
        here.apart.insert("yt".into());
        let mut there = side(&[], "");
        let mut base = Shared::default();
        settle(&mut base, &mut here, &mut there);
        there.apart.insert(there.lists[0].id.clone());
        there.lists.clear();
        round(&mut base, &mut here, &mut there);
        assert_eq!(here.lists.len(), 1);
    }

    #[test]
    fn random_edits_always_end_up_equal() {
        let mut seed = 7u64;
        let mut roll = move |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        let (mut here, mut there, mut base) = (side(&[("1", "L0", "a b c d")], "a"), side(&[("9", "L9", "x y")], "x"), Shared::default());
        settle(&mut base, &mut here, &mut there);
        for step in 0..400 {
            for turn in 0..1 + roll(4) {
                let on = if roll(2) == 0 { &mut here } else { &mut there };
                let at = roll(on.lists.len());
                match roll(8) {
                    0 | 1 | 2 if !on.lists.is_empty() => {
                        let id = format!("n{}", roll(60));
                        on.songs.insert(id.clone(), song(&id, &format!("title {id}"), "someone", 100));
                        if !on.lists[at].songs.contains(&id) {
                            let spot = roll(on.lists[at].songs.len() + 1);
                            on.lists[at].songs.insert(spot, id);
                        }
                    }
                    3 if !on.lists.is_empty() && !on.lists[at].songs.is_empty() => {
                        let spot = roll(on.lists[at].songs.len());
                        on.lists[at].songs.remove(spot);
                    }
                    4 if !on.lists.is_empty() => on.lists[at].songs.reverse(),
                    5 if on.lists.len() < 6 => on.lists.push(List { id: format!("m{step}-{turn}"), name: format!("L{}", 100 + step * 10 + turn), created_at: 1, songs: vec![] }),
                    6 if on.lists.len() > 3 => {
                        on.lists.remove(at);
                    }
                    _ => {
                        let id = format!("n{}", roll(60));
                        on.songs.insert(id.clone(), song(&id, &format!("title {id}"), "someone", 100));
                        match on.likes.iter().position(|(l, _)| *l == id) {
                            Some(at) => drop(on.likes.remove(at)),
                            None => on.likes.push((id, 3)),
                        }
                    }
                }
            }
            settle(&mut base, &mut here, &mut there);
            let sorted = |s: &Side| {
                let mut all: Vec<_> = s.lists.iter().map(|l| (l.name.clone(), l.songs.clone())).collect();
                all.sort();
                let mut likes: Vec<_> = s.likes.iter().map(|(id, _)| id.clone()).collect();
                likes.sort();
                (all, likes)
            };
            assert_eq!(sorted(&here), sorted(&there), "step {step}");
        }
    }
}
