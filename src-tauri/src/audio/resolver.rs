use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::process::Command;
use tokio::sync::{Mutex, RwLock};
use tracing::{debug, warn};
use url::Url;

use super::tools;
use crate::config::write_json_atomic;

pub const STREAM_CACHE_TTL_SECS: u64 = 4 * 3600;
const EXPIRE_SAFETY_MARGIN_SECS: u64 = 300;
const YTDLP_RESOLVE_TIMEOUT: Duration = Duration::from_secs(30);
const INNERTUBE_TIMEOUT: Duration = Duration::from_secs(12);
const CACHE_PRUNE_THRESHOLD: usize = 512;
const MIN_CACHED_BYTES: u64 = 4096;
const AUDIO_EXTENSIONS: [&str; 8] = ["mp3", "m4a", "mp4", "webm", "ogg", "opus", "wav", "flac"];
const BOT_COOLDOWN_SECS: u64 = 600;
const WEB_EMBEDDED_FORMAT: &str = "18/best[acodec!=none][protocol=https]";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedStream {
    pub url: String,
    pub mime_type: String,
    pub headers: HashMap<String, String>,
    pub ext: String,
    #[serde(default)]
    pub from_fallback: bool,
    #[serde(default)]
    pub fallback_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedStreamEntry {
    expires_at_unix: u64,
    quality: String,
    stream: ResolvedStream,
}

pub fn ytdlp_format_args(audio_quality: &str) -> (&'static str, &'static str) {
    match audio_quality.trim().to_ascii_lowercase().as_str() {
        "best_m4a" => (
            "bestaudio[ext=m4a]/bestaudio[acodec=opus]/bestaudio/best",
            "ext:m4a,abr,asr",
        ),
        "opus_high" => (
            "bestaudio[acodec=opus]/bestaudio[ext=webm]/bestaudio[ext=m4a]/bestaudio/best",
            "acodec:opus,abr,asr",
        ),
        _ => (
            "bestaudio[abr>=200]/bestaudio[acodec=opus]/bestaudio[ext=webm]/bestaudio[ext=m4a]/bestaudio/best",
            "abr,acodec:opus,asr",
        ),
    }
}

pub fn normalize_audio_quality(audio_quality: &str) -> &'static str {
    match audio_quality.trim().to_ascii_lowercase().as_str() {
        "best_m4a" => "best_m4a",
        "opus_high" => "opus_high",
        _ => "best_audio",
    }
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn stream_expiry_unix(stream_url: &str, now_unix: u64) -> u64 {
    if let Ok(parsed) = Url::parse(stream_url) {
        if let Some((_, raw_exp)) = parsed.query_pairs().find(|(k, _)| k == "expire") {
            if let Ok(exp) = raw_exp.parse::<u64>() {
                if exp > now_unix + EXPIRE_SAFETY_MARGIN_SECS {
                    return exp - EXPIRE_SAFETY_MARGIN_SECS;
                }
            }
        }
    }
    now_unix + STREAM_CACHE_TTL_SECS
}

pub fn is_bot_or_rate_limit_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("not a bot")
        || lower.contains("sign in to confirm")
        || lower.contains("http error 429")
        || lower.contains("too many requests")
        || lower.contains("http 429")
}

pub struct StreamResolver {
    http: reqwest::Client,
    bin_dir: PathBuf,
    ytdlp_cache_dir: PathBuf,
    cache_path: PathBuf,
    cache: RwLock<HashMap<String, CachedStreamEntry>>,
    in_flight: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    bot_cooldown_until: RwLock<u64>,
}

pub fn sanitize_video_id(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect()
}

pub fn safe_id(raw: &str) -> String {
    let source = if raw.is_empty() { "track" } else { raw };
    let cleaned: String = source
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    if cleaned.is_empty() {
        "track".to_string()
    } else {
        cleaned
    }
}

