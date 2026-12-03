//! Bibliothèque locale du téléphone : les fichiers choisis sont copiés une fois
//! dans le stockage du navigateur (OPFS), puis relus hors-ligne.
//!
//! Le seul JavaScript non généré par wasm-bindgen vit ici : l'API OPFS,
//! `navigator.storage.persist()`, la MediaSession et le sélecteur de dossier
//! `webkitdirectory` n'ont pas d'équivalent web-sys utilisable tel quel.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use yew::Callback;

use walkman_shared::{fnv1a, Track};

#[wasm_bindgen(inline_js = r#"
const DIR = "walkman-media";
const LS_TRACKS = "walkman.local.tracks";
const LS_MODE = "walkman.mode";
const LS_THEME = "walkman.theme";

function readTracks() {
  try { return JSON.parse(localStorage.getItem(LS_TRACKS) || "[]"); } catch (_) { return []; }
}
function writeTracks(list) { localStorage.setItem(LS_TRACKS, JSON.stringify(list)); }

async function mediaDir() {
  const root = await navigator.storage.getDirectory();
  return await root.getDirectoryHandle(DIR, { create: true });
}

function durationOf(file) {
  return new Promise((resolve) => {
    const audio = document.createElement("audio");
    const url = URL.createObjectURL(file);
    let settled = false;
    const finish = (value) => {
      if (settled) return;
      settled = true;
      URL.revokeObjectURL(url);
      audio.src = "";
      resolve(value);
    };
    audio.preload = "metadata";
    audio.onloadedmetadata = () => finish(Number.isFinite(audio.duration) ? Math.round(audio.duration * 1000) : 0);
    audio.onerror = () => finish(0);
    audio.src = url;
    setTimeout(() => finish(0), 8000);
  });
}

export async function walkmanImport(onProgress) {
  const files = await new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.webkitdirectory = true;
    input.multiple = true;
    input.accept = "audio/*";
    input.style.display = "none";
    document.body.appendChild(input);
    input.addEventListener("change", () => {
      const list = Array.from(input.files || []);
      input.remove();
      resolve(list);
    }, { once: true });
    input.addEventListener("cancel", () => { input.remove(); resolve([]); }, { once: true });
    input.click();
  });

  if (!files.length) return readTracks();

  const dir = await mediaDir();
  const meta = readTracks();
  const known = new Set(meta.map((item) => item.key));

  for (let i = 0; i < files.length; i++) {
    const file = files[i];
    const rel = file.webkitRelativePath || file.name;
    const key = rel.replace(/[^A-Za-z0-9._-]+/g, "_");
    if (!known.has(key)) {
      const handle = await dir.getFileHandle(key, { create: true });
      const writer = await handle.createWritable();
      await writer.write(file);
      await writer.close();
      const duration = await durationOf(file);
      meta.push({ key, rel, name: file.name, size: file.size, duration });
      known.add(key);
    }
    if (onProgress) onProgress(i + 1, files.length, file.name);
  }

  writeTracks(meta);
  return JSON.stringify(meta);
}

export function walkmanLocalMetaJson() { return JSON.stringify(readTracks()); }

export async function walkmanLocalUrl(key) {
  const dir = await mediaDir();
  const handle = await dir.getFileHandle(key);
  const file = await handle.getFile();
  return URL.createObjectURL(file);
}

export async function walkmanClearLocal() {
  localStorage.removeItem(LS_TRACKS);
  try {
    const root = await navigator.storage.getDirectory();
    await root.removeEntry(DIR, { recursive: true });
  } catch (_) {}
}

export async function walkmanPersist() {
  if (!navigator.storage || !navigator.storage.persist) return false;
  return await navigator.storage.persist();
}

export function walkmanMode() { return localStorage.getItem(LS_MODE) === "local"; }
export function walkmanSetMode(local) { localStorage.setItem(LS_MODE, local ? "local" : "server"); }

export function walkmanTheme() { return localStorage.getItem(LS_THEME) || ""; }

export function walkmanSetTheme(theme) { localStorage.setItem(LS_THEME, theme); }

let mediaCommandHandler = null;
let pendingNative = null;

