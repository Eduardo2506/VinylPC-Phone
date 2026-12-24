use super::{ImportList, ImportTrack};
use crate::youtube::models::{ArtistRef, SongItem};

pub const LIKED_NAME: &str = "Liked songs";
const NOT_A_PLAYLIST: &str = "This file has no songs Vinyl can read. Export it as CSV from TuneMyMusic or Exportify.";

fn is_liked_name(name: &str) -> bool {
    matches!(header_key(name).as_str(), "liked" | "liked songs" | "canciones que te gustan" | "tus me gusta" | "titres likés" | "músicas curtidas")
}

pub fn parse(bytes: &[u8], fallback_name: &str) -> Result<Vec<ImportList>, String> {
    let text = decode(bytes);
    let rows: Vec<Vec<String>> = split_rows(&text).into_iter().filter(|r| r.iter().any(|c| !c.trim().is_empty())).collect();
    let header: Vec<String> = rows.first().ok_or(NOT_A_PLAYLIST)?.iter().map(|h| header_key(h)).collect();
    let column = |names: &[&str]| names.iter().find_map(|n| header.iter().position(|h| h == n));

    let exportify = header.len() >= 17 && rows.iter().skip(1).all(|r| r.first().is_some_and(|c| c.starts_with("spotify:")));
    let spotify_column = |at: usize| exportify.then_some(at);

    let title_at = spotify_column(1).or_else(|| column(&["track name", "track", "title", "song", "song name", "name", "nombre de la canción", "canción", "título"])).ok_or(NOT_A_PLAYLIST)?;
    let artist_at = spotify_column(3).or_else(|| column(&["artist name", "artist name(s)", "artist", "artists", "artist names", "nombre(s) del artista", "nombre del artista", "artista", "artistas"]));
    let album_at = spotify_column(5).or_else(|| column(&["album", "album name", "album title", "nombre del álbum", "álbum"]));
    let playlist_at = column(&["playlist name", "playlist", "nombre de la lista", "lista"]);
    let type_at = column(&["type"]);
    let duration_ms_at = spotify_column(12).or_else(|| column(&["duration (ms)", "duration ms", "track duration (ms)"]));
    let duration_at = column(&["duration", "length", "time", "duración"]);
    let isrc_at = spotify_column(16).or_else(|| column(&["isrc", "track isrc"]));
    let added_at = spotify_column(18).or_else(|| column(&["added at", "added_at", "date added"]));
    let video_at = column(&["video id", "youtube id", "videoid"]);

    let mut lists: Vec<ImportList> = Vec::new();
    for row in rows.iter().skip(1) {
        let cell = |at: Option<usize>| at.and_then(|i| row.get(i)).map(|c| c.trim()).filter(|c| !c.is_empty());
        let kind = cell(type_at).map(str::to_lowercase);
        let liked = matches!(kind.as_deref(), Some("favorite" | "favorites" | "liked" | "liked songs"));
        if !liked && !matches!(kind.as_deref(), None | Some("playlist" | "track" | "song")) {
            continue;
        }
        let Some(title) = cell(Some(title_at)) else { continue };
        let artist = cell(artist_at).unwrap_or_default().replace("\\,", ",");
        let artist = artist.as_str();
        let video_id = cell(video_at).filter(|id| id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
        if artist.is_empty() && video_id.is_none() {
            continue;
        }
        let duration_ms = cell(duration_ms_at).and_then(|d| d.parse::<i64>().ok()).or_else(|| cell(duration_at).and_then(clock_ms)).filter(|d| *d > 0);
        let song = video_id.map(|id| SongItem {
            id: id.to_string(),
            title: title.to_string(),
            artists: vec![ArtistRef { name: artist.to_string(), id: None }],
            album: None,
            duration: duration_ms.map(|d| d / 1000),
            thumbnail: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
            explicit: false,
            music_video_type: None,
            source: None,
        });
        let track = ImportTrack {
            title: title.to_string(),
            artist: artist.to_string(),
            album: cell(album_at).map(str::to_string),
            duration_ms,
            isrc: cell(isrc_at).map(str::to_string),
            song,
            cover: None,
            added_at: cell(added_at).and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok()).map(|at| at.timestamp_millis()),
        };
        let liked = liked || (cell(playlist_at).is_none() && is_liked_name(fallback_name));
        let name = if liked { LIKED_NAME } else { cell(playlist_at).unwrap_or(fallback_name) };
        match lists.iter_mut().find(|l| l.name == name && l.liked == liked) {
            Some(list) => list.tracks.push(track),
            None => lists.push(ImportList { name: name.to_string(), tracks: vec![track], partial: false, saved_as: None, liked }),
        }
    }
    if lists.is_empty() {
        return Err(NOT_A_PLAYLIST.into());
    }
    Ok(lists)
}

