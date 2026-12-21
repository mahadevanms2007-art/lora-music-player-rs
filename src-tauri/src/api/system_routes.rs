use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::audio::tools;
use crate::config::{normalize_cookies_browser, Settings, DEFAULT_PORT};
use crate::state::AppState;
use crate::storage::PersistedState;

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ScanRequest {
    pub dir: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScannedTrackDto {
    id: String,
    path: String,
    file_name: String,
    ext: String,
    size_bytes: u64,
    has_lrc: bool,
    audio_url: String,
}

pub async fn heartbeat() -> Response {
    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
}

pub async fn api_status(State(state): State<Arc<AppState>>) -> Response {
    let tool_status = tools::tool_status(&state.paths.bin_dir).await;
    let download_dir = state.effective_downloads_dir().await;
    let backend_url = state.backend_base_url().await;

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "v": 6,
            "backend": "rust",
            "version": env!("CARGO_PKG_VERSION"),
            "spotdl": false,
            "ytdlp": tool_status.ytdlp.installed,
            "ytmusic": true,
            "syncedlyrics": true,
            "ffmpeg": tool_status.ffmpeg.installed,
            "downloadDir": download_dir.to_string_lossy(),
            "dataDir": state.paths.data_dir.to_string_lossy(),
            "backendUrl": backend_url,
        })),
    )
        .into_response()
}

pub async fn tools_status(State(state): State<Arc<AppState>>) -> Response {
    let status = tools::tool_status(&state.paths.bin_dir).await;
    let download_dir = state.effective_downloads_dir().await;
    let backend_url = state.backend_base_url().await;

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "ytdlp": status.ytdlp,
            "ffmpeg": status.ffmpeg,
            "downloadDir": download_dir.to_string_lossy(),
            "dataDir": state.paths.data_dir.to_string_lossy(),
            "backendUrl": backend_url,
        })),
    )
        .into_response()
}

pub async fn install_ytdlp(State(state): State<Arc<AppState>>) -> Response {
    match tools::install_ytdlp(&state.http, &state.paths.bin_dir).await {
        Ok(info) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "ytdlp": info })),
        )
            .into_response(),
        Err(err) => {
            tracing::warn!(error = %err, "Failed to install yt-dlp");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response()
        }
    }
}

pub async fn get_settings(State(state): State<Arc<AppState>>) -> Response {
    let settings = state.settings.read().await.clone();
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "settings": settings })),
    )
        .into_response()
}

pub async fn save_settings(
    State(state): State<Arc<AppState>>,
    Json(mut next): Json<Settings>,
) -> Response {
    if next.preferred_port == 0 {
        next.preferred_port = DEFAULT_PORT;
    }
    if next.country.trim().is_empty() {
        next.country = "ZZ".to_string();
    }
    if next.audio_quality.trim().is_empty() {
        next.audio_quality = "best_audio".to_string();
    }
    next.ytdlp_cookies_browser =
        normalize_cookies_browser(next.ytdlp_cookies_browser.as_deref());

    let paths = state.paths.clone();
    let to_save = next.clone();
    let save_res = tokio::task::spawn_blocking(move || to_save.save(&paths)).await;
    match save_res {
        Ok(Ok(())) => {
            let cache_invalidated = {
                let mut current = state.settings.write().await;
                let changed = current.ytdlp_cookies_browser != next.ytdlp_cookies_browser
                    || current.audio_quality != next.audio_quality;
                *current = next.clone();
                changed
            };
            if cache_invalidated {
                state.stream_resolver.clear_cache().await;
            }
            (
                StatusCode::OK,
                Json(json!({ "ok": true, "settings": next })),
            )
                .into_response()
        }
        Ok(Err(err)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("Settings save task failed: {err}") })),
        )
            .into_response(),
    }
}

pub async fn get_state(State(state): State<Arc<AppState>>) -> Response {
    let persisted = state.store.get().await;
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "state": persisted })),
    )
        .into_response()
}

pub async fn save_state(
    State(state): State<Arc<AppState>>,
    Json(next): Json<PersistedState>,
) -> Response {
    match state.store.replace(next).await {
        Ok(saved) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "state": saved })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

pub async fn scan_library(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ScanRequest>,
) -> Response {
    let target_dir = match req.dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => PathBuf::from(raw),
        None => state.effective_downloads_dir().await,
    };

    match state.scan_directory(&target_dir).await {
        Ok(entries) => {
            let base = state.backend_base_url().await;
            let tracks: Vec<ScannedTrackDto> = entries
                .into_iter()
                .map(|entry| ScannedTrackDto {
                    audio_url: format!("{base}/api/local-file/{}", entry.id),
                    has_lrc: entry.lrc_path.is_some(),
                    id: entry.id,
                    path: entry.path.to_string_lossy().into_owned(),
                    file_name: entry.file_name,
                    ext: entry.ext,
                    size_bytes: entry.size_bytes,
                })
                .collect();

            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "dir": target_dir.to_string_lossy(),
                    "tracks": tracks
                })),
            )
                .into_response()
        }
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": err.to_string(), "tracks": [] })),
        )
            .into_response(),
    }
}
