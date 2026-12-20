use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use uuid::Uuid;

use crate::audio;
use crate::audio::tools::{self, ToolInfo};
use crate::config::Settings;
use crate::media_keys;
use crate::state::{AppState, LocalTrackEntry};
use crate::storage::PersistedState;
use crate::tray;

const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "m4a", "aac", "wav", "ogg", "opus"];
const PICKER_EXTENSIONS: &[&str] = &["mp3", "flac", "m4a", "aac", "wav", "ogg", "opus", "lrc"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatusJson {
    pub ytdlp: ToolInfo,
    pub ffmpeg: ToolInfo,
    pub download_dir: String,
    pub data_dir: String,
    pub backend_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFileDto {
    pub id: String,
    pub file_name: String,
    pub ext: String,
    pub size_bytes: u64,
    pub audio_url: String,
    pub lrc_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanFolderResult {
    pub dir: String,
    pub tracks: Vec<LocalFileDto>,
}

pub(crate) fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub(crate) fn toggle_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let visible = window.is_visible().unwrap_or(false);
        let minimized = window.is_minimized().unwrap_or(false);
        let focused = window.is_focused().unwrap_or(false);
        if visible && !minimized && focused {
            let _ = window.hide();
        } else {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

pub(crate) async fn open_downloads_dir_inner(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<Arc<AppState>>();
    let dir = state.effective_downloads_dir().await;
    open_dir(app, &dir).await
}

async fn open_dir(app: &AppHandle, dir: &Path) -> Result<(), String> {
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|e| format!("Failed to create directory '{}': {e}", dir.display()))?;
    let path_str = dir.to_string_lossy().to_string();
    app.opener()
        .open_path(path_str, None::<&str>)
        .map_err(|e| format!("Failed to open '{}': {e}", dir.display()))
}

fn to_local_file_dto(base_url: &str, entry: &LocalTrackEntry) -> LocalFileDto {
    LocalFileDto {
        id: entry.id.clone(),
        file_name: entry.file_name.clone(),
        ext: entry.ext.clone(),
        size_bytes: entry.size_bytes,
        audio_url: format!("{base_url}/api/local-file/{}", entry.id),
        lrc_path: entry
            .lrc_path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string()),
    }
}

fn sanitize_export_filename(suggested_name: &str, fallback_stem: &str, ext: &str) -> String {
    let raw_base = Path::new(suggested_name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .trim();

    let mut cleaned: String = raw_base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            _ => c,
        })
        .collect();

    cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        cleaned = format!("{fallback_stem}.{ext}");
    } else if Path::new(&cleaned).extension().is_none() && !ext.is_empty() {
        cleaned.push('.');
        cleaned.push_str(ext);
    }
    cleaned
}

fn find_sibling_lrc(audio_path: &Path) -> Option<PathBuf> {
    let lower = audio_path.with_extension("lrc");
    if lower.is_file() {
        return Some(lower);
    }
    let upper = audio_path.with_extension("LRC");
    if upper.is_file() {
        return Some(upper);
    }
    None
}

#[tauri::command]
pub async fn get_backend_url(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    Ok(state.backend_base_url().await)
}

#[tauri::command]
pub async fn get_settings(state: State<'_, Arc<AppState>>) -> Result<Settings, String> {
    Ok(state.settings.read().await.clone())
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    settings: Settings,
    state: State<'_, Arc<AppState>>,
) -> Result<Settings, String> {
    settings
        .save(&state.paths)
        .map_err(|e| format!("Failed to save settings: {e}"))?;
    let close_to_tray = settings.close_to_tray;
    *state.settings.write().await = settings.clone();
    if let Some(flag) = app.try_state::<crate::CloseToTrayFlag>() {
        flag.0.store(close_to_tray, Ordering::Relaxed);
    }
    Ok(settings)
}

