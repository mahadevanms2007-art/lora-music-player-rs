use std::ffi::OsStr;
use std::path::{Component, Path as FsPath};
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::audio::{
    find_cached, proxy_stream, safe_id, sanitize_video_id, serve_file_with_range, DownloadRequest,
};
use crate::proxy_extras::{fetch_sponsorblock, proxy_cover, translate_lines};
use crate::state::AppState;

#[derive(Debug, Deserialize, Default)]
pub struct LyricsQuery {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub duration: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TranslateRequest {
    pub lines: Vec<String>,
    #[serde(alias = "target_lang", alias = "tl")]
    pub target_lang: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct CoverQuery {
    #[serde(default)]
    pub url: String,
}

pub async fn ytm_stream(
    State(state): State<Arc<AppState>>,
    Path(video_id): Path<String>,
) -> Response {
    let vid = sanitize_video_id(&video_id);
    if vid.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid videoId" })),
        )
            .into_response();
    }

    let downloads_dir = state.effective_downloads_dir().await;
    let (cookies_browser, audio_quality) = {
        let s = state.settings.read().await;
        (s.ytdlp_cookies_browser.clone(), s.audio_quality.clone())
    };
    let track_key = safe_id(&format!("ytm-{vid}"));
    if let Some(cached_path) = find_cached(&downloads_dir, &track_key) {
        return cached_file_json(&cached_path);
    }

    match state
        .stream_resolver
        .resolve_url(&vid, false, cookies_browser.as_deref(), &audio_quality)
        .await
    {
        Ok(resolved) => {
            let base = state.backend_base_url().await;
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "cached": false,
                    "fileExt": resolved.ext,
                    "audioUrl": format!("{base}/api/ytm/proxy/{vid}")
                })),
            )
                .into_response()
        }
        Err(resolve_err) => {
            tracing::warn!(
                video_id = %vid,
                error = %resolve_err,
                "Direct stream resolution failed; attempting cached download fallback"
            );
            let req = DownloadRequest {
                id: Some(format!("ytm-{vid}")),
                video_id: Some(vid.clone()),
                title: None,
                artist: None,
                album: None,
                uri: None,
                duration_sec: None,
            };
            match state
                .downloader
                .download_track(&downloads_dir, &req, cookies_browser.as_deref(), &audio_quality)
                .await
            {
                Ok(result) => (StatusCode::OK, Json(result)).into_response(),
                Err(dl_err) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({
                        "ok": false,
                        "error": format!("{resolve_err}; fallback download failed: {dl_err}")
                    })),
                )
                    .into_response(),
            }
        }
    }
}

pub async fn ytm_preload(
    State(state): State<Arc<AppState>>,
    Path(video_id): Path<String>,
) -> Response {
    let vid = sanitize_video_id(&video_id);
    if vid.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid videoId" })),
        )
            .into_response();
    }

    let downloads_dir = state.effective_downloads_dir().await;
    let track_key = safe_id(&format!("ytm-{vid}"));
    if find_cached(&downloads_dir, &track_key).is_some() {
        return (
            StatusCode::OK,
            Json(json!({ "ok": true, "cached": true })),
        )
            .into_response();
    }

    let (cookies_browser, audio_quality) = {
        let s = state.settings.read().await;
        (s.ytdlp_cookies_browser.clone(), s.audio_quality.clone())
    };
    match state
        .stream_resolver
        .preload(&vid, cookies_browser.as_deref(), &audio_quality)
        .await
    {
        Ok(()) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "cached": false })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

pub async fn ytm_proxy(
    State(state): State<Arc<AppState>>,
    Path(video_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let range_header = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    proxy_stream(&state, &video_id, range_header).await
}

pub async fn api_lyrics(
    State(state): State<Arc<AppState>>,
    Query(query): Query<LyricsQuery>,
) -> Response {
    let title = query.title.trim();
    if title.is_empty() {
        return (
            StatusCode::OK,
            Json(json!({ "ok": true, "lrc": "", "source": "none", "synced": false })),
        )
            .into_response();
    }

    let duration_sec = query
        .duration
        .as_deref()
        .and_then(|raw| raw.trim().parse::<f64>().ok())
        .filter(|val| *val > 0.0 && val.is_finite())
        .map(|val| val.round() as u64);

    let result = state
        .lyrics
        .fetch(title, query.artist.trim(), query.album.trim(), duration_sec)
        .await;
    (StatusCode::OK, Json(result)).into_response()
}

pub async fn api_sponsorblock(
    State(state): State<Arc<AppState>>,
    Path(video_id): Path<String>,
) -> Response {
    let vid = sanitize_video_id(&video_id);
    if vid.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid videoId", "segments": [] })),
        )
            .into_response();
    }

    let segments = fetch_sponsorblock(&state.http, &vid).await;
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "segments": segments })),
    )
        .into_response()
}