pub fn find_cached(downloads_dir: &Path, track_key: &str) -> Option<PathBuf> {
    if track_key.is_empty() {
        return None;
    }
    for ext in AUDIO_EXTENSIONS {
        let candidate = downloads_dir.join(format!("{track_key}.{ext}"));
        if let Ok(meta) = std::fs::metadata(&candidate) {
            if meta.is_file() && meta.len() > MIN_CACHED_BYTES {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn mime_for_ext(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "m4a" | "mp4" => "audio/mp4",
        "webm" | "opus" => "audio/webm",
        "ogg" => "audio/ogg",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        _ => "audio/mp4",
    }
}

fn load_persisted_cache(path: &Path) -> HashMap<String, CachedStreamEntry> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(mut map) = serde_json::from_str::<HashMap<String, CachedStreamEntry>>(&raw) else {
        return HashMap::new();
    };
    let now = unix_now_secs();
    map.retain(|_, entry| entry.expires_at_unix > now && !entry.stream.url.is_empty());
    map
}

impl StreamResolver {
    pub fn new(http: reqwest::Client, bin_dir: PathBuf, data_dir: PathBuf) -> Self {
        let ytdlp_cache_dir = data_dir.join("ytdlp-cache");
        let _ = std::fs::create_dir_all(&ytdlp_cache_dir);
        let cache_path = data_dir.join("stream_cache.json");
        let initial_cache = load_persisted_cache(&cache_path);
        Self {
            http,
            bin_dir,
            ytdlp_cache_dir,
            cache_path,
            cache: RwLock::new(initial_cache),
            in_flight: Mutex::new(HashMap::new()),
            bot_cooldown_until: RwLock::new(0),
        }
    }

    async fn acquire_flight_lock(&self, vid: &str) -> Arc<Mutex<()>> {
        let mut map = self.in_flight.lock().await;
        map.entry(vid.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    async fn release_flight_lock(&self, vid: &str, lock: Arc<Mutex<()>>) {
        let mut map = self.in_flight.lock().await;
        if let Some(existing) = map.get(vid) {
            if Arc::ptr_eq(existing, &lock) && Arc::strong_count(existing) == 2 {
                map.remove(vid);
            }
        }
    }

    async fn lookup_cached(&self, vid: &str, quality: &str) -> Option<ResolvedStream> {
        let now = unix_now_secs();
        let guard = self.cache.read().await;
        let entry = guard.get(vid)?;
        if entry.expires_at_unix > now && entry.quality == quality {
            Some(entry.stream.clone())
        } else {
            None
        }
    }

    pub async fn resolve_url(
        &self,
        video_id: &str,
        force_refresh: bool,
        cookies_browser: Option<&str>,
        audio_quality: &str,
    ) -> anyhow::Result<ResolvedStream> {
        let vid = sanitize_video_id(video_id);
        if vid.is_empty() {
            anyhow::bail!("Invalid videoId");
        }
        let quality = normalize_audio_quality(audio_quality);

        if !force_refresh {
            if let Some(cached) = self.lookup_cached(&vid, quality).await {
                return Ok(cached);
            }
        }

        // Single-flight per videoId prevents duplicate yt-dlp launches from preload + play + proxy.
        let lock = self.acquire_flight_lock(&vid).await;
        let outcome = async {
            let _guard = lock.lock().await;
            if !force_refresh {
                if let Some(cached) = self.lookup_cached(&vid, quality).await {
                    return Ok(cached);
                }
            }

            let mut errors = Vec::new();
            let mut ytdlp_error: Option<String> = None;

            // Strategy A: managed or system yt-dlp binary (supports JS sig solving & highest quality).
            if let Some(ytdlp_path) = tools::find_ytdlp(&self.bin_dir) {
                let in_bot_cooldown = cookies_browser.is_none()
                    && *self.bot_cooldown_until.read().await > unix_now_secs();

                if !in_bot_cooldown {
                    match resolve_via_ytdlp(
                        &ytdlp_path,
                        &self.ytdlp_cache_dir,
                        &vid,
                        cookies_browser,
                        quality,
                        None,
                    )
                    .await
                    {
                        Ok(stream) => {
                            self.store_cached(&vid, quality, stream.clone()).await;
                            return Ok(stream);
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            warn!(video_id = %vid, error = %msg, "yt-dlp resolution failed, trying fallback");
                            if cookies_browser.is_none() && is_bot_or_rate_limit_error(&msg) {
                                *self.bot_cooldown_until.write().await =
                                    unix_now_secs() + BOT_COOLDOWN_SECS;
                            }
                            errors.push(format!("yt-dlp: {msg}"));
                            ytdlp_error = Some(msg);
                        }
                    }
                }

                // Strategy A2: zero-cookie web_embedded fallback (bypasses anonymous bot check with full-range mp4/AAC).
                if cookies_browser.is_none()
                    && (in_bot_cooldown
                        || ytdlp_error
                            .as_deref()
                            .is_some_and(is_bot_or_rate_limit_error))
                {
                    match resolve_via_ytdlp(
                        &ytdlp_path,
                        &self.ytdlp_cache_dir,
                        &vid,
                        None,
                        quality,
                        Some(("web_embedded", WEB_EMBEDDED_FORMAT)),
                    )
                    .await
                    {
                        Ok(stream) => {
                            debug!(video_id = %vid, ext = %stream.ext, "Resolved full stream via web_embedded fallback");
                            self.store_cached(&vid, quality, stream.clone()).await;
                            return Ok(stream);
                        }
                        Err(err) => {
                            warn!(video_id = %vid, error = %err, "web_embedded fallback failed");
                            errors.push(format!("web_embedded: {err}"));
                        }
                    }
                }
            } else {
                errors.push("yt-dlp not found".to_string());
            }

            // Strategy B: pure-Rust InnerTube player fallback for unsigned adaptive streams.
            match resolve_via_innertube(&self.http, &vid, quality).await {
                Ok(mut stream) => {
                    stream.from_fallback = true;
                    stream.fallback_error = ytdlp_error;
                    debug!(video_id = %vid, ext = %stream.ext, "Resolved stream via InnerTube fallback");
                    self.store_cached(&vid, quality, stream.clone()).await;
                    return Ok(stream);
                }
                Err(err) => {
                    warn!(video_id = %vid, error = %err, "InnerTube fallback resolution failed");
                    errors.push(format!("innertube: {err}"));
                }
            }

            if ytdlp_error
                .as_deref()
                .is_some_and(is_bot_or_rate_limit_error)
            {
                anyhow::bail!(
                    "YouTube rate-limited or requested a bot check for {vid}. Wait a bit or enable YouTube Cookies in Settings."
                );
            }

            anyhow::bail!(
                "Could not resolve audio stream for {vid}. Install yt-dlp in Settings -> Tools. ({})",
                errors.join("; ")
            )
        }
        .await;

        self.release_flight_lock(&vid, lock).await;
        outcome
    }

    pub async fn invalidate(&self, video_id: &str) {
        let vid = sanitize_video_id(video_id);
        if !vid.is_empty() {
            let snapshot = {
                let mut guard = self.cache.write().await;
                if guard.remove(&vid).is_some() {
                    Some(guard.clone())
                } else {
                    None
                }
            };
            if let Some(map) = snapshot {
                self.persist_snapshot(map);
            }
        }
    }

    pub async fn clear_cache(&self) {
        *self.bot_cooldown_until.write().await = 0;
        let snapshot = {
            let mut guard = self.cache.write().await;
            guard.clear();
            guard.clone()
        };
        self.persist_snapshot(snapshot);
    }

    pub async fn preload(
        &self,
        video_id: &str,
        cookies_browser: Option<&str>,
        audio_quality: &str,
    ) -> anyhow::Result<()> {
        self.resolve_url(video_id, false, cookies_browser, audio_quality)
            .await
            .map(|_| ())
    }

    async fn store_cached(&self, vid: &str, quality: &str, stream: ResolvedStream) {
        let now = unix_now_secs();
        let expires_at_unix = stream_expiry_unix(&stream.url, now);
        // Only persist non-fallback URLs (or short-TTL cache fallback in memory only) so restarts retry yt-dlp.
        let persist_snapshot = {
            let mut guard = self.cache.write().await;
            if guard.len() >= CACHE_PRUNE_THRESHOLD {
                guard.retain(|_, entry| entry.expires_at_unix > now);
            }
            guard.insert(
                vid.to_string(),
                CachedStreamEntry {
                    expires_at_unix: if stream.from_fallback {
                        now + 600
                    } else {
                        expires_at_unix
                    },
                    quality: quality.to_string(),
                    stream: stream.clone(),
                },
            );
            if stream.from_fallback {
                None
            } else {
                Some(
                    guard
                        .iter()
                        .filter(|(_, e)| !e.stream.from_fallback && e.expires_at_unix > now)
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect::<HashMap<_, _>>(),
                )
            }
        };
        if let Some(map) = persist_snapshot {
            self.persist_snapshot(map);
        }
    }

    fn persist_snapshot(&self, map: HashMap<String, CachedStreamEntry>) {
        let path = self.cache_path.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(err) = write_json_atomic(&path, &map) {
                debug!(path = %path.display(), error = %err, "Failed to persist stream cache");
            }
        });
    }
}

async fn resolve_via_ytdlp(
    ytdlp_path: &Path,
    cache_dir: &Path,
    vid: &str,
    cookies_browser: Option<&str>,
    audio_quality: &str,
    client_override: Option<(&str, &str)>,
) -> anyhow::Result<ResolvedStream> {
    let url = format!("https://music.youtube.com/watch?v={vid}");
    let (format_sel, format_sort) = ytdlp_format_args(audio_quality);
    let mut cmd = Command::new(ytdlp_path);
    cmd.args([
        "-J",
        "--skip-download",
        "--no-playlist",
        "--no-warnings",
        "--no-write-subs",
        "--cache-dir",
    ])
    .arg(cache_dir);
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
    tools::apply_ytdlp_runtime_args(&mut cmd, cookies_browser);
    cmd.arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    tools::configure_command(&mut cmd);

    let output = tokio::time::timeout(YTDLP_RESOLVE_TIMEOUT, cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("yt-dlp timed out after {}s", YTDLP_RESOLVE_TIMEOUT.as_secs()))??;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("non-zero exit status");
        anyhow::bail!("{detail}");
    }

    let info: Value = serde_json::from_slice(&output.stdout)?;
    parse_ytdlp_info(&info, audio_quality)
}

fn format_rank(ext: &str, acodec: &str, bitrate: u64, audio_quality: &str) -> (u8, u8, u64) {
    let is_high = u8::from(bitrate >= 200_000 || bitrate >= 200);
    let is_opus = acodec.contains("opus") || ext == "webm" || ext == "opus";
    let is_m4a = ext == "m4a" || ext == "mp4" || acodec.contains("mp4a");
    let pref = match audio_quality {
        "best_m4a" => u8::from(is_m4a),
        _ => u8::from(is_opus),
    };
    (is_high, pref, bitrate)
}

fn parse_ytdlp_info(info: &Value, audio_quality: &str) -> anyhow::Result<ResolvedStream> {
    let mut direct_url = info
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut ext = info
        .get("ext")
        .and_then(Value::as_str)
        .unwrap_or("m4a")
        .to_ascii_lowercase();
    let mut headers = extract_headers(info.get("http_headers"));

    if direct_url.is_empty() {
        if let Some(formats) = info.get("formats").and_then(Value::as_array) {
            let best = formats
                .iter()
                .filter(|f| {
                    let acodec = f.get("acodec").and_then(Value::as_str);
                    let has_audio = matches!(acodec, Some(c) if !c.is_empty() && c != "none");
                    let has_url = f
                        .get("url")
                        .and_then(Value::as_str)
                        .map(|u| !u.is_empty())
                        .unwrap_or(false);
                    has_audio && has_url
                })
                .max_by_key(|f| {
                    let f_ext = f
                        .get("ext")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let f_acodec = f
                        .get("acodec")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let f_abr = f.get("abr").and_then(Value::as_f64).unwrap_or(0.0).round() as u64;
                    format_rank(&f_ext, &f_acodec, f_abr, audio_quality)
                });

            if let Some(fmt) = best {
                direct_url = fmt
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if let Some(fmt_ext) = fmt.get("ext").and_then(Value::as_str) {
                    ext = fmt_ext.to_ascii_lowercase();
                }
                let fmt_headers = extract_headers(fmt.get("http_headers"));
                if !fmt_headers.is_empty() {
                    headers = fmt_headers;
                }
            }
        }
    }

    if direct_url.is_empty() {
        anyhow::bail!("yt-dlp returned no direct audio URL");
    }

    Ok(ResolvedStream {
        url: direct_url,
        mime_type: mime_for_ext(&ext).to_string(),
        headers,
        ext,
        from_fallback: false,
        fallback_error: None,
    })
}

fn extract_headers(val: Option<&Value>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(obj) = val.and_then(Value::as_object) {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                map.insert(k.clone(), s.to_string());
            }
        }
    }
    map
}

