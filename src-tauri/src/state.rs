use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Serialize;
use tokio::sync::RwLock;
use uuid::Uuid;
use walkdir::WalkDir;

use crate::audio::{DownloadManager, StreamResolver};
use crate::config::{AppPaths, Settings};
use crate::lyrics::LyricsEngine;
use crate::storage::StateStore;
use crate::ytm::YtmClient;

const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "m4a", "aac", "wav", "ogg", "opus"];
const HTTP_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalTrackEntry {
    pub id: String,
    pub path: PathBuf,
    pub file_name: String,
    pub ext: String,
    pub size_bytes: u64,
    pub lrc_path: Option<PathBuf>,
}

pub struct AppState {
    pub paths: AppPaths,
    pub settings: RwLock<Settings>,
    pub store: Arc<StateStore>,
    pub http: reqwest::Client,
    pub ytm: Arc<YtmClient>,
    pub stream_resolver: Arc<StreamResolver>,
    pub downloader: Arc<DownloadManager>,
    pub lyrics: Arc<LyricsEngine>,
    pub local_files: RwLock<HashMap<String, LocalTrackEntry>>,
    pub backend_port: RwLock<u16>,
}

pub fn build_app_state(paths: AppPaths) -> Result<Arc<AppState>> {
    let settings = Settings::load(&paths);
    let initial_port = settings.preferred_port;
    let store = Arc::new(StateStore::open(paths.state_path.clone()));

    let http = reqwest::Client::builder()
        .user_agent(HTTP_USER_AGENT)
        .timeout(Duration::from_secs(25))
        .build()
        .context("Failed to initialize HTTP client")?;

    let ytm = Arc::new(YtmClient::new(http.clone()));
    let stream_resolver = Arc::new(StreamResolver::new(
        http.clone(),
        paths.bin_dir.clone(),
        paths.data_dir.clone(),
    ));
    let downloader = Arc::new(DownloadManager::new(
        paths.bin_dir.clone(),
        paths.data_dir.clone(),
    ));
    let lyrics = Arc::new(LyricsEngine::new(http.clone(), paths.lyrics_dir.clone()));

    Ok(Arc::new(AppState {
        paths,
        settings: RwLock::new(settings),
        store,
        http,
        ytm,
        stream_resolver,
        downloader,
        lyrics,
        local_files: RwLock::new(HashMap::new()),
        backend_port: RwLock::new(initial_port),
    }))
}

impl AppState {
    pub async fn backend_base_url(&self) -> String {
        format!("http://127.0.0.1:{}", *self.backend_port.read().await)
    }

    pub async fn effective_downloads_dir(&self) -> PathBuf {
        self.settings.read().await.effective_download_dir(&self.paths)
    }

    pub async fn scan_directory(&self, dir: &Path) -> Result<Vec<LocalTrackEntry>> {
        let root = dir.to_path_buf();
        let discovered = tokio::task::spawn_blocking(move || scan_audio_files(&root))
            .await
            .map_err(|err| anyhow::anyhow!("Directory scan task failed: {err}"))??;

        let mut map = self.local_files.write().await;
        let mut by_path: HashMap<PathBuf, String> = map
            .iter()
            .map(|(id, entry)| (entry.path.clone(), id.clone()))
            .collect();

        let mut entries = Vec::with_capacity(discovered.len());
        for mut item in discovered {
            let id = if let Some(existing_id) = by_path.get(&item.path) {
                existing_id.clone()
            } else {
                let new_id = Uuid::new_v4().to_string();
                by_path.insert(item.path.clone(), new_id.clone());
                new_id
            };
            item.id = id.clone();
            map.insert(id, item.clone());
            entries.push(item);
        }

        Ok(entries)
    }
}

fn is_supported_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| AUDIO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn find_sibling_lrc(audio_path: &Path) -> Option<PathBuf> {
    let exact = audio_path.with_extension("lrc");
    if exact.is_file() {
        return Some(exact);
    }

    let stem = audio_path.file_stem()?.to_str()?;
    let parent = audio_path.parent()?;
    let entries = fs::read_dir(parent).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_lrc = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("lrc"))
            .unwrap_or(false);
        let same_stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case(stem))
            .unwrap_or(false);
        if is_lrc && same_stem {
            return Some(path);
        }
    }
    None
}

fn scan_audio_files(dir: &Path) -> Result<Vec<LocalTrackEntry>> {
    if !dir.exists() {
        anyhow::bail!("Directory does not exist: {}", dir.display());
    }
    if !dir.is_dir() {
        anyhow::bail!("Path is not a directory: {}", dir.display());
    }

    let mut entries = Vec::new();
    for entry in WalkDir::new(dir).follow_links(false).into_iter().flatten() {
        let path = entry.path();
        if !path.is_file() || !is_supported_audio(path) {
            continue;
        }
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let lrc_path = find_sibling_lrc(path);

        entries.push(LocalTrackEntry {
            id: String::new(),
            path: canonical,
            file_name,
            ext,
            size_bytes,
            lrc_path,
        });
    }

    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
}
