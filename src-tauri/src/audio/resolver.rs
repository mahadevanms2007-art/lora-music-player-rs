use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::process::Command;
use tokio::sync::RwLock;
use tracing::{debug, warn};

use super::tools;

pub const STREAM_CACHE_TTL: Duration = Duration::from_secs(7200);
const YTDLP_RESOLVE_TIMEOUT: Duration = Duration::from_secs(30);
const INNERTUBE_TIMEOUT: Duration = Duration::from_secs(12);
const CACHE_PRUNE_THRESHOLD: usize = 256;
const MIN_CACHED_BYTES: u64 = 4096;
const AUDIO_EXTENSIONS: [&str; 7] = ["mp3", "m4a", "webm", "ogg", "opus", "wav", "flac"];

#[derive(Debug, Clone)]
pub struct ResolvedStream {
    pub url: String,
    pub mime_type: String,
    pub headers: HashMap<String, String>,
    pub ext: String,
    pub from_fallback: bool,
    pub fallback_error: Option<String>,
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
    cache: RwLock<HashMap<String, (Instant, ResolvedStream)>>,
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

impl StreamResolver {
    pub fn new(http: reqwest::Client, bin_dir: PathBuf) -> Self {
        Self {
            http,
            bin_dir,
            cache: RwLock::new(HashMap::new()),
        }
    }

    pub async fn resolve_url(
        &self,
        video_id: &str,
        force_refresh: bool,
        cookies_browser: Option<&str>,
    ) -> anyhow::Result<ResolvedStream> {
        let vid = sanitize_video_id(video_id);
        if vid.is_empty() {
            anyhow::bail!("Invalid videoId");
        }

        if !force_refresh {
            let guard = self.cache.read().await;
            if let Some((expires_at, stream)) = guard.get(&vid) {
                if Instant::now() < *expires_at {
                    return Ok(stream.clone());
                }
            }
        }

        let mut errors = Vec::new();
        let mut ytdlp_error: Option<String> = None;

        // Strategy A: managed or system yt-dlp binary.
        if let Some(ytdlp_path) = tools::find_ytdlp(&self.bin_dir) {
            match resolve_via_ytdlp(&ytdlp_path, &vid, cookies_browser).await {
                Ok(stream) => {
                    self.store_cached(&vid, stream.clone()).await;
                    return Ok(stream);
                }
                Err(err) => {
                    let msg = err.to_string();
                    warn!(video_id = %vid, error = %msg, "yt-dlp resolution failed, trying InnerTube fallback");
                    errors.push(format!("yt-dlp: {msg}"));
                    ytdlp_error = Some(msg);
                }
            }
        } else {
            errors.push("yt-dlp not found".to_string());
        }

        // Strategy B: pure-Rust InnerTube player fallback for unsigned adaptive streams.
        match resolve_via_innertube(&self.http, &vid).await {
            Ok(mut stream) => {
                stream.from_fallback = true;
                stream.fallback_error = ytdlp_error;
                debug!(video_id = %vid, ext = %stream.ext, "Resolved stream via InnerTube fallback");
                self.store_cached(&vid, stream.clone()).await;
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

    pub async fn invalidate(&self, video_id: &str) {
        let vid = sanitize_video_id(video_id);
        if !vid.is_empty() {
            self.cache.write().await.remove(&vid);
        }
    }

    pub async fn clear_cache(&self) {
        self.cache.write().await.clear();
    }

    pub async fn preload(&self, video_id: &str, cookies_browser: Option<&str>) -> anyhow::Result<()> {
        self.resolve_url(video_id, false, cookies_browser)
            .await
            .map(|_| ())
    }

    async fn store_cached(&self, vid: &str, stream: ResolvedStream) {
        let mut guard = self.cache.write().await;
        let now = Instant::now();
        if guard.len() >= CACHE_PRUNE_THRESHOLD {
            guard.retain(|_, (exp, _)| *exp > now);
        }
        guard.insert(vid.to_string(), (now + STREAM_CACHE_TTL, stream));
    }
}

async fn resolve_via_ytdlp(
    ytdlp_path: &Path,
    vid: &str,
    cookies_browser: Option<&str>,
) -> anyhow::Result<ResolvedStream> {
    let url = format!("https://music.youtube.com/watch?v={vid}");
    let mut cmd = Command::new(ytdlp_path);
    cmd.args([
        "-J",
        "--no-playlist",
        "--no-warnings",
        "--no-cache-dir",
        "-f",
        "bestaudio[ext=m4a]/bestaudio[ext=webm]/bestaudio/best",
    ]);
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
    parse_ytdlp_info(&info)
}

fn parse_ytdlp_info(info: &Value) -> anyhow::Result<ResolvedStream> {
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
                .max_by(|a, b| {
                    let a_m4a = u8::from(a.get("ext").and_then(Value::as_str) == Some("m4a"));
                    let b_m4a = u8::from(b.get("ext").and_then(Value::as_str) == Some("m4a"));
                    let a_abr = a.get("abr").and_then(Value::as_f64).unwrap_or(0.0);
                    let b_abr = b.get("abr").and_then(Value::as_f64).unwrap_or(0.0);
                    a_m4a
                        .cmp(&b_m4a)
                        .then_with(|| a_abr.total_cmp(&b_abr))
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

async fn resolve_via_innertube(http: &reqwest::Client, vid: &str) -> anyhow::Result<ResolvedStream> {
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

        if let Some(stream) = extract_innertube_audio(&body, client.user_agent) {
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

fn extract_innertube_audio(body: &Value, user_agent: &str) -> Option<ResolvedStream> {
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
                let is_mp4 = u8::from(mime.starts_with("audio/mp4"));
                let bitrate = f
                    .get("averageBitrate")
                    .or_else(|| f.get("bitrate"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                (is_mp4, bitrate)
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
