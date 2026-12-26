pub mod csv;
pub mod links;
pub mod files;
pub mod handed;
pub mod later;
pub mod matcher;
pub mod spotify;
pub mod watch;

use crate::youtube::models::SongItem;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportTrack {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<i64>,
    pub isrc: Option<String>,
    pub song: Option<SongItem>,
    pub cover: Option<String>,
    pub added_at: Option<i64>,
}

impl ImportTrack {
    pub fn label(&self) -> String {
        if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} · {}", self.title, self.artist)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportList {
    pub name: String,
    pub tracks: Vec<ImportTrack>,
    pub partial: bool,
    pub saved_as: Option<String>,
    pub liked: bool,
}
