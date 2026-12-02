//! État persistant du serveur : bibliothèque, réglages, playlists, reprise de lecture.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use anyhow::Result;
use walkman_shared::{
    fnv1a, now_ms, Library, PlayerState, Playlist, ScanStatus, Settings, Track,
};

use crate::scan;

pub struct Store {
    pub data_dir: PathBuf,
    pub covers_dir: PathBuf,
    library: RwLock<Library>,
    scan: RwLock<ScanStatus>,
    settings: RwLock<Settings>,
    playlists: RwLock<Vec<Playlist>>,
    state: RwLock<PlayerState>,
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Lit les réglages en acceptant l'ancien format à dossier unique (`music_dir`).
fn load_settings(path: &Path) -> Settings {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Settings::default();
    };
    if let Ok(settings) = serde_json::from_str::<Settings>(&raw) {
        return settings;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Settings::default();
    };
    let mut settings = Settings::default();
    if let Some(theme) = value.get("theme").and_then(|v| serde_json::from_value(v.clone()).ok()) {
        settings.theme = theme;
    }
    if let Some(lan_share) = value.get("lan_share").and_then(|v| v.as_bool()) {
        settings.lan_share = lan_share;
    }
    if let Some(dir) = value.get("music_dir").and_then(|v| v.as_str()) {
        if !dir.trim().is_empty() {
            settings.music_dirs.push(dir.to_string());
        }
    }
    settings
}

pub fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

impl Store {
    pub fn open(data_dir: PathBuf) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&data_dir)?;
        let covers_dir = data_dir.join("covers");
        std::fs::create_dir_all(&covers_dir)?;

        let settings = load_settings(&data_dir.join("settings.json"));
        let library: Library = read_json(&data_dir.join("library.json")).unwrap_or_default();
        let playlists: Vec<Playlist> = read_json(&data_dir.join("playlists.json")).unwrap_or_default();
        let state: PlayerState = read_json(&data_dir.join("state.json")).unwrap_or_default();

        Ok(Arc::new(Self {
            data_dir,
            covers_dir,
            library: RwLock::new(library),
            scan: RwLock::new(ScanStatus::default()),
            settings: RwLock::new(settings),
            playlists: RwLock::new(playlists),
            state: RwLock::new(state),
        }))
    }

    pub fn library(&self) -> Library {
        self.library.read().unwrap().clone()
    }

    pub fn track(&self, id: &str) -> Option<Track> {
        self.library
            .read()
            .unwrap()
            .tracks
            .iter()
            .find(|t| t.id == id)
            .cloned()
    }

    pub fn cover_file(&self, album_id: &str) -> Option<PathBuf> {
        for ext in ["jpg", "png", "webp"] {
            let path = self.covers_dir.join(format!("{album_id}.{ext}"));
            if path.exists() {
                return Some(path);
            }
        }
        None
    }

    pub fn scan_status(&self) -> ScanStatus {
        self.scan.read().unwrap().clone()
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    pub fn put_settings(&self, settings: Settings) -> Result<Settings> {
        {
            let mut state = self.state.write().unwrap();
            state.theme = settings.theme;
            state.updated_at = now_ms();
            write_json(&self.data_dir.join("state.json"), &*state)?;
        }
        *self.settings.write().unwrap() = settings.clone();
        write_json(&self.data_dir.join("settings.json"), &settings)?;
        Ok(settings)
    }

    pub fn playlists(&self) -> Vec<Playlist> {
        self.playlists.read().unwrap().clone()
    }

    fn save_playlists(&self) -> Result<()> {
        write_json(&self.data_dir.join("playlists.json"), &*self.playlists.read().unwrap())
    }

    pub fn create_playlist(&self, name: String) -> Result<Playlist> {
        let playlist = Playlist {
            id: fnv1a(&format!("{}-{}", now_ms(), name)),
            name,
            track_ids: Vec::new(),
            created_at: now_ms(),
        };
        self.playlists.write().unwrap().push(playlist.clone());
        self.save_playlists()?;
        Ok(playlist)
    }

    pub fn delete_playlist(&self, id: &str) -> Result<bool> {
        let mut playlists = self.playlists.write().unwrap();
        let before = playlists.len();
        playlists.retain(|p| p.id != id);
        let removed = playlists.len() != before;
        drop(playlists);
        if removed {
            self.save_playlists()?;
        }
        Ok(removed)
    }

    pub fn rename_playlist(&self, id: &str, name: String) -> Result<bool> {
        let mut playlists = self.playlists.write().unwrap();
        let mut found = false;
        if let Some(playlist) = playlists.iter_mut().find(|p| p.id == id) {
            playlist.name = name;
            found = true;
        }
        drop(playlists);
        if found {
            self.save_playlists()?;
        }
        Ok(found)
    }

    pub fn add_to_playlist(&self, id: &str, track_id: String) -> Result<bool> {
        let mut playlists = self.playlists.write().unwrap();
        let mut found = false;
        if let Some(playlist) = playlists.iter_mut().find(|p| p.id == id) {
            if !playlist.track_ids.contains(&track_id) {
                playlist.track_ids.push(track_id);
            }
            found = true;
        }
        drop(playlists);
        if found {
            self.save_playlists()?;
        }
        Ok(found)
    }

    pub fn remove_from_playlist(&self, id: &str, track_id: &str) -> Result<bool> {
        let mut playlists = self.playlists.write().unwrap();
        let mut found = false;
        if let Some(playlist) = playlists.iter_mut().find(|p| p.id == id) {
            playlist.track_ids.retain(|t| t != track_id);
            found = true;
        }
        drop(playlists);
        if found {
            self.save_playlists()?;
        }
        Ok(found)
    }

    pub fn state(&self) -> PlayerState {
        self.state.read().unwrap().clone()
    }

    pub fn put_state(&self, state: PlayerState) -> Result<PlayerState> {
        *self.state.write().unwrap() = state.clone();
        write_json(&self.data_dir.join("state.json"), &state)?;
        Ok(state)
    }

    /// Lance un scan en tâche de fond (un seul à la fois) sur tous les dossiers.
    pub fn start_scan(self: &Arc<Self>, roots: Vec<PathBuf>) {
        {
            let mut status = self.scan.write().unwrap();
            if status.running {
                return;
            }
            *status = ScanStatus {
                running: true,
                scanned: 0,
                total: 0,
                current: String::new(),
                message: None,
            };
        }

        let roots_text: Vec<String> = roots
            .iter()
            .map(|root| root.to_string_lossy().to_string())
            .collect();

        let store = Arc::clone(self);
        let progress_store = Arc::clone(self);
        std::thread::spawn(move || {
            let outcome = scan::scan_dirs(&roots, &store.covers_dir, move |scanned, total, current| {
                if let Ok(mut status) = progress_store.scan.write() {
                    status.scanned = scanned;
                    status.total = total;
                    status.current = current.to_string();
                }
            });

            let library = Library {
                music_dirs: roots_text,
                scanned_at: Some(now_ms()),
                tracks: outcome.tracks,
                errors: outcome.errors,
            };
            let count = library.tracks.len();
            *store.library.write().unwrap() = library.clone();

            let message = match write_json(&store.data_dir.join("library.json"), &library) {
                Ok(_) => format!("{count} pistes indexées"),
                Err(error) => format!("{count} pistes indexées (cache non écrit : {error:#})"),
            };

            if let Ok(mut status) = store.scan.write() {
                status.running = false;
                status.scanned = count as u64;
                status.total = count as u64;
                status.current = String::new();
                status.message = Some(message);
            }
        });
    }
}