// Commandes de l'écran verrouillé (Android, via la coquille native) et des
// touches média du navigateur : elles arrivent toutes dans le même rappel.
export function walkmanSetMediaCommand(callback) {
  mediaCommandHandler = callback;
  window.walkmanMediaCommand = (command) => {
    if (mediaCommandHandler) mediaCommandHandler(String(command));
  };
  if ("mediaSession" in navigator) {
    const run = (command) => { if (mediaCommandHandler) mediaCommandHandler(command); };
    try {
      navigator.mediaSession.setActionHandler("play", () => run("play"));
      navigator.mediaSession.setActionHandler("pause", () => run("pause"));
      navigator.mediaSession.setActionHandler("previoustrack", () => run("prev"));
      navigator.mediaSession.setActionHandler("nexttrack", () => run("next"));
      navigator.mediaSession.setActionHandler("seekbackward", () => run("rewind"));
      navigator.mediaSession.setActionHandler("seekforward", () => run("forward"));
    } catch (_) {}
  }
}

// État de lecture envoyé à la MediaSession Android. Le pont peut arriver
// après le premier morceau : la dernière valeur est renvoyée toutes les
// secondes tant qu'elle n'est pas passée.
export function walkmanNativeUpdate(json) {
  pendingNative = json;
  flushNative();
}

function flushNative() {
  if (!pendingNative) return;
  const bridge = window.WalkmanNative;
  if (!bridge || typeof bridge.update !== "function") return;
  try { bridge.update(pendingNative); pendingNative = null; } catch (_) {}
}

setInterval(flushNative, 1000);