#[tauri::command]
pub async fn get_tool_status(state: State<'_, Arc<AppState>>) -> Result<ToolStatusJson, String> {
    let status = tools::tool_status(&state.paths.bin_dir).await;
    let download_dir = state
        .effective_downloads_dir()
        .await
        .to_string_lossy()
        .to_string();
    let data_dir = state.paths.data_dir.to_string_lossy().to_string();
    let backend_url = state.backend_base_url().await;

    Ok(ToolStatusJson {
        ytdlp: status.ytdlp,
        ffmpeg: status.ffmpeg,
        download_dir,
        data_dir,
        backend_url,
    })
}

#[tauri::command]
pub async fn install_ytdlp(state: State<'_, Arc<AppState>>) -> Result<ToolInfo, String> {
    tools::install_ytdlp(&state.http, &state.paths.bin_dir)
        .await
        .map_err(|e| format!("Failed to install yt-dlp: {e}"))
}

#[tauri::command]
pub async fn pick_music_folder(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Option<ScanFolderResult>, String> {
    let handle = app.clone();
    let picked = tokio::task::spawn_blocking(move || handle.dialog().file().blocking_pick_folder())
        .await
        .map_err(|e| format!("Folder dialog task failed: {e}"))?;

    let Some(file_path) = picked else {
        return Ok(None);
    };

    let dir = file_path
        .into_path()
        .map_err(|e| format!("Selected folder is not a local path: {e}"))?;

    let entries = state
        .scan_directory(&dir)
        .await
        .map_err(|e| format!("Failed to scan '{}': {e}", dir.display()))?;
    let base_url = state.backend_base_url().await;
    let tracks = entries
        .iter()
        .map(|entry| to_local_file_dto(&base_url, entry))
        .collect();

    Ok(Some(ScanFolderResult {
        dir: dir.to_string_lossy().to_string(),
        tracks,
    }))
}

#[tauri::command]
pub async fn pick_audio_files(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<LocalFileDto>, String> {
    let handle = app.clone();
    let picked = tokio::task::spawn_blocking(move || {
        handle
            .dialog()
            .file()
            .add_filter("Audio & Lyrics", PICKER_EXTENSIONS)
            .blocking_pick_files()
    })
    .await
    .map_err(|e| format!("File dialog task failed: {e}"))?;

    let Some(file_paths) = picked else {
        return Ok(Vec::new());
    };

    let mut local_paths = Vec::with_capacity(file_paths.len());
    let mut picked_lrcs: HashMap<(PathBuf, String), PathBuf> = HashMap::new();

    for fp in file_paths {
        let Ok(path) = fp.into_path() else {
            continue;
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "lrc" {
            if let (Some(parent), Some(stem)) = (
                path.parent().map(|p| p.to_path_buf()),
                path.file_stem().and_then(|s| s.to_str()),
            ) {
                picked_lrcs.insert((parent, stem.to_ascii_lowercase()), path);
            }
        } else if AUDIO_EXTENSIONS.contains(&ext.as_str()) {
            local_paths.push((path, ext));
        }
    }

    let base_url = state.backend_base_url().await;
    let mut dtos = Vec::with_capacity(local_paths.len());
    let mut new_entries = Vec::with_capacity(local_paths.len());

    for (path, ext) in local_paths {
        let meta = match tokio::fs::metadata(&path).await {
            Ok(m) if m.is_file() => m,
            _ => continue,
        };
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("audio")
            .to_string();
        let lrc_path = path
            .parent()
            .zip(path.file_stem().and_then(|s| s.to_str()))
            .and_then(|(parent, stem)| {
                picked_lrcs
                    .get(&(parent.to_path_buf(), stem.to_ascii_lowercase()))
                    .cloned()
            })
            .or_else(|| find_sibling_lrc(&path));

        let entry = LocalTrackEntry {
            id: Uuid::new_v4().to_string(),
            path,
            file_name,
            ext,
            size_bytes: meta.len(),
            lrc_path,
        };
        dtos.push(to_local_file_dto(&base_url, &entry));
        new_entries.push(entry);
    }

    if !new_entries.is_empty() {
        let mut map = state.local_files.write().await;
        for entry in new_entries {
            map.insert(entry.id.clone(), entry);
        }
    }

    Ok(dtos)
}

#[tauri::command]
pub async fn pick_download_dir(app: AppHandle) -> Result<Option<String>, String> {
    let handle = app.clone();
    let picked = tokio::task::spawn_blocking(move || handle.dialog().file().blocking_pick_folder())
        .await
        .map_err(|e| format!("Folder dialog task failed: {e}"))?;

    match picked {
        Some(fp) => fp
            .into_path()
            .map(|p| Some(p.to_string_lossy().to_string()))
            .map_err(|e| format!("Selected folder is not a local path: {e}")),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn export_track_file(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    track_key: String,
    suggested_name: String,
) -> Result<Option<String>, String> {
    let downloads_dir = state.effective_downloads_dir().await;
    let safe_key = audio::safe_id(&track_key);
    let src_path = audio::find_cached(&downloads_dir, &safe_key)
        .ok_or_else(|| format!("Cached file not found for track '{track_key}'"))?;

    let src_ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("m4a")
        .to_ascii_lowercase();
    let file_name = sanitize_export_filename(&suggested_name, &safe_key, &src_ext);

    let handle = app.clone();
    let picked = tokio::task::spawn_blocking(move || {
        handle
            .dialog()
            .file()
            .set_file_name(&file_name)
            .blocking_save_file()
    })
    .await
    .map_err(|e| format!("Save dialog task failed: {e}"))?;

    let Some(dest_fp) = picked else {
        return Ok(None);
    };

    let dest_path = dest_fp
        .into_path()
        .map_err(|e| format!("Selected destination is not a local path: {e}"))?;

    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Failed to create destination folder: {e}"))?;
    }

    tokio::fs::copy(&src_path, &dest_path)
        .await
        .map_err(|e| format!("Failed to export audio file: {e}"))?;

    Ok(Some(dest_path.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn open_downloads_dir(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let dir = state.effective_downloads_dir().await;
    open_dir(&app, &dir).await
}

#[tauri::command]
pub async fn open_data_dir(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    open_dir(&app, &state.paths.data_dir).await
}

#[tauri::command]
pub async fn load_app_state(state: State<'_, Arc<AppState>>) -> Result<PersistedState, String> {
    Ok(state.store.get().await)
}

#[tauri::command]
pub async fn save_app_state(
    payload: PersistedState,
    state: State<'_, Arc<AppState>>,
) -> Result<PersistedState, String> {
    state
        .store
        .replace(payload)
        .await
        .map_err(|e| format!("Failed to save app state: {e}"))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn update_now_playing(
    title: String,
    artist: String,
    album: String,
    cover_url: String,
    playing: bool,
    duration_sec: Option<f64>,
    position_sec: Option<f64>,
    app: AppHandle,
) -> Result<(), String> {
    let tooltip = if title.is_empty() {
        "Lora Music Player".to_string()
    } else if artist.is_empty() {
        format!("Lora — {title}")
    } else {
        format!("Lora — {title} · {artist}")
    };
    tray::update_tooltip(&app, &tooltip);

    media_keys::update_now_playing(
        &app,
        &title,
        &artist,
        &album,
        &cover_url,
        playing,
        duration_sec,
        position_sec,
    );

    Ok(())
}

#[tauri::command]
pub async fn show_main_window(app: AppHandle) -> Result<(), String> {
    show_window(&app);
    Ok(())
}

#[tauri::command]
pub async fn quit_app(app: AppHandle) -> Result<(), String> {
    if let Some(flag) = app.try_state::<crate::QuittingFlag>() {
        flag.0.store(true, Ordering::Relaxed);
    }
    app.exit(0);
    Ok(())
}
