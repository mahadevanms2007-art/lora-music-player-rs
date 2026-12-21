use std::io::SeekFrom;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use bytes::Bytes;
use futures_util::stream;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use super::resolver::{find_cached, is_bot_or_rate_limit_error, safe_id, sanitize_video_id};
use crate::state::AppState;

const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36";
const STREAM_BUF_BYTES: usize = 65_536;
// Bounded range requests bypass YouTube's ~31 KB/s open-ended GET throttle (measured ~676 KB/s-6.7 MB/s).
const INITIAL_RANGE_BYTES: u64 = 524_288; // 512 KiB fast-start burst
const CHUNK_RANGE_BYTES: u64 = 524_288; // 512 KiB subsequent chunks (keeps chunk 2 <= 1 MiB)
const CHUNK_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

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

pub fn parse_content_range_total(content_range: &str) -> Option<u64> {
    let (_, total_str) = content_range.rsplit_once('/')?;
    let trimmed = total_str.trim();
    if trimmed == "*" {
        return None;
    }
    trimmed.parse::<u64>().ok()
}

/// Parses a client Range header to determine whether it should be served via bounded upstream chunks.
fn parse_client_range_for_chunking(range_header: Option<&str>) -> Option<(u64, Option<u64>, bool)> {
    let raw = match range_header.map(str::trim).filter(|s| !s.is_empty()) {
        None => return Some((0, None, false)),
        Some(s) => s,
    };
    let (unit, spec) = raw.split_once('=')?;
    if !unit.trim().eq_ignore_ascii_case("bytes") {
        return None;
    }
    let first = spec.split(',').next()?.trim();
    let (start_s, end_s) = first.split_once('-')?;
    let start_s = start_s.trim();
    let end_s = end_s.trim();
    if start_s.is_empty() {
        // Suffix range (bytes=-N): forward directly.
        return None;
    }
    let start = start_s.parse::<u64>().ok()?;
    if end_s.is_empty() {
        return Some((start, None, true));
    }
    let end = end_s.parse::<u64>().ok()?;
    if end >= start && (end - start + 1) > CHUNK_RANGE_BYTES {
        Some((start, Some(end), true))
    } else {
        None
    }
}

