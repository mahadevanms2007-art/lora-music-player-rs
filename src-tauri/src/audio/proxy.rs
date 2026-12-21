use std::io::SeekFrom;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use super::resolver::{find_cached, is_bot_or_rate_limit_error, safe_id, sanitize_video_id};
use crate::state::AppState;

const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36";
const STREAM_BUF_BYTES: usize = 65_536;
// Override the shared client's 25s total timeout so long audio streams aren't cut off mid-track.
const STREAM_REQUEST_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteRange {
    Full,
    Partial { start: u64, end: u64 },
    Unsatisfiable,
}

/// Parses an RFC 9110 single byte-range header against `total_len`.
pub fn parse_byte_range(range_header: Option<&str>, total_len: u64) -> ByteRange {
    let Some(raw) = range_header.map(str::trim).filter(|s| !s.is_empty()) else {
        return ByteRange::Full;
    };

    let Some((unit, spec)) = raw.split_once('=') else {
        return ByteRange::Full;
    };
    if !unit.trim().eq_ignore_ascii_case("bytes") {
        return ByteRange::Full;
    }

    let first_range = spec.split(',').next().unwrap_or("").trim();
    let Some((start_str, end_str)) = first_range.split_once('-') else {
        return ByteRange::Unsatisfiable;
    };
    let start_str = start_str.trim();
    let end_str = end_str.trim();

    if total_len == 0 {
        return ByteRange::Unsatisfiable;
    }

    match (start_str.is_empty(), end_str.is_empty()) {
        (false, false) => {
            let (Ok(start), Ok(end)) = (start_str.parse::<u64>(), end_str.parse::<u64>()) else {
                return ByteRange::Unsatisfiable;
            };
            if start > end || start >= total_len {
                return ByteRange::Unsatisfiable;
            }
            ByteRange::Partial {
                start,
                end: end.min(total_len - 1),
            }
        }
        (false, true) => {
            let Ok(start) = start_str.parse::<u64>() else {
                return ByteRange::Unsatisfiable;
            };
            if start >= total_len {
                return ByteRange::Unsatisfiable;
            }
            ByteRange::Partial {
                start,
                end: total_len - 1,
            }
        }
        (true, false) => {
            let Ok(suffix) = end_str.parse::<u64>() else {
                return ByteRange::Unsatisfiable;
            };
            if suffix == 0 {
                return ByteRange::Unsatisfiable;
            }
            let start = total_len.saturating_sub(suffix);
            ByteRange::Partial {
                start,
                end: total_len - 1,
            }
        }
        (true, true) => ByteRange::Unsatisfiable,
    }
}

fn json_error(status: StatusCode, msg: impl Into<String>) -> Response {
    (
        status,
        Json(json!({ "ok": false, "error": msg.into() })),
    )
        .into_response()
}

fn content_type_for_path(path: &Path) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "m4a" | "mp4" | "aac" => "audio/mp4".to_string(),
        "mp3" => "audio/mpeg".to_string(),
        "flac" => "audio/flac".to_string(),
        "wav" => "audio/wav".to_string(),
        "ogg" => "audio/ogg".to_string(),
        "opus" => "audio/ogg".to_string(),
        "webm" => "audio/webm".to_string(),
        _ => mime_guess::from_path(path)
            .first_or_octet_stream()
            .to_string(),
    }
}

pub async fn serve_file_with_range(path: &Path, range_header: Option<&str>) -> Response {
    let mut file = match tokio::fs::File::open(path).await {
        Ok(f) => f,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return json_error(StatusCode::NOT_FOUND, "File not found");
        }
        Err(err) => {
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string());
        }
    };

    let meta = match file.metadata().await {
        Ok(m) if m.is_file() => m,
        Ok(_) => return json_error(StatusCode::NOT_FOUND, "File not found"),
        Err(err) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    };

    let total_len = meta.len();
    let content_type = content_type_for_path(path);

    match parse_byte_range(range_header, total_len) {
        ByteRange::Unsatisfiable => {
            let mut resp = Response::new(Body::empty());
            *resp.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
            resp.headers_mut()
                .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
            if let Ok(val) = HeaderValue::from_str(&format!("bytes */{total_len}")) {
                resp.headers_mut().insert(header::CONTENT_RANGE, val);
            }
            resp
        }
        ByteRange::Full => {
            let stream = ReaderStream::with_capacity(file, STREAM_BUF_BYTES);
            let mut resp = Response::new(Body::from_stream(stream));
            *resp.status_mut() = StatusCode::OK;
            apply_file_headers(resp.headers_mut(), &content_type, total_len, None);
            resp
        }
        ByteRange::Partial { start, end } => {
            if let Err(err) = file.seek(SeekFrom::Start(start)).await {
                return json_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string());
            }
            let chunk_len = end - start + 1;
            let stream = ReaderStream::with_capacity(file.take(chunk_len), STREAM_BUF_BYTES);
            let mut resp = Response::new(Body::from_stream(stream));
            *resp.status_mut() = StatusCode::PARTIAL_CONTENT;
            apply_file_headers(
                resp.headers_mut(),
                &content_type,
                chunk_len,
                Some((start, end, total_len)),
            );
            resp
        }
    }
}

