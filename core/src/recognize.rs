use serde_json::{json, Value};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const AGENT: &str = "Dalvik/2.1.0 (Linux; U; Android 13)";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover: Option<String>,
    pub isrc: Option<String>,
}

fn read(answer: &Value) -> Option<Heard> {
    let track = answer.get("track")?;
    let word = |path: &str| track.pointer(path).and_then(Value::as_str).map(str::trim).filter(|w| !w.is_empty()).map(str::to_string);
    let facts = track.get("sections").and_then(Value::as_array).into_iter().flatten().filter_map(|s| s.get("metadata")?.as_array()).flatten();
    let album = facts.clone().find(|f| f.get("title").and_then(Value::as_str) == Some("Album")).and_then(|f| f.get("text")?.as_str());
    Some(Heard {
        title: word("/title")?,
        artist: word("/subtitle").unwrap_or_default(),
        album: album.map(str::to_string),
        cover: word("/images/coverarthq").or_else(|| word("/images/coverart")),
        isrc: word("/isrc"),
    })
}

pub async fn name(http: &reqwest::Client, print: &str, millis: u64) -> Result<Option<Heard>, String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let (one, two) = (uuid::Uuid::new_v4().to_string().to_uppercase(), uuid::Uuid::new_v4());
    let ask = json!({
        "geolocation": { "altitude": 0, "latitude": 0, "longitude": 0 },
        "signature": { "samplems": millis, "timestamp": now, "uri": print },
        "timestamp": now,
        "timezone": "Etc/UTC",
    });
    let answer = http
        .post(format!("https://amp.shazam.com/discovery/v5/en/US/android/-/tag/{one}/{two}"))
        .query(&[("sync", "true"), ("webv3", "true"), ("sampling", "true"), ("connected", ""), ("shazamapiversion", "v3"), ("sharehub", "true"), ("video", "v3")])
        .header("User-Agent", AGENT)
        .header("Content-Language", "en_US")
        .timeout(Duration::from_secs(12))
        .json(&ask)
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    match answer.status().as_u16() {
        404 | 204 => return Ok(None),
        200..=299 => {}
        code => return Err(format!("answered {code}")),
    }
    let answer: Value = answer.json().await.map_err(|e| e.without_url().to_string())?;
    Ok(read(&answer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_is_read_with_its_album() {
        let answer = json!({ "track": {
            "title": "Hello", "subtitle": "Adele", "isrc": "GBBKS1500214",
            "images": { "coverart": "small", "coverarthq": "big" },
            "sections": [{ "type": "SONG", "metadata": [{ "title": "Album", "text": "25" }] }, { "type": "LYRICS" }],
        }});
        let heard = read(&answer).unwrap();
        assert_eq!((heard.title.as_str(), heard.artist.as_str(), heard.album.as_deref(), heard.cover.as_deref()), ("Hello", "Adele", Some("25"), Some("big")));
    }

    #[test]
    fn no_match_is_nothing() {
        assert_eq!(read(&json!({ "matches": [], "retryms": 3000 })), None);
    }
}
