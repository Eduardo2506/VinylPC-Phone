use super::csv::LIKED_NAME;
use super::{ImportList, ImportTrack};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    SignedIn,
    Account { name: String, photo: Option<String> },
    Progress { done: usize, total: usize },
    List(ImportList),
    Lost(String),
    Done,
    Failed(String),
}

pub fn step(line: &str) -> Option<Step> {
    let said: Value = serde_json::from_str(line).ok()?;
    let word = |key: &str| said.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let count = |key: &str| said.get(key).and_then(Value::as_u64).unwrap_or(0) as usize;
    let liked = said.get("liked").and_then(Value::as_bool).unwrap_or(false);
    let name = if liked { LIKED_NAME.to_string() } else { word("name") };
    match said.get("kind")?.as_str()? {
        "signed-in" => Some(Step::SignedIn),
        "account" => Some(Step::Account { name: word("name").trim().to_string(), photo: Some(word("photo")).filter(|url| url.starts_with("https://")) }),
        "progress" => Some(Step::Progress { done: count("done"), total: count("total") }),
        "list" => {
            let items = said.get("items")?;
            let mut tracks = Vec::new();
            gather(items, None, None, &mut tracks);
            if tracks.is_empty() && items.as_array().is_some_and(|all| !all.is_empty()) {
                return Some(Step::Lost(name));
            }
            Some(Step::List(ImportList { name, tracks, liked, ..ImportList::default() }))
        }
        "lost" => Some(Step::Lost(name)),
        "done" => Some(Step::Done),
        "failed" => Some(Step::Failed(word("why"))),
        _ => None,
    }
}

