//! Handlers JSON de l'API et garde-fou du mode LAN.

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use walkman_core::store::Store;
use walkman_shared::{now_ms, PlayerState, Playlist, Settings};

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<Store>,
    pub lan: bool,
    pub token: Option<String>,
    pub port: u16,
}

fn internal(error: anyhow::Error) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": format!("{error:#}") })),
    )
        .into_response()
}

pub async fn guard(State(state): State<AppState>, req: Request, next: Next) -> Response {
    if !state.lan {
        return next.run(req).await;
    }
    let Some(expected) = state.token.as_deref() else {
        return next.run(req).await;
    };

    let query_token = req.uri().query().and_then(|query| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix("t=").map(|value| value.to_string()))
    });
    let cookie_ok = req
        .headers()
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .map(|cookies| {
            cookies
                .split(';')
                .any(|cookie| cookie.trim() == format!("walkman_token={expected}"))
        })
        .unwrap_or(false);
    let query_ok = query_token.as_deref() == Some(expected);

    if !(cookie_ok || query_ok) {
        return (
            StatusCode::UNAUTHORIZED,
            "Token requis : ouvre l'URL affichée dans la console du serveur.",
        )
            .into_response();
    }

    let mut response = next.run(req).await;
    if query_ok && !cookie_ok {
        let cookie = format!("walkman_token={expected}; Path=/; Max-Age=604800; SameSite=Lax");
        if let Ok(value) = HeaderValue::from_str(&cookie) {
            response.headers_mut().append(header::SET_COOKIE, value);
        }
    }
    response
}

pub async fn health(State(state): State<AppState>) -> impl IntoResponse {
    Json(json!({
        "ok": true,
        "name": "Walkman II",
        "version": env!("CARGO_PKG_VERSION"),
        "lan": state.lan,
        "port": state.port,
        "has_token": state.token.is_some(),
        "tracks": state.store.library().tracks.len(),
        "storage": storage_readable(),
    }))
}

/// Sur Android, l'application ne voit `/storage/emulated/0` que si
/// l'autorisation « tous les fichiers » est accordée : sinon les dossiers
/// semblent vides et un ajout répond 400.
fn storage_readable() -> bool {
    #[cfg(target_os = "android")]
    {
        std::fs::read_dir("/storage/emulated/0").is_ok()
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}

/// Dossier musical par défaut sur Android quand les réglages sont encore vides
/// (premier lancement sans autorisation, puis autorisation accordée).
fn default_music_dir() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        let dir = PathBuf::from("/storage/emulated/0/Music");
        if dir.is_dir() {
            Some(dir)
        } else {
            None
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

pub async fn library(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.store.library())
}

pub async fn scan_status(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.store.scan_status())
}

#[derive(Deserialize)]
pub struct ScanRequest {
    pub dirs: Option<Vec<String>>,
}

pub async fn start_scan(
    State(state): State<AppState>,
    body: Option<Json<ScanRequest>>,
) -> Response {
    let requested = match body.and_then(|Json(body)| body.dirs) {
        Some(dirs) => {
            let cleaned: Vec<String> = dirs
                .into_iter()
                .map(|dir| dir.trim().to_string())
                .filter(|dir| !dir.is_empty() && PathBuf::from(dir).is_dir())
                .collect();
            if cleaned.is_empty() {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "Aucun dossier valide" })),
                )
                    .into_response();
            }
            let mut settings = state.store.settings();
            settings.music_dirs = cleaned.clone();
            let _ = state.store.put_settings(settings);
            cleaned
        }
        None => {
            let saved = state.store.settings().music_dirs;
            if !saved.is_empty() {
                saved
            } else if let Some(dir) = default_music_dir() {
                let text = dir.to_string_lossy().to_string();
                let mut settings = state.store.settings();
                settings.music_dirs = vec![text.clone()];
                let _ = state.store.put_settings(settings);
                vec![text]
            } else {
                saved
            }
        }
    };

    let roots = existing_dirs(&Settings {
        music_dirs: requested.clone(),
        ..state.store.settings()
    });
    if roots.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Aucun dossier musical configuré" })),
        )
            .into_response();
    }

    state.store.start_scan(roots);
    (
        StatusCode::ACCEPTED,
        Json(json!({ "started": true, "dirs": requested })),
    )
        .into_response()
}

pub async fn get_settings(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.store.settings())
}