export function walkmanMediaSession(json) {
  if (!("mediaSession" in navigator)) return;
  try {
    const meta = JSON.parse(json);
    const artwork = meta.artwork
      ? [{ src: meta.artwork, sizes: "512x512", type: "image/svg+xml" }]
      : [];
    navigator.mediaSession.metadata = new MediaMetadata({
      title: meta.title,
      artist: meta.artist,
      album: meta.album,
      artwork,
    });
  } catch (_) {}
}
"#)]
extern "C" {
    #[wasm_bindgen(catch, js_name = walkmanImport)]
    fn js_import(on_progress: &js_sys::Function) -> Result<js_sys::Promise, JsValue>;

    #[wasm_bindgen(js_name = walkmanLocalMetaJson)]
    fn js_meta() -> String;

    #[wasm_bindgen(catch, js_name = walkmanLocalUrl)]
    fn js_url(key: &str) -> Result<js_sys::Promise, JsValue>;

    #[wasm_bindgen(catch, js_name = walkmanClearLocal)]
    fn js_clear() -> Result<js_sys::Promise, JsValue>;

    #[wasm_bindgen(catch, js_name = walkmanPersist)]
    fn js_persist() -> Result<js_sys::Promise, JsValue>;

    #[wasm_bindgen(js_name = walkmanMode)]
    fn js_mode() -> bool;

    #[wasm_bindgen(js_name = walkmanSetMode)]
    fn js_set_mode(local: bool);

    #[wasm_bindgen(js_name = walkmanTheme)]
    fn js_theme() -> Option<String>;


    #[wasm_bindgen(js_name = walkmanSetTheme)]
    fn js_set_theme(theme: &str);

    #[wasm_bindgen(js_name = walkmanMediaSession)]
    fn js_media_session(json: &str);

    #[wasm_bindgen(js_name = walkmanSetMediaCommand)]
    fn js_set_media_command(callback: &js_sys::Function);

    #[wasm_bindgen(js_name = walkmanNativeUpdate)]
    fn js_native_update(json: &str);
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LocalEntry {
    pub key: String,
    pub rel: String,
    pub name: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub duration: u64,
}

pub fn mode_local() -> bool {
    js_mode()
}

pub fn set_mode(local: bool) {
    js_set_mode(local);
}

pub fn stored_theme() -> Option<String> {
    js_theme()
}

pub fn store_theme(theme: &str) {
    js_set_theme(theme);
}



pub fn meta() -> Vec<LocalEntry> {
    let json = js_meta();
    match serde_json::from_str(&json) {
        Ok(list) => list,
        Err(error) => {
            web_sys::console::log_1(
                &format!("walkman: meta locale illisible ({error}) : {json}").into(),
            );
            Vec::new()
        }
    }
}

pub async fn import(progress: Callback<(u64, u64, String)>) -> Result<Vec<LocalEntry>, String> {
    let callback = Closure::<dyn Fn(f64, f64, String)>::new(
        move |done: f64, total: f64, name: String| {
            progress.emit((done as u64, total as u64, name));
        },
    );
    let promise = js_import(callback.as_ref().unchecked_ref()).map_err(|error| format!("{error:?}"))?;
    let value = JsFuture::from(promise)
        .await
        .map_err(|error| format!("{error:?}"))?;
    drop(callback);
    let json = value
        .as_string()
        .ok_or_else(|| "réponse d'import illisible".to_string())?;
    serde_json::from_str(&json).map_err(|error| error.to_string())
}

pub async fn url(key: &str) -> Result<String, String> {
    let promise = js_url(key).map_err(|error| format!("{error:?}"))?;
    let value = JsFuture::from(promise)
        .await
        .map_err(|error| format!("{error:?}"))?;
    value.as_string().ok_or_else(|| "URL locale illisible".to_string())
}

pub async fn clear() -> Result<(), String> {
    let promise = js_clear().map_err(|error| format!("{error:?}"))?;
    JsFuture::from(promise)
        .await
        .map_err(|error| format!("{error:?}"))?;
    Ok(())
}

pub async fn persist() -> bool {
    match js_persist() {
        Ok(promise) => JsFuture::from(promise)
            .await
            .map(|value| value.as_bool().unwrap_or(false))
            .unwrap_or(false),
        Err(_) => false,
    }
}

/// Enregistre le rappel qui reçoit « next », « prev », « forward »,
/// « rewind », « toggle », « play », « pause » et « seek:<secondes> ».
pub fn set_media_command(callback: &js_sys::Function) {
    js_set_media_command(callback);
}

pub fn native_update(json: &str) {
    js_native_update(json);
}

pub fn media_session(title: &str, artist: &str, album: &str, artwork: &str) {
    let payload = serde_json::json!({
        "title": title,
        "artist": artist,
        "album": album,
        "artwork": if artwork.is_empty() { None } else { Some(artwork) },
    });
    js_media_session(&payload.to_string());
}

fn split_track_number(stem: &str) -> (Option<u32>, String) {
    let trimmed = stem.trim();
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 3 {
        return (None, trimmed.to_string());
    }
    let rest = trimmed[digits.len()..].trim_start();
    let rest = rest
        .strip_prefix('-')
        .or_else(|| rest.strip_prefix('.'))
        .or_else(|| rest.strip_prefix('_'))
        .or_else(|| rest.strip_prefix(')'))
        .unwrap_or(rest)
        .trim_start();
    if rest.is_empty() {
        return (None, trimmed.to_string());
    }
    (digits.parse().ok(), rest.to_string())
}

fn browser_playable(ext: &str) -> bool {
    matches!(ext, "mp3" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wav")
}

pub fn to_tracks(entries: &[LocalEntry]) -> Vec<Track> {
    let mut tracks: Vec<Track> = entries
        .iter()
        .map(|entry| {
            let (stem, ext) = match entry.name.rsplit_once('.') {
                Some((stem, ext)) => (stem, ext.to_ascii_lowercase()),
                None => (entry.name.as_str(), String::new()),
            };
            let (track_no, clean) = split_track_number(stem);
            let (artist, title) = match clean.split_once(" - ") {
                Some((artist, title)) => (
                    artist.trim().to_string(),
                    title.trim().to_string(),
                ),
                None => ("Artiste inconnu".to_string(), clean),
            };

            let segments: Vec<&str> = entry.rel.split('/').collect();
            let album = if segments.len() >= 2 {
                segments[segments.len() - 2].to_string()
            } else {
                "Sans album".to_string()
            };

            let album_id = fnv1a(&format!(
                "{}\u{1f}{}",
                artist.to_lowercase(),
                album.to_lowercase()
            ));

            Track {
                id: format!("local:{}", entry.key),
                title,
                artist,
                album,
                album_id,
                track_no,
                disc_no: None,
                year: None,
                duration_ms: entry.duration,
                format: ext.clone(),
                size: entry.size,
                playable: browser_playable(&ext),
                path: entry.key.clone(),
            }
        })
        .collect();

    tracks.sort_by(|a, b| {
        (&a.artist, &a.album, a.track_no, &a.title).cmp(&(
            &b.artist,
            &b.album,
            b.track_no,
            &b.title,
        ))
    });
    tracks
}