struct InnerTubeClient {
    name: &'static str,
    client_id: &'static str,
    version: &'static str,
    user_agent: &'static str,
    body_client: fn() -> Value,
}

fn android_vr_client_json() -> Value {
    json!({
        "clientName": "ANDROID_VR",
        "clientVersion": "1.60.19",
        "androidSdkVersion": 32,
        "deviceMake": "Oculus",
        "deviceModel": "Quest 3",
        "osName": "Android",
        "osVersion": "12L",
        "hl": "en",
        "gl": "US"
    })
}

fn ios_client_json() -> Value {
    json!({
        "clientName": "IOS",
        "clientVersion": "20.10.4",
        "deviceMake": "Apple",
        "deviceModel": "iPhone16,2",
        "osName": "iPhone",
        "osVersion": "18.3.2.22D82",
        "hl": "en",
        "gl": "US"
    })
}

const INNERTUBE_CLIENTS: [InnerTubeClient; 2] = [
    InnerTubeClient {
        name: "ANDROID_VR",
        client_id: "28",
        version: "1.60.19",
        user_agent: "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
        body_client: android_vr_client_json,
    },
    InnerTubeClient {
        name: "IOS",
        client_id: "5",
        version: "20.10.4",
        user_agent: "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        body_client: ios_client_json,
    },
];

