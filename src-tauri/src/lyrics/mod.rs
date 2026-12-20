pub mod cache;
pub mod lrclib;
pub mod netease;

use std::path::PathBuf;
use std::sync::OnceLock;

use regex::Regex;
use serde::Serialize;

use self::cache::LyricsCache;

#[derive(Debug, Clone, Serialize)]
pub struct LyricsResult {
    pub ok: bool,
    pub lrc: String,
    pub source: String,
    pub synced: bool,
}

pub struct LyricsEngine {
    http: reqwest::Client,
    cache: LyricsCache,
}

impl LyricsEngine {
    pub fn new(http: reqwest::Client, lyrics_dir: PathBuf) -> Self {
        Self {
            http,
            cache: LyricsCache::new(lyrics_dir),
        }
    }

    pub async fn fetch(
        &self,
        title: &str,
        artist: &str,
        album: &str,
        duration_sec: Option<u64>,
    ) -> LyricsResult {
        let title = title.trim();
        let artist = artist.trim();
        let album = album.trim();

        if title.is_empty() {
            return LyricsResult {
                ok: true,
                lrc: String::new(),
                source: "none".to_string(),
                synced: false,
            };
        }

        // (lrc, source, from_cache)
        let mut fallback_plain: Option<(String, String, bool)> = None;

        // 1. Check disk cache (return immediately if non-empty synced lyrics exist)
        if let Some((cached_lrc, cached_source)) = self.cache.get(artist, title).await {
            if !cached_lrc.trim().is_empty() {
                if is_synced_lrc(&cached_lrc) {
                    return LyricsResult {
                        ok: true,
                        lrc: cached_lrc,
                        source: cached_source,
                        synced: true,
                    };
                }
                fallback_plain = Some((cached_lrc, cached_source, true));
            }
        }

        // 2. Try LRCLIB (prefer synced)
        match lrclib::fetch_lrclib(&self.http, title, artist, album, duration_sec).await {
            Ok(Some((lrc, true))) => {
                if let Err(err) = self.cache.set(artist, title, &lrc, "lrclib", true).await {
                    tracing::warn!(error = %err, "failed to cache LRCLIB lyrics");
                }
                return LyricsResult {
                    ok: true,
                    lrc,
                    source: "lrclib".to_string(),
                    synced: true,
                };
            }
            Ok(Some((lrc, false))) => {
                fallback_plain = Some((lrc, "lrclib".to_string(), false));
            }
            Ok(None) => {}
            Err(err) => {
                tracing::debug!(error = %err, title, artist, "LRCLIB lyrics lookup failed");
            }
        }

        // 3. Try NetEase Cloud Music (prefer synced)
        match netease::fetch_netease(&self.http, title, artist).await {
            Ok(Some((lrc, true))) => {
                if let Err(err) = self.cache.set(artist, title, &lrc, "netease", true).await {
                    tracing::warn!(error = %err, "failed to cache NetEase lyrics");
                }
                return LyricsResult {
                    ok: true,
                    lrc,
                    source: "netease".to_string(),
                    synced: true,
                };
            }
            Ok(Some((lrc, false))) => {
                if matches!(&fallback_plain, None | Some((_, _, true))) {
                    fallback_plain = Some((lrc, "netease".to_string(), false));
                }
            }
            Ok(None) => {}
            Err(err) => {
                tracing::debug!(error = %err, title, artist, "NetEase lyrics lookup failed");
            }
        }

        // 4. Return plain lyrics fallback (and cache if newly fetched)
        if let Some((lrc, source, from_cache)) = fallback_plain {
            if !from_cache {
                if let Err(err) = self.cache.set(artist, title, &lrc, &source, false).await {
                    tracing::warn!(error = %err, source, "failed to cache plain lyrics");
                }
            }
            return LyricsResult {
                ok: true,
                lrc,
                source,
                synced: false,
            };
        }

        // 5. Nothing found (do not cache misses)
        LyricsResult {
            ok: true,
            lrc: String::new(),
            source: "none".to_string(),
            synced: false,
        }
    }
}

pub fn is_synced_lrc(text: &str) -> bool {
    static LRC_TS_RE: OnceLock<Regex> = OnceLock::new();
    let re = LRC_TS_RE.get_or_init(|| {
        Regex::new(r"\[\d{1,2}:\d{2}(?:\.\d{1,3})?\]").expect("valid LRC timestamp regex")
    });
    re.is_match(text)
}

#[cfg(test)]
mod tests {
    use super::cache::{cache_key, fnv1a_64};
    use super::is_synced_lrc;

    #[test]
    fn synced_lrc_detection() {
        assert!(is_synced_lrc("[00:12.34] Hello world"));
        assert!(is_synced_lrc("[1:05.123] Three-digit ms"));
        assert!(is_synced_lrc("[02:30] Without fraction"));
        assert!(!is_synced_lrc("Plain lyrics without timestamps"));
        assert!(!is_synced_lrc("[Chorus]\nJust a section marker"));
        assert!(!is_synced_lrc(""));
    }

    #[test]
    fn cache_key_stability_and_collision_avoidance() {
        let k1 = cache_key("Daft Punk", "One More Time");
        let k2 = cache_key("daft punk", "  one more time  ");
        assert_eq!(k1, k2);
        assert!(k1.starts_with("daft_punk_one_more_time-"));
        assert!(k1
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));

        // Distinct artist/title splits that flatten to the same slug must not collide.
        let a = cache_key("a", "b_c");
        let b = cache_key("a_b", "c");
        assert_ne!(a, b);

        // Long inputs sharing a prefix must truncate cleanly and keep distinct hashes.
        let long_prefix = "artist ".repeat(12);
        let l1 = cache_key(&long_prefix, "track one");
        let l2 = cache_key(&long_prefix, "track two");
        assert_ne!(l1, l2);
        assert!(l1.len() <= 64 + 1 + 16);

        // Verify FNV-1a empty input offset basis and non-trivial output.
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_ne!(fnv1a_64(b"hello"), fnv1a_64(b"world"));
    }
}
