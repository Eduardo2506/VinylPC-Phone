use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;

const RESULTS: &str = "https://raw.githubusercontent.com/jaakkopasanen/AutoEq/master/results";
const INDEX: &str = "Headphones.md";
const FRESH_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const MOST_BANDS: usize = 12;
const UNREACHABLE: &str = "Couldn't get the headphone profiles. Check your connection.";
const UNREADABLE: &str = "This headphone profile can't be used. Try another one.";

#[derive(Clone, Debug, PartialEq)]
pub struct Headphone {
    pub name: String,
    pub source: String,
    path: String,
    key: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfileBand {
    pub kind: String,
    pub freq: f32,
    pub gain: f32,
    pub q: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub source: String,
    pub preamp: f32,
    pub bands: Vec<ProfileBand>,
}

fn squeeze(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let code = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3)).flatten().and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match code {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_index(text: &str) -> Vec<Headphone> {
    let read = |line: &str| {
        let (name, rest) = line.strip_prefix("- [")?.split_once("](./")?;
        let (path, by) = rest.split_once(") by ")?;
        Some(Headphone { name: name.to_string(), source: by.trim().to_string(), path: unescape(path), key: squeeze(name) })
    };
    let mut all: Vec<Headphone> = text.lines().filter_map(read).collect();
    all.sort_by_cached_key(|h| h.name.to_lowercase());
    all
}

pub fn search<'a>(all: &'a [Headphone], words: &str, most: usize) -> Vec<&'a Headphone> {
    let whole = squeeze(words);
    if whole.is_empty() {
        return Vec::new();
    }
    let parts: Vec<String> = words.split_whitespace().map(squeeze).filter(|w| !w.is_empty()).collect();
    let mut found: Vec<&Headphone> = all.iter().filter(|h| h.key.contains(&whole) || parts.iter().all(|w| h.key.contains(w))).collect();
    found.sort_by_key(|h| (!h.key.starts_with(&whole), h.key.len()));
    found.truncate(most);
    found
}

fn parse_profile(headphone: &Headphone, text: &str) -> Option<Profile> {
    let number = |words: &[&str], after: &str| words.iter().position(|w| *w == after).and_then(|i| words.get(i + 1)?.parse::<f32>().ok()).filter(|v| v.is_finite());
    let mut preamp = 0.0;
    let mut bands = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.first() == Some(&"Preamp:") {
            preamp = number(&words, "Preamp:")?.clamp(-24.0, 6.0);
        } else if words.first() == Some(&"Filter") && words.contains(&"ON") && bands.len() < MOST_BANDS {
            let kind = words.iter().find(|w| matches!(**w, "PK" | "LSC" | "HSC" | "LS" | "HS"))?.to_string();
            let (freq, gain) = (number(&words, "Fc")?, number(&words, "Gain")?);
            let q = number(&words, "Q").unwrap_or(0.7);
            bands.push(ProfileBand { kind, freq: freq.clamp(10.0, 22_000.0), gain: gain.clamp(-24.0, 24.0), q: q.clamp(0.1, 20.0) });
        }
    }
    (!bands.is_empty()).then(|| Profile { name: headphone.name.clone(), source: headphone.source.clone(), preamp, bands })
}

async fn get(http: &reqwest::Client, url: reqwest::Url) -> Option<String> {
    let sent = http.get(url).timeout(Duration::from_secs(20)).send().await.ok()?;
    sent.error_for_status().ok()?.text().await.ok()
}

fn address(parts: impl Iterator<Item = impl AsRef<str>>) -> Option<reqwest::Url> {
    let mut url = reqwest::Url::parse(RESULTS).ok()?;
    {
        let mut path = url.path_segments_mut().ok()?;
        for part in parts {
            path.push(part.as_ref());
        }
    }
    Some(url)
}

