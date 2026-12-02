use std::collections::BTreeMap;

use walkman_shared::Track;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Home,
    Albums,
    Artists,
    Playlists,
    Settings,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<i32>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArtistRow {
    pub name: String,
    pub albums: usize,
    pub tracks: usize,
}

pub fn albums(tracks: &[Track]) -> Vec<Album> {
    let mut map: BTreeMap<String, Album> = BTreeMap::new();
    for track in tracks {
        let entry = map.entry(track.album_id.clone()).or_insert_with(|| Album {
            id: track.album_id.clone(),
            title: track.album.clone(),
            artist: track.artist.clone(),
            year: track.year,
            tracks: Vec::new(),
        });
        entry.tracks.push(track.clone());
    }
    let mut out: Vec<Album> = map.into_values().collect();
    for album in &mut out {
        album.tracks.sort_by_key(|t| (t.disc_no.unwrap_or(0), t.track_no.unwrap_or(0)));
    }
    out.sort_by(|a, b| {
        a.artist
            .to_lowercase()
            .cmp(&b.artist.to_lowercase())
            .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    out
}

pub fn artists(tracks: &[Track]) -> Vec<ArtistRow> {
    let mut counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for track in tracks {
        let entry = counts.entry(track.artist.clone()).or_insert((0, 0));
        entry.1 += 1;
    }
    for album in albums(tracks) {
        if let Some(entry) = counts.get_mut(&album.artist) {
            entry.0 += 1;
        }
    }

    let mut out: Vec<ArtistRow> = counts
        .into_iter()
        .map(|(name, (albums, tracks))| ArtistRow {
            name,
            albums,
            tracks,
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn cover_url(album_id: &str, album_title: &str) -> String {
    let encoded = js_sys::encode_uri_component(album_title)
        .as_string()
        .unwrap_or_default();
    format!("/media/cover/{album_id}?name={encoded}")
}

pub fn fmt_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "0:00".to_string();
    }
    let total = seconds as u64;
    format!("{}:{:02}", total / 60, total % 60)
}