async fn resolve_via_innertube(
    http: &reqwest::Client,
    vid: &str,
    audio_quality: &str,
) -> anyhow::Result<ResolvedStream> {
    let mut last_err = None;

    for client in &INNERTUBE_CLIENTS {
        let payload = json!({
            "context": { "client": (client.body_client)() },
            "videoId": vid,
            "contentCheckOk": true,
            "racyCheckOk": true
        });

        let resp = match http
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .timeout(INNERTUBE_TIMEOUT)
            .header("User-Agent", client.user_agent)
            .header("X-YouTube-Client-Name", client.client_id)
            .header("X-YouTube-Client-Version", client.version)
            .json(&payload)
            .send()
            .await
        {
            Ok(r) => r,
            Err(err) => {
                last_err = Some(format!("{}: {err}", client.name));
                continue;
            }
        };

        if !resp.status().is_success() {
            last_err = Some(format!("{}: HTTP {}", client.name, resp.status()));
            continue;
        }

        let body: Value = match resp.json().await {
            Ok(v) => v,
            Err(err) => {
                last_err = Some(format!("{}: invalid JSON ({err})", client.name));
                continue;
            }
        };

        if let Some(stream) = extract_innertube_audio(&body, client.user_agent, audio_quality) {
            return Ok(stream);
        }

        let status = body
            .pointer("/playabilityStatus/status")
            .and_then(Value::as_str)
            .unwrap_or("UNKNOWN");
        last_err = Some(format!(
            "{}: no unsigned audio stream (status={status})",
            client.name
        ));
    }

    anyhow::bail!(
        "{}",
        last_err.unwrap_or_else(|| "no InnerTube audio stream available".to_string())
    )
}