pub async fn list(http: &reqwest::Client, folder: &Path) -> Result<Vec<Headphone>, String> {
    let file = folder.join(INDEX);
    let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok());
    let kept = || std::fs::read_to_string(&file).ok().map(|text| parse_index(&text)).filter(|all| !all.is_empty());
    if age.is_some_and(|age| age < FRESH_FOR) {
        if let Some(all) = kept() {
            return Ok(all);
        }
    }
    if let Some(text) = get(http, address(["INDEX.md"].iter()).ok_or(UNREACHABLE)?).await {
        let all = parse_index(&text);
        if !all.is_empty() {
            let _ = crate::storage::atomic_write(&file, text.as_bytes());
            return Ok(all);
        }
    }
    kept().ok_or_else(|| UNREACHABLE.into())
}

pub async fn profile(http: &reqwest::Client, headphone: &Headphone) -> Result<Profile, String> {
    let last = headphone.path.rsplit('/').next().unwrap_or_default();
    let file = format!("{last} ParametricEQ.txt");
    let url = address(headphone.path.split('/').chain([file.as_str()])).ok_or(UNREADABLE)?;
    let text = get(http, url).await.ok_or(UNREACHABLE)?;
    parse_profile(headphone, &text).ok_or_else(|| UNREADABLE.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOME: &str = "# Index\nThis is a list.\n\n- [Sony WH-1000XM5](./oratory1990/over-ear/Sony%20WH-1000XM5) by oratory1990\n- [1MORE Aero (ANC Off)](./HypetheSonics/GRAS%20RA0045%20in-ear/1MORE%20Aero%20(ANC%20Off)) by HypetheSonics on GRAS RA0045\n- [Sony WH-1000XM4](./Rtings/over-ear/Sony%20WH-1000XM4) by Rtings\n- broken\n";

    #[test]
    fn reads_the_list_and_finds_names_as_people_type_them() {
        let all = parse_index(SOME);
        assert_eq!(all.len(), 3);
        assert_eq!((all[0].name.as_str(), all[0].path.as_str()), ("1MORE Aero (ANC Off)", "HypetheSonics/GRAS RA0045 in-ear/1MORE Aero (ANC Off)"));
        assert_eq!(all[0].source, "HypetheSonics on GRAS RA0045");
        let names = |words: &str| search(&all, words, 5).into_iter().map(|h| h.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("wh1000xm5"), ["Sony WH-1000XM5"]);
        assert_eq!(names("sony 1000").len(), 2);
        assert_eq!(names("SONY wh-1000xm4"), ["Sony WH-1000XM4"]);
        assert!(names("").is_empty() && names("bose").is_empty());
    }

    #[test]
    fn reads_a_profile() {
        let headphone = parse_index(SOME).remove(2);
        let text = "Preamp: -6.2 dB\nFilter 1: ON LSC Fc 105 Hz Gain -3.2 dB Q 0.70\nFilter 2: ON PK Fc 2448 Hz Gain 6.9 dB Q 2.46\nFilter 3: OFF PK Fc 100 Hz Gain 1.0 dB Q 1.0\n";
        let profile = parse_profile(&headphone, text).unwrap();
        assert_eq!((profile.preamp, profile.bands.len()), (-6.2, 2));
        assert_eq!(profile.bands[1], ProfileBand { kind: "PK".into(), freq: 2448.0, gain: 6.9, q: 2.46 });
        assert_eq!(parse_profile(&headphone, "nada"), None);
    }

    #[test]
    fn addresses_are_escaped() {
        let url = address(["GRAS RA0045 in-ear", "1MORE Aero (ANC On)"].iter()).unwrap();
        assert_eq!(url.as_str(), format!("{RESULTS}/GRAS%20RA0045%20in-ear/1MORE%20Aero%20(ANC%20On)"));
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn live_profile_reads() {
        let folder = std::env::temp_dir().join(format!("vinyl-headphones-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let http = reqwest::Client::builder().user_agent("Vinyl").build().unwrap();
        let all = list(&http, &folder).await.unwrap();
        println!("{} headphones", all.len());
        for words in ["wh-1000xm5", "airpods pro", "1more aero", "galaxy buds"] {
            let found = search(&all, words, 3);
            let profile = profile(&http, found[0]).await.unwrap();
            println!("{} · {} · {} dB · {} bands", profile.name, profile.source, profile.preamp, profile.bands.len());
        }
        let _ = std::fs::remove_dir_all(folder);
    }
}