fn decode(bytes: &[u8]) -> String {
    let wide = |order: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|p| order([p[0], p[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.trim_start_matches('\u{feff}').to_string(),
            Err(_) => bytes.iter().map(|b| *b as char).collect(),
        },
    }
}

fn header_key(name: &str) -> String {
    name.replace('_', " ").to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clock_ms(text: &str) -> Option<i64> {
    let parts = text.split(':').map(|p| p.trim().parse::<i64>().ok()).collect::<Option<Vec<_>>>()?;
    if parts.len() > 3 {
        return None;
    }
    Some(parts.iter().fold(0, |total, part| total * 60 + part) * 1000)
}

fn split_rows(text: &str) -> Vec<Vec<String>> {
    let header = text.lines().next().unwrap_or_default();
    let count = |c: char| header.matches(c).count();
    let delimiter = [',', ';', '\t'].into_iter().rev().max_by_key(|c| count(*c)).unwrap_or(',');
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            _ if quoted => field.push(c),
            '"' => quoted = true,
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ if c == delimiter => row.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tunemymusic_with_quotes_and_favorites() {
        let text = "\u{feff}Track name,Artist name,Album,Playlist name,Type,ISRC\r\n\"Hello, \"\"World\"\"\",Ana,Uno,Viaje,Playlist,USAAA1234567\r\nCanción,Luis,,,Favorite,\r\nIgnorado,Luis,,,Artist,\r\n";
        let lists = parse(text.as_bytes(), "archivo").unwrap();
        assert_eq!(lists.len(), 2);
        assert_eq!(lists[0].name, "Viaje");
        assert_eq!(lists[0].tracks[0].title, "Hello, \"World\"");
        assert_eq!(lists[0].tracks[0].isrc.as_deref(), Some("USAAA1234567"));
        assert_eq!((lists[1].name.as_str(), lists[1].liked, lists[0].liked), (LIKED_NAME, true, false));
        assert_eq!(lists[1].tracks.len(), 1);
    }

    #[test]
    fn reads_exportify_and_semicolons() {
        let exportify = "Track URI,Track Name,Album Name,Artist Name(s),Duration (ms)\nspotify:track:1,One,Alb,\"A, B\",61000\n";
        let lists = parse(exportify.as_bytes(), "Mi lista").unwrap();
        assert_eq!((lists[0].name.as_str(), lists[0].tracks[0].duration_ms), ("Mi lista", Some(61_000)));
        assert!(parse(exportify.as_bytes(), "Liked_Songs").unwrap()[0].liked);
        let excel = "Title;Artist;Duration\nUno;Ana;3:25\n";
        assert_eq!(parse(excel.as_bytes(), "x").unwrap()[0].tracks[0].duration_ms, Some(205_000));
    }

    #[test]
    fn reads_exportify_in_any_language() {
        let header = "URI de la canción,Nombre de la canción,URI(s) del artista,Nombre(s) del artista,URI del álbum,Nombre del álbum,URI(s) del artista del álbum,Nombre(s) del artista del álbum,Fecha,Imagen,Disco,Pista,Duración de la canción (ms),Vista previa,Explícita,Popularidad,ISRC,Añadida por,Añadida el";
        let row = r#""spotify:track:1","EARFQUAKE","spotify:artist:1","Tyler\, The Creator","spotify:album:1","IGOR","spotify:artist:1","Tyler\, The Creator","2019","https://i","1","2","190066","","true","80","USQX91901108","","2026""#;
        for header in [header, &header.replace("canción", "曲")] {
            let list = &parse(format!("{header}\n{row}\n").as_bytes(), "liked").unwrap()[0];
            let track = &list.tracks[0];
            assert!(list.liked);
            assert_eq!((track.title.as_str(), track.artist.as_str(), track.album.as_deref()), ("EARFQUAKE", "Tyler, The Creator", Some("IGOR")));
            assert_eq!((track.duration_ms, track.isrc.as_deref()), (Some(190_066), Some("USQX91901108")));
        }
        let albums = "URI del álbum,Nombre del álbum,URI(s) del artista del álbum\nspotify:album:1,IGOR,spotify:artist:1\n";
        assert!(parse(albums.as_bytes(), "saved_albums").is_err());
    }

    #[test]
    fn reads_other_encodings_and_rejects_other_files() {
        let latin = b"Title,Artist\nCanci\xf3n,Jos\xe9\n";
        assert_eq!(parse(latin, "x").unwrap()[0].tracks[0].title, "Canción");
        let mut wide = vec![0xff, 0xfe];
        wide.extend("Title,Artist\nÑu,Ana\n".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(parse(&wide, "x").unwrap()[0].tracks[0].title, "Ñu");
        assert!(parse(b"", "x").is_err());
        assert!(parse(b"a,b\n1,2\n", "x").is_err());
    }
}