fn build_upstream_request(
    http: &reqwest::Client,
    resolved: &super::resolver::ResolvedStream,
    range_value: Option<&str>,
) -> reqwest::RequestBuilder {
    let ua = find_header_ci(&resolved.headers, "User-Agent").unwrap_or(DEFAULT_USER_AGENT);
    let mut req = http
        .get(&resolved.url)
        .timeout(CHUNK_REQUEST_TIMEOUT)
        .header(header::USER_AGENT, ua);
    if let Some(referer) = find_header_ci(&resolved.headers, "Referer") {
        req = req.header(header::REFERER, referer);
    }
    if let Some(origin) = find_header_ci(&resolved.headers, "Origin") {
        req = req.header(header::ORIGIN, origin);
    }
    if let Some(range) = range_value {
        req = req.header(header::RANGE, range);
    }
    req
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
    let (cookies_browser, audio_quality) = {
        let s = state.settings.read().await;
        (s.ytdlp_cookies_browser.clone(), s.audio_quality.clone())
    };
    let track_key = safe_id(&format!("ytm-{vid}"));
    if let Some(cached) = find_cached(&downloads_dir, &track_key) {
        return serve_file_with_range(&cached, range_header).await;
    }

    let chunk_plan = parse_client_range_for_chunking(range_header);

    for attempt in 0..2 {
        let resolved = match state
            .stream_resolver
            .resolve_url(&vid, attempt > 0, cookies_browser.as_deref(), &audio_quality)
            .await
        {
            Ok(stream) => stream,
            Err(err) => return json_error(StatusCode::BAD_GATEWAY, err.to_string()),
        };

        let first_range_string = match chunk_plan {
            Some((start, end_cap, _)) => {
                let first_end = match end_cap {
                    Some(cap) => start.saturating_add(INITIAL_RANGE_BYTES - 1).min(cap),
                    None => start.saturating_add(INITIAL_RANGE_BYTES - 1),
                };
                Some(format!("bytes={start}-{first_end}"))
            }
            None => range_header
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        };

        let req = build_upstream_request(&state.http, &resolved, first_range_string.as_deref());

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
                let content_type = up_headers
                    .get(header::CONTENT_TYPE)
                    .cloned()
                    .or_else(|| HeaderValue::from_str(&resolved.mime_type).ok());

                if let Some((req_start, req_end_cap, client_sent_range)) = chunk_plan {
                    let total_opt = if status == StatusCode::PARTIAL_CONTENT {
                        up_headers
                            .get(header::CONTENT_RANGE)
                            .and_then(|v| v.to_str().ok())
                            .and_then(parse_content_range_total)
                    } else {
                        None
                    };

                    if let Some(total_len) = total_opt {
                        let final_end = match req_end_cap {
                            Some(cap) => cap.min(total_len.saturating_sub(1)),
                            None => total_len.saturating_sub(1),
                        };
                        let first_end = req_start
                            .saturating_add(INITIAL_RANGE_BYTES - 1)
                            .min(final_end);
                        let response_len = final_end.saturating_sub(req_start) + 1;
                        let first_stream = up_resp.bytes_stream();

                        let http = state.http.clone();
                        let resolved_clone = resolved.clone();
                        let body_stream = stream::unfold(
                            (Some(first_stream), first_end + 1, final_end, http, resolved_clone),
                            |(mut current, mut next_start, end_limit, http, resolved)| async move {
                                loop {
                                    if let Some(mut s) = current.take() {
                                        use futures_util::StreamExt;
                                        match s.next().await {
                                            Some(Ok(chunk)) => {
                                                return Some((
                                                    Ok::<Bytes, std::io::Error>(chunk),
                                                    (Some(s), next_start, end_limit, http, resolved),
                                                ));
                                            }
                                            Some(Err(err)) => {
                                                return Some((
                                                    Err(std::io::Error::other(err.to_string())),
                                                    (None, end_limit + 1, end_limit, http, resolved),
                                                ));
                                            }
                                            None => {
                                                // Chunk finished; fall through to request next bounded chunk.
                                            }
                                        }
                                    }

                                    if next_start > end_limit {
                                        return None;
                                    }

                                    let chunk_end =
                                        next_start.saturating_add(CHUNK_RANGE_BYTES - 1).min(end_limit);
                                    let rng = format!("bytes={next_start}-{chunk_end}");
                                    let mut fetched = None;
                                    for _retry in 0..2 {
                                        let req = build_upstream_request(&http, &resolved, Some(&rng));
                                        match req.send().await {
                                            Ok(r) if r.status() == StatusCode::PARTIAL_CONTENT || r.status().is_success() => {
                                                fetched = Some(r.bytes_stream());
                                                break;
                                            }
                                            Ok(r) => {
                                                if _retry == 1 {
                                                    return Some((
                                                        Err(std::io::Error::other(format!(
                                                            "Upstream chunk HTTP {}",
                                                            r.status().as_u16()
                                                        ))),
                                                        (None, end_limit + 1, end_limit, http, resolved),
                                                    ));
                                                }
                                            }
                                            Err(err) => {
                                                if _retry == 1 {
                                                    return Some((
                                                        Err(std::io::Error::other(err.to_string())),
                                                        (None, end_limit + 1, end_limit, http, resolved),
                                                    ));
                                                }
                                            }
                                        }
                                    }

                                    let next_stream = fetched?;
                                    next_start = chunk_end + 1;
                                    current = Some(next_stream);
                                }
                            },
                        );

                        let mut resp = Response::new(Body::from_stream(body_stream));
                        *resp.status_mut() = if client_sent_range {
                            StatusCode::PARTIAL_CONTENT
                        } else {
                            StatusCode::OK
                        };
                        if let Some(ct) = content_type {
                            resp.headers_mut().insert(header::CONTENT_TYPE, ct);
                        }
                        if let Ok(cl) = HeaderValue::from_str(&response_len.to_string()) {
                            resp.headers_mut().insert(header::CONTENT_LENGTH, cl);
                        }
                        if client_sent_range {
                            if let Ok(cr) =
                                HeaderValue::from_str(&format!("bytes {req_start}-{final_end}/{total_len}"))
                            {
                                resp.headers_mut().insert(header::CONTENT_RANGE, cr);
                            }
                        }
                        resp.headers_mut()
                            .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                        resp.headers_mut()
                            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                        return resp;
                    }
                }

                // Direct passthrough for small bounded ranges or upstream responses without Content-Range.
                let mut resp = Response::new(Body::from_stream(up_resp.bytes_stream()));
                *resp.status_mut() = status;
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
