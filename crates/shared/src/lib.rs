//! Types partagés entre le serveur, le noyau et l'interface Yew (WASM).

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_id: String,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<i32>,
    pub duration_ms: u64,
    pub format: String,
    pub size: u64,
    /// Le navigateur sait-il lire ce format ?
    pub playable: bool,
    /// Chemin absolu, utile côté serveur et pour les réglages.
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Library {
    #[serde(default)]
    pub music_dirs: Vec<String>,
    pub scanned_at: Option<u64>,
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ScanStatus {
    pub running: bool,
    pub scanned: u64,
    pub total: u64,
    pub current: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    #[default]
    Cassette,
    Graphite,
    Aurora,
}

impl Theme {
    pub fn key(self) -> &'static str {
        match self {
            Theme::Cassette => "cassette",
            Theme::Graphite => "graphite",
            Theme::Aurora => "aurora",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Theme::Cassette => "Cassette Deck",
            Theme::Graphite => "Graphite",
            Theme::Aurora => "Aurora",
        }
    }

    pub fn all() -> [Theme; 3] {
        [Theme::Cassette, Theme::Graphite, Theme::Aurora]
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    #[serde(default)]
    pub music_dirs: Vec<String>,
    pub theme: Theme,
    pub lan_share: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            music_dirs: Vec::new(),
            theme: Theme::Cassette,
            lan_share: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlayerState {
    pub track_id: Option<String>,
    pub position_ms: u64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub theme: Theme,
    pub updated_at: u64,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            track_id: None,
            position_ms: 0,
            volume: 0.85,
            shuffle: false,
            repeat: RepeatMode::Off,
            theme: Theme::Cassette,
            updated_at: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub track_ids: Vec<String>,
    pub created_at: u64,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Petit hachage FNV-1a, stable entre les builds (contrairement à DefaultHasher).
pub fn fnv1a(input: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in input.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}
