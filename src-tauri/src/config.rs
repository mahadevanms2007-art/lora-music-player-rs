use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const DEFAULT_PORT: u16 = 48124;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub lyrics_dir: PathBuf,
    pub bin_dir: PathBuf,
    pub config_path: PathBuf,
    pub state_path: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Result<Self> {
        let data_dir = match std::env::var_os("LORA_DATA_DIR") {
            Some(override_dir) if !override_dir.is_empty() => PathBuf::from(override_dir),
            _ => dirs::data_local_dir()
                .or_else(dirs::data_dir)
                .context("Could not resolve OS local data directory")?
                .join("lora-music-player"),
        };

        let downloads_dir = data_dir.join("downloads");
        let lyrics_dir = data_dir.join("lyrics");
        let bin_dir = data_dir.join("bin");
        let config_path = data_dir.join("config.json");
        let state_path = data_dir.join("state.json");

        for dir in [&data_dir, &downloads_dir, &lyrics_dir, &bin_dir] {
            fs::create_dir_all(dir)
                .with_context(|| format!("Failed to create directory {}", dir.display()))?;
        }

        Ok(Self {
            data_dir,
            downloads_dir,
            lyrics_dir,
            bin_dir,
            config_path,
            state_path,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub download_dir: Option<String>,
    pub preferred_port: u16,
    pub audio_quality: String,
    pub close_to_tray: bool,
    pub country: String,
    pub auto_translate: bool,
    pub cache_limit_mb: u64,
    pub ytdlp_cookies_browser: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            download_dir: None,
            preferred_port: DEFAULT_PORT,
            audio_quality: "best_audio".to_string(),
            close_to_tray: true,
            country: "ZZ".to_string(),
            auto_translate: true,
            cache_limit_mb: 2048,
            ytdlp_cookies_browser: None,
        }
    }
}

impl Settings {
    pub fn load(paths: &AppPaths) -> Self {
        let Ok(raw) = fs::read_to_string(&paths.config_path) else {
            return Self::default();
        };
        match serde_json::from_str::<Settings>(&raw) {
            Ok(mut settings) => {
                if settings.preferred_port == 0 {
                    settings.preferred_port = DEFAULT_PORT;
                }
                if settings.country.trim().is_empty() {
                    settings.country = "ZZ".to_string();
                }
                if settings.audio_quality.trim().is_empty() {
                    settings.audio_quality = "best_audio".to_string();
                }
                settings.ytdlp_cookies_browser = normalize_cookies_browser(settings.ytdlp_cookies_browser.as_deref());
                settings
            }
            Err(err) => {
                tracing::warn!(
                    path = %paths.config_path.display(),
                    error = %err,
                    "Invalid settings file; falling back to defaults"
                );
                Self::default()
            }
        }
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        write_json_atomic(&paths.config_path, self)
    }

    pub fn effective_download_dir(&self, paths: &AppPaths) -> PathBuf {
        if let Some(ref custom_raw) = self.download_dir {
            let trimmed = custom_raw.trim();
            if !trimmed.is_empty() {
                let custom = PathBuf::from(trimmed);
                if custom.is_dir() || fs::create_dir_all(&custom).is_ok() {
                    return custom;
                }
                tracing::warn!(
                    dir = %custom.display(),
                    fallback = %paths.downloads_dir.display(),
                    "Configured download directory unavailable; using default"
                );
            }
        }
        if let Err(err) = fs::create_dir_all(&paths.downloads_dir) {
            tracing::warn!(
                dir = %paths.downloads_dir.display(),
                error = %err,
                "Failed to ensure default downloads directory"
            );
        }
        paths.downloads_dir.clone()
    }
}

pub fn normalize_cookies_browser(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub(crate) fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let parent = path
        .parent()
        .context("Target file path has no parent directory")?;
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create directory {}", parent.display()))?;

    let payload = serde_json::to_vec_pretty(value).context("Failed to serialize JSON payload")?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.json");
    let temp_path = parent.join(format!(".{file_name}.tmp-{}", Uuid::new_v4()));

    let write_result = (|| -> Result<()> {
        let mut file = fs::File::create(&temp_path)
            .with_context(|| format!("Failed to create temp file {}", temp_path.display()))?;
        file.write_all(&payload)
            .with_context(|| format!("Failed to write temp file {}", temp_path.display()))?;
        file.sync_all()
            .with_context(|| format!("Failed to sync temp file {}", temp_path.display()))?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(err).with_context(|| {
            format!(
                "Failed to atomically move {} to {}",
                temp_path.display(),
                path.display()
            )
        });
    }

    Ok(())
}
