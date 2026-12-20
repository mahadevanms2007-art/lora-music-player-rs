use std::path::PathBuf;

use anyhow::Context;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedLyrics {
    pub lrc: String,
    pub source: String,
    pub synced: bool,
    pub cached_at: String,
}

pub struct LyricsCache {
    dir: PathBuf,
}

impl LyricsCache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn dir(&self) -> &PathBuf {
        &self.dir
    }

    pub fn cache_path(&self, artist: &str, title: &str) -> PathBuf {
        let key = cache_key(artist, title);
        self.dir.join(format!("{key}.lrc.json"))
    }

    pub async fn get(&self, artist: &str, title: &str) -> Option<(String, String)> {
        let path = self.cache_path(artist, title);
        let raw = tokio::fs::read_to_string(&path).await.ok()?;
        let entry: CachedLyrics = serde_json::from_str(&raw).ok()?;
        if entry.lrc.trim().is_empty() {
            return None;
        }
        Some((entry.lrc, entry.source))
    }

    pub async fn set(
        &self,
        artist: &str,
        title: &str,
        lrc: &str,
        source: &str,
        synced: bool,
    ) -> anyhow::Result<()> {
        if lrc.trim().is_empty() {
            return Ok(());
        }

        tokio::fs::create_dir_all(&self.dir)
            .await
            .with_context(|| format!("failed to create lyrics cache dir {}", self.dir.display()))?;

        let key = cache_key(artist, title);
        let target = self.dir.join(format!("{key}.lrc.json"));
        let tmp = self.dir.join(format!(".{key}.{}.tmp", Uuid::new_v4()));

        let entry = CachedLyrics {
            lrc: lrc.to_string(),
            source: source.to_string(),
            synced,
            cached_at: Utc::now().to_rfc3339(),
        };
        let payload = serde_json::to_vec(&entry).context("failed to serialize cached lyrics")?;

        tokio::fs::write(&tmp, &payload)
            .await
            .with_context(|| format!("failed to write temp lyrics file {}", tmp.display()))?;

        if let Err(err) = tokio::fs::rename(&tmp, &target).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(err).with_context(|| {
                format!(
                    "failed to atomically rename lyrics cache {} -> {}",
                    tmp.display(),
                    target.display()
                )
            });
        }

        Ok(())
    }
}

/// Pure-Rust 64-bit FNV-1a hash.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;

    let mut hash = OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// Generates a filesystem-safe slug for `"{artist}__{title}"` with a 16-hex-char
/// FNV-1a suffix so distinct pairs never collide after normalization or truncation.
pub fn cache_key(artist: &str, title: &str) -> String {
    let artist_norm = artist.trim().to_lowercase();
    let title_norm = title.trim().to_lowercase();
    let combined_for_slug = format!("{artist_norm}__{title_norm}");

    let mut slug = String::with_capacity(combined_for_slug.len().min(64));
    let mut prev_underscore = false;

    for ch in combined_for_slug.chars() {
        if slug.len() >= 64 {
            break;
        }
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            prev_underscore = false;
        } else if !prev_underscore && !slug.is_empty() {
            slug.push('_');
            prev_underscore = true;
        }
    }

    while slug.ends_with('_') {
        slug.pop();
    }
    if slug.is_empty() {
        slug.push_str("track");
    }

    // Use ASCII unit separator so ("a", "b_c") and ("a_b", "c") hash differently.
    let hash_input = format!("{artist_norm}\x1f{title_norm}");
    let hash = fnv1a_64(hash_input.as_bytes());
    format!("{slug}-{hash:016x}")
}
