//! Streaming audio avec requêtes Range (seek) et service des pochettes.

use std::io::SeekFrom;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::api::AppState;

fn mime_for(ext: &str) -> &'static str {
    match ext {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" => "audio/ogg",
        "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "wma" => "audio/x-ms-wma",
        "aiff" | "aif" => "audio/aiff",
        _ => "application/octet-stream",
    }
}

/// `bytes=start-end`, `bytes=start-`, `bytes=-suffix`.
fn parse_range(value: &str, len: u64) -> Option<(u64, u64)> {
    let spec = value.trim().strip_prefix("bytes=")?;
    let (start, end) = spec.split_once('-')?;
    if start.is_empty() {
        let suffix: u64 = end.trim().parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = len.saturating_sub(suffix);
        return Some((start, len - 1));
    }
    let start: u64 = start.trim().parse().ok()?;
    if start >= len {
        return None;
    }
    let end = if end.trim().is_empty() {
        len - 1
    } else {
        end.trim().parse::<u64>().ok()?.min(len - 1)
    };
    if start > end {
        return None;
    }
    Some((start, end))
}

pub async fn audio(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Some(track) = state.store.track(&id) else {
        return (StatusCode::NOT_FOUND, "Piste inconnue").into_response();
    };

    let path = std::path::PathBuf::from(&track.path);
    let Ok(meta) = tokio::fs::metadata(&path).await else {
        return (StatusCode::NOT_FOUND, "Fichier introuvable").into_response();
    };
    let len = meta.len();
    if len == 0 {
        return (StatusCode::NO_CONTENT, "").into_response();
    }

    let mime = mime_for(&track.format);
    let range_header = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_string());

    let (start, end, status) = match range_header.as_deref().and_then(|value| parse_range(value, len)) {
        Some((start, end)) => (start, end, StatusCode::PARTIAL_CONTENT),
        None if range_header.is_some() => {
            return Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                .body(Body::empty())
                .unwrap_or_else(|_| (StatusCode::INTERNAL_SERVER_ERROR, "").into_response());
        }
        None => (0, len - 1, StatusCode::OK),
    };

    let mut file = match tokio::fs::File::open(&path).await {
        Ok(file) => file,
        Err(_) => return (StatusCode::NOT_FOUND, "Fichier illisible").into_response(),
    };
    if start > 0 && file.seek(SeekFrom::Start(start)).await.is_err() {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Seek impossible").into_response();
    }

    let chunk = end - start + 1;
    let stream = ReaderStream::new(file.take(chunk));

    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, chunk.to_string())
        .header(header::CACHE_CONTROL, "no-store");

    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{len}"),
        );
    }

    builder
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Réponse invalide").into_response())
}

fn placeholder(name: &str) -> Response {
    let initials: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    let label = if initials.is_empty() {
        "WALKMAN".to_string()
    } else {
        initials
    };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 300" width="300" height="300">
<rect width="300" height="300" fill="#17140f"/>
<rect x="30" y="86" width="240" height="128" rx="12" fill="#221c14" stroke="#3a2f22" stroke-width="2"/>
<circle cx="104" cy="150" r="26" fill="#0e0c0a" stroke="#e0a94a" stroke-width="3"/>
<circle cx="196" cy="150" r="26" fill="#0e0c0a" stroke="#e0a94a" stroke-width="3"/>
<circle cx="104" cy="150" r="5" fill="#e0a94a"/>
<circle cx="196" cy="150" r="5" fill="#e0a94a"/>
<rect x="138" y="126" width="24" height="48" rx="3" fill="#0e0c0a"/>
<text x="150" y="266" font-family="ui-monospace, monospace" font-size="26" letter-spacing="4" fill="#8c6a3f" text-anchor="middle">{label}</text>
</svg>"##
    );
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/svg+xml")
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        .body(Body::from(svg))
        .unwrap_or_else(|_| (StatusCode::INTERNAL_SERVER_ERROR, "").into_response())
}

#[derive(serde::Deserialize)]
pub struct CoverQuery {
    pub name: Option<String>,
}

pub async fn cover(
    State(state): State<AppState>,
    Path(album): Path<String>,
    Query(query): Query<CoverQuery>,
) -> Response {
    let label = query.name.clone().unwrap_or_default();
    let Some(path) = state.store.cover_file(&album) else {
        return placeholder(&label);
    };
    let Ok(bytes) = tokio::fs::read(&path).await else {
        return placeholder(&label);
    };
    let mime = match path.extension().and_then(|ext| ext.to_str()) {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .body(Body::from(bytes))
        .unwrap_or_else(|_| (StatusCode::INTERNAL_SERVER_ERROR, "").into_response())
}
