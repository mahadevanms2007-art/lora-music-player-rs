use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tokio::sync::Mutex;

use super::resolver::{
    find_cached, is_bot_or_rate_limit_error, safe_id, sanitize_video_id, ytdlp_format_args,
};
use super::tools;

const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DownloadRequest {
    pub id: Option<String>,
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub uri: Option<String>,
    pub duration_sec: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResult {
    pub ok: bool,
    pub cached: bool,
    pub filename: String,
    pub file_ext: String,
    pub audio_url: String,
}

pub struct DownloadManager {
    bin_dir: PathBuf,
    ytdlp_cache_dir: PathBuf,
    in_flight: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

fn result_for_file(path: &Path, cached: bool) -> DownloadResult {
    let filename = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file_ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let audio_url = format!("/downloads/{filename}");
    DownloadResult {
        ok: true,
        cached,
        filename,
        file_ext,
        audio_url,
    }
}

fn track_key_for(req: &DownloadRequest) -> String {
    if let Some(id) = req.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return safe_id(id);
    }
    if let Some(vid) = req
        .video_id
        .as_deref()
        .map(sanitize_video_id)
        .filter(|s| !s.is_empty())
    {
        return safe_id(&format!("ytm-{vid}"));
    }
    let title = req.title.as_deref().unwrap_or("track").trim();
    let artist = req.artist.as_deref().unwrap_or("").trim();
    safe_id(&format!("{title}_{artist}"))
}

impl DownloadManager {
    pub fn new(bin_dir: PathBuf, data_dir: PathBuf) -> Self {
        let ytdlp_cache_dir = data_dir.join("ytdlp-cache");
        let _ = std::fs::create_dir_all(&ytdlp_cache_dir);
        Self {
            bin_dir,
            ytdlp_cache_dir,
            in_flight: Mutex::new(HashMap::new()),
        }
    }

    async fn acquire_track_lock(&self, key: &str) -> Arc<Mutex<()>> {
        let mut map = self.in_flight.lock().await;
        map.entry(key.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    async fn release_track_lock(&self, key: &str, lock: Arc<Mutex<()>>) {
        let mut map = self.in_flight.lock().await;
        if let Some(existing) = map.get(key) {
            // Two strong references means only `map` and our local `lock` hold it.
            if Arc::ptr_eq(existing, &lock) && Arc::strong_count(existing) == 2 {
                map.remove(key);
            }
        }
    }

    pub async fn download_track(
        &self,
        downloads_dir: &Path,
        req: &DownloadRequest,
        cookies_browser: Option<&str>,
        audio_quality: &str,
    ) -> anyhow::Result<DownloadResult> {
        tokio::fs::create_dir_all(downloads_dir).await?;

        let track_key = track_key_for(req);
        if let Some(cached) = find_cached(downloads_dir, &track_key) {
            return Ok(result_for_file(&cached, true));
        }

        let lock = self.acquire_track_lock(&track_key).await;
        let outcome = async {
            let _guard = lock.lock().await;

            // Re-check after waiting for any concurrent download of the same track.
            if let Some(cached) = find_cached(downloads_dir, &track_key) {
                return Ok(result_for_file(&cached, true));
            }

            let ytdlp_path = tools::find_ytdlp(&self.bin_dir).ok_or_else(|| {
                anyhow::anyhow!(
                    "yt-dlp is not installed. Install yt-dlp in Settings -> Tools to download tracks."
                )
            })?;
            let ffmpeg_path = tools::find_ffmpeg(&self.bin_dir);
            let out_template = downloads_dir
                .join(format!("{track_key}.%(ext)s"))
                .to_string_lossy()
                .into_owned();

            let mut last_error: Option<String> = None;

            if let Some(vid) = req
                .video_id
                .as_deref()
                .map(sanitize_video_id)
                .filter(|s| !s.is_empty())
            {
                let url = format!("https://music.youtube.com/watch?v={vid}");
                let res = run_ytdlp_download(
                    &ytdlp_path,
                    &self.ytdlp_cache_dir,
                    ffmpeg_path.as_deref(),
                    downloads_dir,
                    &out_template,
                    &url,
                    false,
                    cookies_browser,
                    audio_quality,
                    None,
                )
                .await;
                if let Some(path) = find_cached(downloads_dir, &track_key) {
                    return Ok(result_for_file(&path, false));
                }
                if let Err(err) = res {
                    let msg = err.to_string();
                    if cookies_browser.is_none() && is_bot_or_rate_limit_error(&msg) {
                        let fallback_res = run_ytdlp_download(
                            &ytdlp_path,
                            &self.ytdlp_cache_dir,
                            ffmpeg_path.as_deref(),
                            downloads_dir,
                            &out_template,
                            &url,
                            false,
                            None,
                            audio_quality,
                            Some(("web_embedded", "18/best[acodec!=none][protocol=https]")),
                        )
                        .await;
                        if let Some(path) = find_cached(downloads_dir, &track_key) {
                            return Ok(result_for_file(&path, false));
                        }
                        if let Err(fb_err) = fallback_res {
                            last_error = Some(fb_err.to_string());
                        }
                    } else {
                        last_error = Some(msg);
                    }
                }
            }

            let title = req.title.as_deref().unwrap_or("").trim();
            let artist = req.artist.as_deref().unwrap_or("").trim();
            if !title.is_empty() || !artist.is_empty() {
                let query = match (artist.is_empty(), title.is_empty()) {
                    (false, false) => format!("ytsearch1:{artist} - {title} audio"),
                    (false, true) => format!("ytsearch1:{artist} audio"),
                    (true, false) => format!("ytsearch1:{title} audio"),
                    (true, true) => unreachable!(),
                };
                let res = run_ytdlp_download(
                    &ytdlp_path,
                    &self.ytdlp_cache_dir,
                    ffmpeg_path.as_deref(),
                    downloads_dir,
                    &out_template,
                    &query,
                    true,
                    cookies_browser,
                    audio_quality,
                    None,
                )
                .await;
                if let Some(path) = find_cached(downloads_dir, &track_key) {
                    return Ok(result_for_file(&path, false));
                }
                if let Err(err) = res {
                    last_error = Some(err.to_string());
                }
            }

            anyhow::bail!(
                "{}",
                last_error.unwrap_or_else(|| "Download failed: no output file produced".to_string())
            )
        }
        .await;

        self.release_track_lock(&track_key, lock).await;
        outcome
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_ytdlp_download(
    ytdlp_path: &Path,
    cache_dir: &Path,
    ffmpeg_path: Option<&Path>,
    downloads_dir: &Path,
    out_template: &str,
    target: &str,
    is_search: bool,
    cookies_browser: Option<&str>,
    audio_quality: &str,
    client_override: Option<(&str, &str)>,
) -> anyhow::Result<()> {
    let (format_sel, format_sort) = ytdlp_format_args(audio_quality);
    let mut cmd = Command::new(ytdlp_path);
    cmd.current_dir(downloads_dir)
        .args(["--no-playlist", "--no-warnings", "--cache-dir"])
        .arg(cache_dir);
    tools::apply_ytdlp_runtime_args(&mut cmd, cookies_browser);

    if is_search {
        cmd.args([
            "--match-filter",
            "duration < 900",
            "--max-filesize",
            "35M",
        ]);
    }

    if let Some((client, fmt)) = client_override {
        cmd.args([
            "--extractor-args",
            &format!("youtube:player_client={client}"),
            "-f",
            fmt,
        ]);
    } else {
        cmd.args(["-f", format_sel, "-S", format_sort]);
    }

    if let Some(ffmpeg) = ffmpeg_path {
        cmd.arg("--ffmpeg-location").arg(ffmpeg);
    }

    cmd.args(["-o", out_template, "--", target])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    tools::configure_command(&mut cmd);

    let output = tokio::time::timeout(DOWNLOAD_TIMEOUT, cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("yt-dlp download timed out after {}s", DOWNLOAD_TIMEOUT.as_secs()))??;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("yt-dlp exited with non-zero status");
        anyhow::bail!("{detail}");
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::proxy::{parse_byte_range, serve_file_with_range, ByteRange};
    use axum::body::to_bytes;
    use axum::http::{header, StatusCode};

    fn make_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lora_audio_test_{label}_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn sanitize_video_id_strips_unsafe_chars() {
        assert_eq!(sanitize_video_id("dQw4w9WgXcQ"), "dQw4w9WgXcQ");
        assert_eq!(sanitize_video_id("../ab_c-12?x=1&y=2"), "ab_c-12x1y2");
        assert_eq!(sanitize_video_id("!!@@"), "");
    }

    #[test]
    fn safe_id_replaces_truncates_and_falls_back() {
        assert_eq!(safe_id(""), "track");
        assert_eq!(safe_id("ytm-abc_123"), "ytm-abc_123");
        assert_eq!(safe_id("Artist / Song: #1!"), "Artist___Song___1_");
        let long = "a".repeat(120);
        assert_eq!(safe_id(&long).len(), 80);
    }

    #[test]
    fn find_cached_checks_extension_and_min_size() {
        let dir = make_temp_dir("cached");

        let tiny = dir.join("song1.mp3");
        std::fs::write(&tiny, vec![0u8; 4096]).expect("write tiny file");
        assert!(find_cached(&dir, "song1").is_none());

        let valid = dir.join("song1.m4a");
        std::fs::write(&valid, vec![1u8; 4097]).expect("write valid file");
        assert_eq!(find_cached(&dir, "song1"), Some(valid));

        assert!(find_cached(&dir, "missing").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_byte_range_handles_standard_and_edge_cases() {
        assert_eq!(parse_byte_range(None, 100), ByteRange::Full);
        assert_eq!(
            parse_byte_range(Some("bytes=0-9"), 100),
            ByteRange::Partial { start: 0, end: 9 }
        );
        assert_eq!(
            parse_byte_range(Some("bytes=50-999"), 100),
            ByteRange::Partial { start: 50, end: 99 }
        );
        assert_eq!(
            parse_byte_range(Some("bytes=90-"), 100),
            ByteRange::Partial { start: 90, end: 99 }
        );
        assert_eq!(
            parse_byte_range(Some("bytes=-15"), 100),
            ByteRange::Partial { start: 85, end: 99 }
        );
        assert_eq!(
            parse_byte_range(Some("bytes=-500"), 100),
            ByteRange::Partial { start: 0, end: 99 }
        );
        assert_eq!(
            parse_byte_range(Some("bytes=100-"), 100),
            ByteRange::Unsatisfiable
        );
        assert_eq!(
            parse_byte_range(Some("bytes=20-10"), 100),
            ByteRange::Unsatisfiable
        );
        assert_eq!(
            parse_byte_range(Some("bytes=-0"), 100),
            ByteRange::Unsatisfiable
        );
        assert_eq!(
            parse_byte_range(Some("bytes=0-0"), 0),
            ByteRange::Unsatisfiable
        );
    }

    #[tokio::test]
    async fn serve_file_with_range_returns_200_206_and_416() {
        let dir = make_temp_dir("range");
        let path = dir.join("clip.mp3");
        let payload = b"0123456789abcdef";
        std::fs::write(&path, payload).expect("write test audio");

        // Full 200
        let resp = serve_file_with_range(&path, None).await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers()
                .get(header::ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok()),
            Some("bytes")
        );
        assert_eq!(
            resp.headers()
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok()),
            Some("16")
        );
        assert_eq!(
            resp.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("audio/mpeg")
        );
        let body = to_bytes(resp.into_body(), 1024).await.expect("read body");
        assert_eq!(&body[..], payload);

        // Partial start-end 206
        let resp = serve_file_with_range(&path, Some("bytes=2-5")).await;
        assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            resp.headers()
                .get(header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok()),
            Some("bytes 2-5/16")
        );
        assert_eq!(
            resp.headers()
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok()),
            Some("4")
        );
        let body = to_bytes(resp.into_body(), 1024).await.expect("read body");
        assert_eq!(&body[..], b"2345");

        // Suffix -4 206
        let resp = serve_file_with_range(&path, Some("bytes=-4")).await;
        assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            resp.headers()
                .get(header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok()),
            Some("bytes 12-15/16")
        );
        let body = to_bytes(resp.into_body(), 1024).await.expect("read body");
        assert_eq!(&body[..], b"cdef");

        // Unsatisfiable 416
        let resp = serve_file_with_range(&path, Some("bytes=50-60")).await;
        assert_eq!(resp.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(
            resp.headers()
                .get(header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok()),
            Some("bytes */16")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bot_check_and_cookies_helpers_work() {
        use crate::audio::resolver::is_bot_or_rate_limit_error;
        use crate::audio::tools::resolve_cookies_browser_arg;
        use crate::config::normalize_cookies_browser;

        assert!(is_bot_or_rate_limit_error(
            "ERROR: [youtube] IsjSfB3Wmwg: Sign in to confirm you're not a bot."
        ));
        assert!(is_bot_or_rate_limit_error("HTTP Error 429: Too Many Requests"));
        assert!(!is_bot_or_rate_limit_error("Video unavailable"));

        assert_eq!(normalize_cookies_browser(None), None);
        assert_eq!(normalize_cookies_browser(Some("  ")), None);
        assert_eq!(normalize_cookies_browser(Some("none")), None);
        assert_eq!(
            normalize_cookies_browser(Some(" zen ")),
            Some("zen".to_string())
        );

        let root = make_temp_dir("zen_profile");
        let p_other = root.join("other.profile");
        let p_default = root.join("main.default-release");
        std::fs::create_dir_all(&p_other).expect("mkdir other");
        std::fs::create_dir_all(&p_default).expect("mkdir default");
        std::fs::write(p_other.join("cookies.sqlite"), b"db").expect("write other db");
        std::fs::write(p_default.join("cookies.sqlite"), b"db").expect("write default db");
        std::fs::write(
            root.join("profiles.ini"),
            "[Profile0]\nName=other\nIsRelative=1\nPath=other.profile\n\n[Profile1]\nName=main\nIsRelative=1\nPath=main.default-release\nDefault=1\n",
        )
        .expect("write profiles.ini");

        let spec = format!("zen:{}", root.display());
        assert_eq!(
            resolve_cookies_browser_arg(Some(&spec)),
            Some(format!("firefox:{}", p_default.display()))
        );
        assert_eq!(resolve_cookies_browser_arg(Some("none")), None);
        assert_eq!(
            resolve_cookies_browser_arg(Some("firefox")),
            Some("firefox".to_string())
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn quality_expiry_and_content_range_helpers_work() {
        use crate::audio::proxy::parse_content_range_total;
        use crate::audio::resolver::{stream_expiry_unix, ytdlp_format_args};

        let (best_f, best_s) = ytdlp_format_args("best_audio");
        assert!(best_f.contains("abr>=200") && best_f.contains("acodec=opus"));
        assert!(best_s.contains("abr"));

        let (m4a_f, _) = ytdlp_format_args("best_m4a");
        assert!(m4a_f.starts_with("bestaudio[ext=m4a]"));

        let (opus_f, _) = ytdlp_format_args("opus_high");
        assert!(opus_f.starts_with("bestaudio[acodec=opus]"));

        let now = 1_700_000_000;
        let exp = now + 21_600;
        let url = format!("https://rr1---sn-abc.googlevideo.com/videoplayback?expire={exp}&itag=251");
        assert_eq!(stream_expiry_unix(&url, now), exp - 300);
        assert_eq!(
            stream_expiry_unix("https://example.com/no-expire", now),
            now + crate::audio::resolver::STREAM_CACHE_TTL_SECS
        );

        assert_eq!(parse_content_range_total("bytes 0-524287/2901291"), Some(2_901_291));
        assert_eq!(parse_content_range_total("bytes */2901291"), Some(2_901_291));
        assert_eq!(parse_content_range_total("bytes 0-100/*"), None);
    }
}