pub async fn put_settings(
    State(state): State<AppState>,
    Json(settings): Json<Settings>,
) -> Response {
    let previous = state.store.settings();
    match state.store.put_settings(settings) {
        Ok(saved) => {
            if saved.music_dirs != previous.music_dirs {
                let roots = existing_dirs(&saved);
                if !roots.is_empty() {
                    state.store.start_scan(roots);
                }
            }
            Json(saved).into_response()
        }
        Err(error) => internal(error),
    }
}

pub async fn get_state(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.store.state())
}

pub async fn put_state(State(state): State<AppState>, Json(mut next): Json<PlayerState>) -> Response {
    next.volume = next.volume.clamp(0.0, 1.0);
    next.updated_at = now_ms();
    match state.store.put_state(next) {
        Ok(saved) => Json(saved).into_response(),
        Err(error) => internal(error),
    }
}

pub async fn list_playlists(State(state): State<AppState>) -> Json<Vec<Playlist>> {
    Json(state.store.playlists())
}

#[derive(Deserialize)]
pub struct CreatePlaylist {
    pub name: String,
}

pub async fn create_playlist(
    State(state): State<AppState>,
    Json(body): Json<CreatePlaylist>,
) -> Response {
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return (StatusCode::BAD_REQUEST, "Nom vide").into_response();
    }
    match state.store.create_playlist(name) {
        Ok(playlist) => (StatusCode::CREATED, Json(playlist)).into_response(),
        Err(error) => internal(error),
    }
}

#[derive(Deserialize)]
pub struct RenamePlaylist {
    pub name: String,
}

pub async fn rename_playlist(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<RenamePlaylist>,
) -> Response {
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return (StatusCode::BAD_REQUEST, "Nom vide").into_response();
    }
    match state.store.rename_playlist(&id, name) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "Playlist inconnue").into_response(),
        Err(error) => internal(error),
    }
}

pub async fn delete_playlist(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.delete_playlist(&id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "Playlist inconnue").into_response(),
        Err(error) => internal(error),
    }
}

#[derive(Deserialize)]
pub struct TrackRef {
    pub track_id: String,
}

pub async fn add_track(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<TrackRef>,
) -> Response {
    if state.store.track(&body.track_id).is_none() {
        return (StatusCode::NOT_FOUND, "Piste inconnue").into_response();
    }
    match state.store.add_to_playlist(&id, body.track_id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "Playlist inconnue").into_response(),
        Err(error) => internal(error),
    }
}

#[derive(Deserialize)]
pub struct RemoveTrack {
    pub track_id: String,
}

#[derive(Serialize)]
pub struct BrowseEntry {
    pub name: String,
    pub path: String,
}

#[derive(Serialize)]
pub struct BrowseListing {
    pub path: String,
    pub parent: Option<String>,
    pub dirs: Vec<BrowseEntry>,
    pub roots: Vec<BrowseEntry>,
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
}

#[cfg(target_os = "android")]
const ANDROID_STORAGE: &str = "/storage/emulated/0";

fn quick_roots() -> Vec<BrowseEntry> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    {
        for letter in b'A'..=b'Z' {
            let path = format!("{}:\\", letter as char);
            if std::path::Path::new(&path).is_dir() {
                roots.push(BrowseEntry {
                    name: format!("{}:", letter as char),
                    path,
                });
            }
        }
    }
    #[cfg(target_os = "android")]
    {
        let storage = std::path::Path::new(ANDROID_STORAGE);
        roots.push(BrowseEntry {
            name: "Stockage".to_string(),
            path: ANDROID_STORAGE.to_string(),
        });
        for (label, folder) in [
            ("Musique", "Music"),
            ("Téléchargements", "Download"),
            ("Documents", "Documents"),
            ("Sonneries", "Ringtones"),
        ] {
            let path = storage.join(folder);
            if path.is_dir() {
                roots.push(BrowseEntry {
                    name: label.to_string(),
                    path: path.to_string_lossy().to_string(),
                });
            }
        }
    }
    #[cfg(all(not(windows), not(target_os = "android")))]
    {
        roots.push(BrowseEntry {
            name: "/".to_string(),
            path: "/".to_string(),
        });
    }
    if let Some(home) = home_dir() {
        roots.push(BrowseEntry {
            name: "Maison".to_string(),
            path: home.to_string_lossy().to_string(),
        });
        let music = home.join("Music");
        if music.is_dir() {
            roots.push(BrowseEntry {
                name: "Musique".to_string(),
                path: music.to_string_lossy().to_string(),
            });
        }
    }

    let mut seen = std::collections::HashSet::new();
    roots.retain(|entry| seen.insert(entry.path.clone()));
    roots
}