pub async fn api_translate(
    State(state): State<Arc<AppState>>,
    Json(req): Json<TranslateRequest>,
) -> Response {
    let target_lang = req
        .target_lang
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("en");

    if req.lines.is_empty() {
        return (
            StatusCode::OK,
            Json(json!({ "ok": true, "lines": [], "targetLang": target_lang })),
        )
            .into_response();
    }

    match translate_lines(&state.http, &req.lines, target_lang).await {
        Ok(lines) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "lines": lines, "targetLang": target_lang })),
        )
            .into_response(),
        Err(err) => {
            tracing::warn!(target_lang = %target_lang, error = %err, "Lyrics translation failed");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "ok": false, "error": err.to_string(), "lines": [] })),
            )
                .into_response()
        }
    }
}

pub async fn api_cover(
    State(state): State<Arc<AppState>>,
    Query(query): Query<CoverQuery>,
) -> Response {
    let raw_url = query.url.trim();
    if raw_url.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Missing url parameter" })),
        )
            .into_response();
    }

    match proxy_cover(&state.http, raw_url).await {
        Ok((bytes, content_type)) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, content_type),
                (
                    header::CACHE_CONTROL,
                    "public, max-age=86400".to_string(),
                ),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            ],
            bytes,
        )
            .into_response(),
        Err(err) => {
            tracing::debug!(url = %raw_url, error = %err, "Cover proxy rejected or failed");
            (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response()
        }
    }
}

pub async fn api_download(
    State(state): State<Arc<AppState>>,
    Json(req): Json<DownloadRequest>,
) -> Response {
    let downloads_dir = state.effective_downloads_dir().await;
    let (cookies_browser, audio_quality) = {
        let s = state.settings.read().await;
        (s.ytdlp_cookies_browser.clone(), s.audio_quality.clone())
    };
    match state
        .downloader
        .download_track(&downloads_dir, &req, cookies_browser.as_deref(), &audio_quality)
        .await
    {
        Ok(result) => (StatusCode::OK, Json(result)).into_response(),
        Err(err) => {
            tracing::warn!(error = %err, "Track download failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response()
        }
    }
}

pub async fn serve_download(
    State(state): State<Arc<AppState>>,
    Path(filename): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !is_safe_filename(&filename) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid filename" })),
        )
            .into_response();
    }

    let downloads_dir = state.effective_downloads_dir().await;
    let candidate = downloads_dir.join(&filename);
    let canonical_dir = match tokio::fs::canonicalize(&downloads_dir).await {
        Ok(dir) => dir,
        Err(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": "Downloads directory unavailable" })),
            )
                .into_response();
        }
    };
    let canonical_file = match tokio::fs::canonicalize(&candidate).await {
        Ok(path) => path,
        Err(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": "File not found" })),
            )
                .into_response();
        }
    };

    if canonical_file.parent() != Some(canonical_dir.as_path()) || !canonical_file.is_file() {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": "Forbidden path" })),
        )
            .into_response();
    }

    let range_header = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    serve_file_with_range(&canonical_file, range_header).await
}

pub async fn serve_local_file(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let path = {
        let map = state.local_files.read().await;
        map.get(&id).map(|entry| entry.path.clone())
    };

    let Some(file_path) = path else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Local file not found" })),
        )
            .into_response();
    };

    let range_header = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    serve_file_with_range(&file_path, range_header).await
}

#[derive(Deserialize)]
pub struct SpotifyImportRequest {
    pub url: String,
}

pub async fn api_spotify_import(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SpotifyImportRequest>,
) -> Response {
    let url = req.url.trim();
    if url.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Missing Spotify playlist URL" })),
        )
            .into_response();
    }

    match crate::spotify::import_and_match_playlist(&state, url).await {
        Ok(playlist) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "playlist": playlist })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": format!("{err:#}") })),
        )
            .into_response(),
    }
}

fn is_safe_filename(filename: &str) -> bool {
    if filename.is_empty()
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains("..")
        || filename.contains('\0')
    {
        return false;
    }

    let path = FsPath::new(filename);
    let mut components = path.components();
    matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(_)), None)
    ) && path.file_name() == Some(OsStr::new(filename))
}

fn cached_file_json(path: &FsPath) -> Response {
    let filename = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file_ext = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "cached": true,
            "filename": filename,
            "fileExt": file_ext,
            "audioUrl": format!("/downloads/{filename}")
        })),
    )
        .into_response()
}