fn apply_file_headers(
    headers: &mut axum::http::HeaderMap,
    content_type: &str,
    content_len: u64,
    content_range: Option<(u64, u64, u64)>,
) {
    if let Ok(val) = HeaderValue::from_str(content_type) {
        headers.insert(header::CONTENT_TYPE, val);
    }
    if let Ok(val) = HeaderValue::from_str(&content_len.to_string()) {
        headers.insert(header::CONTENT_LENGTH, val);
    }
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    if let Some((start, end, total)) = content_range {
        if let Ok(val) = HeaderValue::from_str(&format!("bytes {start}-{end}/{total}")) {
            headers.insert(header::CONTENT_RANGE, val);
        }
    }
}

fn find_header_ci<'a>(
    headers: &'a std::collections::HashMap<String, String>,
    name: &str,
) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

pub async fn proxy_stream(
    state: &Arc<AppState>,
    video_id: &str,
    range_header: Option<&str>,
) -> Response {
    let vid = sanitize_video_id(video_id);
    if vid.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "Invalid videoId");
    }

    let downloads_dir = state.effective_downloads_dir().await;
    let cookies_browser = state.settings.read().await.ytdlp_cookies_browser.clone();
    let track_key = safe_id(&format!("ytm-{vid}"));
    if let Some(cached) = find_cached(&downloads_dir, &track_key) {
        return serve_file_with_range(&cached, range_header).await;
    }

    for attempt in 0..2 {
        let resolved = match state
            .stream_resolver
            .resolve_url(&vid, attempt > 0, cookies_browser.as_deref())
            .await
        {
            Ok(stream) => stream,
            Err(err) => return json_error(StatusCode::BAD_GATEWAY, err.to_string()),
        };

        let ua = find_header_ci(&resolved.headers, "User-Agent").unwrap_or(DEFAULT_USER_AGENT);
        let mut req = state
            .http
            .get(&resolved.url)
            .timeout(STREAM_REQUEST_TIMEOUT)
            .header(header::USER_AGENT, ua);

        if let Some(referer) = find_header_ci(&resolved.headers, "Referer") {
            req = req.header(header::REFERER, referer);
        }
        if let Some(origin) = find_header_ci(&resolved.headers, "Origin") {
            req = req.header(header::ORIGIN, origin);
        }
        if let Some(range) = range_header.map(str::trim).filter(|s| !s.is_empty()) {
            req = req.header(header::RANGE, range);
        }

        match req.send().await {
            Ok(up_resp) => {
                let status = up_resp.status();
                let bot_blocked = resolved
                    .fallback_error
                    .as_deref()
                    .is_some_and(is_bot_or_rate_limit_error);
                if attempt == 0
                    && !bot_blocked
                    && (status == StatusCode::FORBIDDEN || status == StatusCode::GONE)
                {
                    state.stream_resolver.invalidate(&vid).await;
                    continue;
                }

                if status == StatusCode::RANGE_NOT_SATISFIABLE {
                    let mut resp = Response::new(Body::empty());
                    *resp.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
                    resp.headers_mut()
                        .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                    if let Some(cr) = up_resp.headers().get(header::CONTENT_RANGE) {
                        resp.headers_mut().insert(header::CONTENT_RANGE, cr.clone());
                    }
                    return resp;
                }

                if !status.is_success() && status != StatusCode::PARTIAL_CONTENT {
                    let msg = if status == StatusCode::FORBIDDEN && (bot_blocked || resolved.from_fallback) {
                        "YouTube blocked this stream (HTTP 403 / rate-limit). Enable YouTube Cookies in Settings or wait a bit.".to_string()
                    } else {
                        format!("Upstream HTTP {}", status.as_u16())
                    };
                    return json_error(StatusCode::BAD_GATEWAY, msg);
                }

                let up_headers = up_resp.headers().clone();
                let mut resp = Response::new(Body::from_stream(up_resp.bytes_stream()));
                *resp.status_mut() = status;

                let content_type = up_headers
                    .get(header::CONTENT_TYPE)
                    .cloned()
                    .or_else(|| HeaderValue::from_str(&resolved.mime_type).ok());
                if let Some(ct) = content_type {
                    resp.headers_mut().insert(header::CONTENT_TYPE, ct);
                }
                for key in [header::CONTENT_LENGTH, header::CONTENT_RANGE] {
                    if let Some(val) = up_headers.get(&key) {
                        resp.headers_mut().insert(key, val.clone());
                    }
                }
                resp.headers_mut()
                    .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                resp.headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

                return resp;
            }
            Err(err) => {
                return json_error(StatusCode::BAD_GATEWAY, err.to_string());
            }
        }
    }

    json_error(StatusCode::BAD_GATEWAY, "Stream proxy exhausted retries")
}
