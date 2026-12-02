//! Extraction des pochettes intégrées vers `data/covers/<album_id>.<ext>`.

use std::path::{Path, PathBuf};

pub fn write_cover(dir: &Path, album_id: &str, data: &[u8]) -> Option<PathBuf> {
    if data.len() < 8 {
        return None;
    }
    let ext = if data.starts_with(&[0x89, 0x50, 0x4e, 0x47]) {
        "png"
    } else if data.starts_with(&[0xff, 0xd8]) {
        "jpg"
    } else if data.starts_with(b"RIFF") && data.len() > 12 && &data[8..12] == b"WEBP" {
        "webp"
    } else {
        return None;
    };

    let path = dir.join(format!("{album_id}.{ext}"));
    if path.exists() {
        return Some(path);
    }
    std::fs::write(&path, data).ok()?;
    Some(path)
}
