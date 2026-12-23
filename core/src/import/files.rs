use super::{csv, ImportList};
use crate::link::cloud::zip_entries;
use std::path::{Path, PathBuf};

const UNREADABLE: &str = "Couldn't read that file.";
const TOO_BIG: &str = "That file is too big to be a playlist.";
const MAX_BYTES: u64 = 32 * 1024 * 1024;

pub fn read(paths: &[PathBuf]) -> Result<Vec<ImportList>, String> {
    let mut lists = Vec::new();
    let mut trouble = None;
    for path in paths {
        match read_one(path) {
            Ok(found) => lists.extend(found),
            Err(message) => trouble = Some(message),
        }
    }
    match trouble {
        Some(message) if lists.is_empty() => Err(message),
        _ => Ok(lists),
    }
}

fn read_one(path: &Path) -> Result<Vec<ImportList>, String> {
    if std::fs::metadata(path).map_err(|_| UNREADABLE)?.len() > MAX_BYTES {
        return Err(TOO_BIG.into());
    }
    let bytes = std::fs::read(path).map_err(|_| UNREADABLE)?;
    if bytes.starts_with(b"PK") {
        return read_zip(&bytes);
    }
    csv::parse(&bytes, &title(&path.to_string_lossy()))
}

fn read_zip(bytes: &[u8]) -> Result<Vec<ImportList>, String> {
    let lists: Vec<ImportList> = zip_entries(bytes)
        .ok_or(UNREADABLE)?
        .iter()
        .filter(|(name, _)| name.to_lowercase().ends_with(".csv"))
        .filter_map(|(name, data)| csv::parse(data, &title(name)).ok())
        .flatten()
        .collect();
    if lists.is_empty() {
        return Err("This ZIP has no playlists Vinyl can read.".into());
    }
    Ok(lists)
}

fn title(name: &str) -> String {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let name = stem.replace('_', " ").trim().to_string();
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut out, mut index) = (Vec::new(), Vec::new());
        for (name, text) in files {
            let at = out.len() as u32;
            let size = (text.len() as u32).to_le_bytes();
            let name_len = (name.len() as u16).to_le_bytes();
            out.extend(b"PK\x03\x04");
            out.extend([0u8; 14]);
            out.extend(size);
            out.extend(size);
            out.extend(name_len);
            out.extend([0u8; 2]);
            out.extend(name.as_bytes());
            out.extend(text.as_bytes());
            index.extend(b"PK\x01\x02");
            index.extend([0u8; 16]);
            index.extend(size);
            index.extend(size);
            index.extend(name_len);
            index.extend([0u8; 12]);
            index.extend(at.to_le_bytes());
            index.extend(name.as_bytes());
        }
        let start = out.len() as u32;
        let count = (files.len() as u16).to_le_bytes();
        out.extend(&index);
        out.extend(b"PK\x05\x06");
        out.extend([0u8; 4]);
        out.extend(count);
        out.extend(count);
        out.extend((index.len() as u32).to_le_bytes());
        out.extend(start.to_le_bytes());
        out.extend([0u8; 2]);
        out
    }

    #[test]
    fn reads_every_playlist_in_a_zip() {
        let song = "Track Name,Artist Name(s)\nUno,Ana\n";
        let lists = read_zip(&zip(&[("spotify/liked_songs.csv", song), ("spotify/mi_viaje.csv", song), ("leeme.txt", "hola")])).unwrap();
        assert_eq!(lists.len(), 2);
        assert!(lists[0].liked && !lists[1].liked);
        assert_eq!(lists[1].name, "Mi viaje");
        assert!(read_zip(&zip(&[("leeme.txt", "hola")])).is_err());
    }
}