fn extract_innertube_audio(
    body: &Value,
    user_agent: &str,
    audio_quality: &str,
) -> Option<ResolvedStream> {
    let adaptive = body
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array);
    let progressive = body
        .pointer("/streamingData/formats")
        .and_then(Value::as_array);

    let pick_from = |list: &[Value]| -> Option<ResolvedStream> {
        let best = list
            .iter()
            .filter(|f| {
                let mime = f.get("mimeType").and_then(Value::as_str).unwrap_or("");
                let has_url = f
                    .get("url")
                    .and_then(Value::as_str)
                    .map(|u| !u.is_empty())
                    .unwrap_or(false);
                has_url && mime.to_ascii_lowercase().starts_with("audio/")
            })
            .max_by_key(|f| {
                let mime = f
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let ext = if mime.starts_with("audio/webm") {
                    "webm"
                } else if mime.starts_with("audio/mp4") {
                    "m4a"
                } else {
                    ""
                };
                let bitrate = f
                    .get("averageBitrate")
                    .or_else(|| f.get("bitrate"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                format_rank(ext, &mime, bitrate, audio_quality)
            })?;

        let raw_mime = best.get("mimeType").and_then(Value::as_str)?;
        let mime_type = raw_mime
            .split(';')
            .next()
            .unwrap_or("audio/mp4")
            .trim()
            .to_ascii_lowercase();
        let ext = match mime_type.as_str() {
            "audio/mp4" => "m4a",
            "audio/webm" => "webm",
            "audio/ogg" => "ogg",
            "audio/mpeg" => "mp3",
            _ => "m4a",
        }
        .to_string();
        let url = best.get("url").and_then(Value::as_str)?.to_string();
        let mut headers = HashMap::new();
        headers.insert("User-Agent".to_string(), user_agent.to_string());

        Some(ResolvedStream {
            url,
            mime_type,
            headers,
            ext,
            from_fallback: true,
            fallback_error: None,
        })
    };

    if let Some(list) = adaptive {
        if let Some(found) = pick_from(list) {
            return Some(found);
        }
    }
    progressive.and_then(|list| pick_from(list))
}