/// Point de départ de l'explorateur quand aucun dossier n'est configuré.
fn default_browse_start() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        PathBuf::from(ANDROID_STORAGE)
    }
    #[cfg(all(not(windows), not(target_os = "android")))]
    {
        PathBuf::from("/")
    }
    #[cfg(windows)]
    {
        PathBuf::from("C:\\")
    }
}

/// Enlève le préfixe verbatim `\\?\` que renvoie `canonicalize` sous Windows.
fn strip_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy().into_owned();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest.to_string())
    } else {
        path
    }
}

fn listing(start: PathBuf) -> BrowseListing {
    let path = strip_verbatim(start.canonicalize().unwrap_or(start));
    let mut dirs = Vec::new();
    if let Ok(read) = std::fs::read_dir(&path) {
        for entry in read.flatten() {
            let candidate = entry.path();
            if !candidate.is_dir() {
                continue;
            }
            let name = match candidate.file_name().and_then(|name| name.to_str()) {
                Some(name) => name.to_string(),
                None => continue,
            };
            if name.starts_with('$') || name == "System Volume Information" {
                continue;
            }
            dirs.push(BrowseEntry {
                name,
                path: candidate.to_string_lossy().to_string(),
            });
        }
    }
    dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

    BrowseListing {
        path: path.to_string_lossy().to_string(),
        parent: path.parent().map(|parent| parent.to_string_lossy().to_string()),
        dirs,
        roots: quick_roots(),
    }
}

#[derive(Deserialize)]
pub struct FolderRequest {
    pub path: String,
}

#[derive(Deserialize)]
pub struct FolderQuery {
    pub path: String,
}

fn normalize_dir(text: &str) -> String {
    crate::path_key(text)
}

fn existing_dirs(settings: &Settings) -> Vec<PathBuf> {
    settings
        .music_dirs
        .iter()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .collect()
}

/// Ajoute un dossier à la bibliothèque puis relance le scan.
pub async fn add_folder(State(state): State<AppState>, Json(body): Json<FolderRequest>) -> Response {
    let raw = body.path.trim().to_string();
    if raw.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Chemin vide" })),
        )
            .into_response();
    }

    let path = PathBuf::from(&raw);
    if !path.is_dir() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("Dossier introuvable : {raw}") })),
        )
            .into_response();
    }

    let clean = strip_verbatim(path.canonicalize().unwrap_or(path))
        .to_string_lossy()
        .to_string();

    let mut settings = state.store.settings();
    if !settings
        .music_dirs
        .iter()
        .any(|dir| normalize_dir(dir) == normalize_dir(&clean))
    {
        settings.music_dirs.push(clean);
    }

    match state.store.put_settings(settings) {
        Ok(saved) => {
            state.store.start_scan(existing_dirs(&saved));
            Json(saved).into_response()
        }
        Err(error) => internal(error),
    }
}

/// Retire un dossier de la bibliothèque puis rescanne le reste.
pub async fn remove_folder(
    State(state): State<AppState>,
    Query(query): Query<FolderQuery>,
) -> Response {
    let target = normalize_dir(&query.path);
    let mut settings = state.store.settings();
    settings.music_dirs.retain(|dir| normalize_dir(dir) != target);

    match state.store.put_settings(settings) {
        Ok(saved) => {
            state.store.start_scan(existing_dirs(&saved));
            Json(saved).into_response()
        }
        Err(error) => internal(error),
    }
}

#[derive(Deserialize)]
pub struct BrowseQuery {
    pub path: Option<String>,
}

/// Parcourt le disque pour choisir le dossier musical depuis l'interface.
pub async fn browse(State(state): State<AppState>, Query(query): Query<BrowseQuery>) -> Response {
    let start = match query.path.filter(|path| !path.trim().is_empty()) {
        Some(path) => PathBuf::from(path),
        None => state
            .store
            .settings()
            .music_dirs
            .first()
            .map(PathBuf::from)
            .or_else(home_dir)
            .unwrap_or_else(default_browse_start),
    };

    match tokio::task::spawn_blocking(move || listing(start)).await {
        Ok(result) => Json(result).into_response(),
        Err(error) => internal(anyhow::anyhow!(error)),
    }
}

pub async fn remove_track(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(body): Query<RemoveTrack>,
) -> Response {
    match state.store.remove_from_playlist(&id, &body.track_id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "Playlist inconnue").into_response(),
        Err(error) => internal(error),
    }
}
