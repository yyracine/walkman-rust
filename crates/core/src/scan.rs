//! Scan de la bibliothèque : parcours disque, lecture des tags avec `lofty`,
//! repli sur le nom de fichier / le dossier quand les tags manquent.

use std::path::{Path, PathBuf};

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use walkdir::WalkDir;
use walkman_shared::{fnv1a, Track};

use crate::covers;

pub const AUDIO_EXTS: &[&str] = &[
    "mp3", "flac", "m4a", "aac", "ogg", "opus", "wav", "wma", "aiff", "aif",
];

pub fn ext_of(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
}

pub fn is_audio(path: &Path) -> bool {
    ext_of(path)
        .map(|e| AUDIO_EXTS.contains(&e.as_str()))
        .unwrap_or(false)
}

/// Formats réellement lisibles par le navigateur (le reste est indexé mais grisé).
pub fn browser_playable(ext: &str) -> bool {
    matches!(
        ext,
        "mp3" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wav"
    )
}

pub struct ScanOutcome {
    pub tracks: Vec<Track>,
    pub errors: Vec<String>,
}

#[derive(Default)]
struct Tags {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    track: Option<u32>,
    disc: Option<u32>,
    year: Option<i32>,
    duration_ms: u64,
    picture: Option<Vec<u8>>,
}

fn clean(value: Option<std::borrow::Cow<'_, str>>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn read_tags(path: &Path) -> Tags {
    let mut out = Tags::default();
    let Ok(tagged) = Probe::open(path).and_then(|probe| probe.read()) else {
        return out;
    };
    out.duration_ms = tagged.properties().duration().as_millis() as u64;
    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        out.title = clean(tag.title());
        out.artist = clean(tag.artist());
        out.album = clean(tag.album());
        out.track = tag.track();
        out.disc = tag.disk();
        out.year = tag
            .get_string(ItemKey::Year)
            .and_then(|value| value.trim().parse::<i32>().ok());
        if let Some(picture) = tag.pictures().first() {
            let data = picture.data();
            if !data.is_empty() && data.len() < 8 * 1024 * 1024 {
                out.picture = Some(data.to_vec());
            }
        }
    }
    out
}

/// "01 - Titre" / "01. Titre" / "01 Titre" -> (Some(1), "Titre")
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

fn read_track(path: &Path, covers_dir: &Path) -> anyhow::Result<Track> {
    let ext = ext_of(path).unwrap_or_default();
    let meta = std::fs::metadata(path)?;
    let tags = read_tags(path);

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Sans titre")
        .to_string();
    let folder = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("Sans album")
        .to_string();

    let (track_no_from_name, clean_stem) = split_track_number(&stem);

    let (artist, title) = match tags.artist.clone() {
        Some(artist) => (artist, tags.title.clone().unwrap_or(clean_stem)),
        None => match clean_stem.split_once(" - ") {
            Some((maybe_artist, maybe_title)) => (
                maybe_artist.trim().to_string(),
                tags.title
                    .clone()
                    .unwrap_or_else(|| maybe_title.trim().to_string()),
            ),
            None => (
                "Artiste inconnu".to_string(),
                tags.title.clone().unwrap_or(clean_stem),
            ),
        },
    };

    let album = tags.album.clone().unwrap_or(folder);
    let album_id = fnv1a(&format!(
        "{}\u{1f}{}",
        artist.to_lowercase(),
        album.to_lowercase()
    ));
    let id = fnv1a(&path.to_string_lossy().to_lowercase());

    if let Some(picture) = tags.picture.as_deref() {
        covers::write_cover(covers_dir, &album_id, picture);
    }

    Ok(Track {
        id,
        title,
        artist,
        album,
        album_id,
        track_no: tags.track.or(track_no_from_name),
        disc_no: tags.disc,
        year: tags.year,
        duration_ms: tags.duration_ms,
        format: ext.clone(),
        size: meta.len(),
        playable: browser_playable(&ext),
        path: path.to_string_lossy().to_string(),
    })
}

/// Parcourt plusieurs dossiers (les doublons de chemins sont ignorés).
pub fn scan_dirs(
    roots: &[PathBuf],
    covers_dir: &Path,
    mut progress: impl FnMut(u64, u64, &str),
) -> ScanOutcome {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    for root in roots {
        for entry in WalkDir::new(root).follow_links(false).into_iter() {
            match entry {
                Ok(entry) => {
                    if entry.file_type().is_file() && is_audio(entry.path()) {
                        // Clé canonique : un même fichier atteint via deux dossiers
                        // imbriqués (ou deux écritures du chemin) n'est compté qu'une fois.
                        let key = std::fs::canonicalize(entry.path())
                            .map(|path| path.to_string_lossy().to_lowercase())
                            .unwrap_or_else(|_| entry.path().to_string_lossy().to_lowercase());
                        if seen.insert(key) {
                            files.push(entry.path().to_path_buf());
                        }
                    }
                }
                Err(error) => errors.push(format!("{error}")),
            }
        }
    }

    files.sort();
    let total = files.len() as u64;
    let mut tracks = Vec::with_capacity(files.len());

    for (index, path) in files.iter().enumerate() {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("fichier");
        progress(index as u64, total, name);
        match read_track(path, covers_dir) {
            Ok(track) => tracks.push(track),
            Err(error) => errors.push(format!("{} : {error:#}", path.display())),
        }
    }
    progress(total, total, "");

    tracks.sort_by(|a, b| {
        (&a.artist, &a.album, a.disc_no, a.track_no, &a.title).cmp(&(
            &b.artist,
            &b.album,
            b.disc_no,
            b.track_no,
            &b.title,
        ))
    });

    ScanOutcome { tracks, errors }
}