fn text(value: &Value, path: &str) -> Option<String> {
    value.pointer(path)?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn first_text(value: &Value, paths: &[&str]) -> Option<String> {
    paths.iter().find_map(|path| text(value, path))
}

fn artists(track: &Value) -> String {
    let named = |one: &Value| first_text(one, &["/profile/name", "/data/profile/name", "/name"]);
    let names: Vec<String> = track.pointer("/artists/items").and_then(Value::as_array).into_iter().flatten().filter_map(named).collect();
    if names.is_empty() {
        text(track, "/artistName").unwrap_or_default()
    } else {
        names.join(", ")
    }
}

fn cover(track: &Value) -> Option<String> {
    let pictures = ["/albumOfTrack/coverArt/sources", "/album/coverArt/sources"].iter().find_map(|path| track.pointer(path)?.as_array())?;
    let widest = pictures.iter().max_by_key(|p| p.get("width").and_then(Value::as_i64).unwrap_or(0))?;
    text(widest, "/url").filter(|url| url.starts_with("https://"))
}

fn added(value: &Value) -> Option<i64> {
    let said = first_text(value, &["/addedAt/isoString", "/addedAt"])?;
    chrono::DateTime::parse_from_rfc3339(&said).ok().map(|at| at.timestamp_millis()).filter(|at| *at > 0)
}

fn gather(value: &Value, around: Option<&str>, since: Option<i64>, out: &mut Vec<ImportTrack>) {
    let since = added(value).or(since);
    match value {
        Value::Array(all) => all.iter().for_each(|v| gather(v, None, since, out)),
        Value::Object(fields) if fields.contains_key("itemV2") => gather(&fields["itemV2"], None, since, out),
        Value::Object(fields) => {
            let uri = fields.get("uri").and_then(Value::as_str).or(around).unwrap_or_default();
            let kind = fields.get("__typename").and_then(Value::as_str).unwrap_or_default();
            if kind == "Episode" || uri.starts_with("spotify:episode:") {
                return;
            }
            let is_track = matches!(kind, "Track" | "LocalTrack") || uri.starts_with("spotify:track:") || uri.starts_with("spotify:local:");
            if let (true, Some(title)) = (is_track, text(value, "/name")) {
                let length = ["/trackDuration/totalMilliseconds", "/duration/totalMilliseconds", "/localTrackDuration/totalMilliseconds", "/duration_ms"];
                out.push(ImportTrack {
                    title,
                    artist: artists(value),
                    album: first_text(value, &["/albumOfTrack/name", "/album/name", "/albumName"]),
                    duration_ms: length.iter().find_map(|path| value.pointer(path)?.as_i64()),
                    cover: cover(value),
                    added_at: since,
                    ..ImportTrack::default()
                });
                return;
            }
            let wrapped = fields.get("_uri").and_then(Value::as_str);
            for (key, inner) in fields {
                gather(inner, wrapped.filter(|_| key == "data"), since, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_liked_songs() {
        let line = json!({ "kind": "list", "name": "", "liked": true, "items": [
            { "addedAt": { "isoString": "2026-01-02T03:04:05Z" }, "track": { "_uri": "spotify:track:1", "data": {
                "__typename": "Track", "name": "Lagrimita", "duration": { "totalMilliseconds": 206000 },
                "artists": { "items": [{ "profile": { "name": "Feid" } }, { "profile": { "name": "Alvaro Diaz" } }] },
                "albumOfTrack": { "name": "Disco", "coverArt": { "sources": [
                    { "url": "https://i.scdn.co/image/small", "width": 64 }, { "url": "https://i.scdn.co/image/big", "width": 640 }] } }
            } } }
        ] });
        let Some(Step::List(list)) = step(&line.to_string()) else { panic!("a list") };
        assert!(list.liked && list.name == LIKED_NAME && list.tracks.len() == 1);
        let track = &list.tracks[0];
        assert_eq!((track.title.as_str(), track.artist.as_str(), track.duration_ms), ("Lagrimita", "Feid, Alvaro Diaz", Some(206_000)));
        assert_eq!((track.album.as_deref(), track.cover.as_deref()), (Some("Disco"), Some("https://i.scdn.co/image/big")));
        assert_eq!(track.added_at, Some(1_767_323_045_000));
    }

    #[test]
    fn reads_playlists_without_podcasts() {
        let line = json!({ "kind": "list", "name": "Viaje", "liked": false, "items": [
            { "itemV2": { "data": { "__typename": "Track", "uri": "spotify:track:2", "name": "Uno", "trackDuration": { "totalMilliseconds": 1000 }, "artists": { "items": [{ "profile": { "name": "A" } }] } } } },
            { "itemV2": { "data": { "__typename": "Episode", "uri": "spotify:episode:3", "name": "Charla" } } },
            { "itemV2": { "data": { "__typename": "LocalTrack", "uri": "spotify:local:x", "name": "Maqueta", "artistName": "Yo" } } },
            { "itemV2": { "data": { "__typename": "NotFound" } } }
        ] });
        let Some(Step::List(list)) = step(&line.to_string()) else { panic!("a list") };
        assert_eq!(list.name, "Viaje");
        assert_eq!(list.tracks.iter().map(|t| t.label()).collect::<Vec<_>>(), ["Uno · A", "Maqueta · Yo"]);
    }

    #[test]
    fn songs_without_names_are_not_an_empty_playlist() {
        let bare = json!({ "kind": "list", "name": "Viaje", "liked": false, "items": [
            { "itemV2": { "data": { "__typename": "Track", "uri": "spotify:track:1", "trackDuration": { "totalMilliseconds": 1000 } } } }
        ] });
        assert_eq!(step(&bare.to_string()), Some(Step::Lost("Viaje".into())));
        let empty = json!({ "kind": "list", "name": "Viaje", "liked": false, "items": [] });
        assert!(matches!(step(&empty.to_string()), Some(Step::List(list)) if list.tracks.is_empty()));
    }

    #[test]
    fn both_shapes_of_a_song_count_once() {
        let line = json!({ "kind": "list", "name": "Viaje", "liked": false, "items": [ {
            "itemV2": { "data": { "__typename": "Track", "uri": "spotify:track:1", "name": "Uno", "artists": { "items": [{ "profile": { "name": "A" } }] } } },
            "itemV3": { "data": { "__typename": "Track", "uri": "spotify:track:1", "name": "Uno" } }
        } ] });
        assert!(matches!(step(&line.to_string()), Some(Step::List(list)) if list.tracks.len() == 1));
    }

    #[test]
    fn reads_the_other_steps() {
        assert_eq!(step(r#"{"kind":"signed-in"}"#), Some(Step::SignedIn));
        let me = step(r#"{"kind":"account","name":" Eduardo ","photo":"https://i.scdn.co/image/a"}"#);
        assert_eq!(me, Some(Step::Account { name: "Eduardo".into(), photo: Some("https://i.scdn.co/image/a".into()) }));
        assert_eq!(step(r#"{"kind":"account","name":"x","photo":"file:///c:/a"}"#), Some(Step::Account { name: "x".into(), photo: None }));
        assert_eq!(step(r#"{"kind":"progress","done":2,"total":9,"name":"x"}"#), Some(Step::Progress { done: 2, total: 9 }));
        assert_eq!(step(r#"{"kind":"lost","name":"x","why":"403"}"#), Some(Step::Lost("x".into())));
        assert_eq!(step(r#"{"kind":"done","lost":0}"#), Some(Step::Done));
        assert_eq!(step("nada"), None);
        assert_eq!(step(r#"{"kind":"other"}"#), None);
    }
}
