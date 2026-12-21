use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{bail, Context};
use bytes::{Bytes, BytesMut};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::{Host, Url};

const SPONSORBLOCK_API: &str = "https://sponsor.ajay.app/api/skipSegments";
const SPONSORBLOCK_CATEGORIES: &str =
    r#"["music_offtopic","intro","outro","sponsor","selfpromo"]"#;
const TRANSLATE_API: &str = "https://translate.googleapis.com/translate_a/single";
const TRANSLATE_CHUNK_LINES: usize = 60;
const TRANSLATE_CHUNK_MAX_CHARS: usize = 4000;
const MAX_COVER_BYTES: usize = 10 * 1024 * 1024;
const MAX_COVER_REDIRECTS: usize = 3;

const ALLOWED_COVER_DOMAINS: &[&str] = &[
    "googleusercontent.com",
    "ggpht.com",
    "ytimg.com",
    "youtube.com",
    "scdn.co",
    "spotifycdn.com",
    "mzstatic.com",
    "deezer.com",
    "dzcdn.net",
    "last.fm",
    "lst.fm",
    "music.126.net",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SponsorSegment {
    pub start: f64,
    pub end: f64,
    pub category: String,
}

pub async fn fetch_sponsorblock(http: &reqwest::Client, video_id: &str) -> Vec<SponsorSegment> {
    let vid: String = video_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(64)
        .collect();
    if vid.is_empty() {
        return Vec::new();
    }

    let resp = match http
        .get(SPONSORBLOCK_API)
        .query(&[
            ("videoID", vid.as_str()),
            ("categories", SPONSORBLOCK_CATEGORIES),
        ])
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        _ => return Vec::new(),
    };

    let Ok(body) = resp.text().await else {
        return Vec::new();
    };
    parse_sponsorblock_json(&body)
}

fn parse_sponsorblock_json(raw: &str) -> Vec<SponsorSegment> {
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(items) = val.as_array() else {
        return Vec::new();
    };

    let mut segments: Vec<SponsorSegment> = items
        .iter()
        .filter_map(|item| {
            let pair = item.get("segment")?.as_array()?;
            let start = pair.first()?.as_f64()?;
            let end = pair.get(1)?.as_f64()?;
            let category = item.get("category")?.as_str()?.trim();
            if !start.is_finite() || !end.is_finite() || start < 0.0 || end <= start || category.is_empty() {
                return None;
            }
            Some(SponsorSegment {
                start,
                end,
                category: category.to_string(),
            })
        })
        .collect();

    segments.sort_by(|a, b| a.start.total_cmp(&b.start).then_with(|| a.end.total_cmp(&b.end)));
    segments
}

pub async fn translate_lines(
    http: &reqwest::Client,
    lines: &[String],
    target_lang: &str,
) -> anyhow::Result<Vec<String>> {
    let tl = sanitize_target_lang(target_lang);
    if tl.is_empty() {
        bail!("invalid target language");
    }
    if lines.is_empty() {
        return Ok(Vec::new());
    }

    let mut output = lines.to_vec();
    let mut start = 0usize;

    while start < lines.len() {
        let mut end = start;
        let mut non_empty_indices: Vec<usize> = Vec::new();
        let mut sanitized_texts: Vec<String> = Vec::new();
        let mut char_budget = 0usize;

        while end < lines.len() && (end - start) < TRANSLATE_CHUNK_LINES {
            let line = lines[end].replace(['\r', '\n'], " ");
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                let added = trimmed.len() + usize::from(!sanitized_texts.is_empty());
                if !sanitized_texts.is_empty() && char_budget + added > TRANSLATE_CHUNK_MAX_CHARS {
                    break;
                }
                char_budget += added;
                non_empty_indices.push(end);
                sanitized_texts.push(trimmed.to_string());
            }
            end += 1;
        }

        if !sanitized_texts.is_empty() {
            let joined = sanitized_texts.join("\n");
            let resp = http
                .get(TRANSLATE_API)
                .query(&[
                    ("client", "gtx"),
                    ("sl", "auto"),
                    ("tl", tl.as_str()),
                    ("dt", "t"),
                    ("q", joined.as_str()),
                ])
                .header(reqwest::header::ACCEPT, "application/json")
                .send()
                .await
                .context("translate request failed")?;

            if !resp.status().is_success() {
                bail!("translate API returned HTTP {}", resp.status());
            }

            let data: Value = resp
                .json()
                .await
                .context("failed to parse translate API JSON")?;

            let translated_full = extract_translated_text(&data);
            let translated_parts: Vec<&str> = translated_full.split('\n').collect();

            if translated_parts.len() == non_empty_indices.len() {
                for (idx, part) in non_empty_indices.into_iter().zip(translated_parts) {
                    output[idx] = part.trim().to_string();
                }
            } else {
                // Preserve exact line count even if the upstream translator merged/split newlines.
                for (pos, idx) in non_empty_indices.into_iter().enumerate() {
                    if let Some(part) = translated_parts.get(pos) {
                        let cleaned = part.trim();
                        if !cleaned.is_empty() {
                            output[idx] = cleaned.to_string();
                        }
                    }
                }
            }
        }

        start = end;
    }

    Ok(output)
}

fn sanitize_target_lang(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphabetic() || *c == '-')
        .take(16)
        .collect()
}

fn extract_translated_text(data: &Value) -> String {
    let Some(segments) = data.get(0).and_then(Value::as_array) else {
        return String::new();
    };
    let mut combined = String::new();
    for seg in segments {
        if let Some(chunk) = seg.get(0).and_then(Value::as_str) {
            combined.push_str(chunk);
        }
    }
    combined
}

/// Validates that a cover-art URL is strictly HTTPS on port 443 and targets
/// an allowlisted album-art domain (never an IP literal, localhost, or spoofed host).
pub fn validate_cover_url(raw_url: &str) -> anyhow::Result<Url> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        bail!("cover URL is empty");
    }

    let url = Url::parse(trimmed).context("invalid cover URL")?;
    if url.scheme() != "https" {
        bail!("cover URL must use https");
    }
    if !url.username().is_empty() || url.password().is_some() {
        bail!("cover URL must not include userinfo");
    }
    if url.port_or_known_default() != Some(443) {
        bail!("cover URL must use port 443");
    }

    let domain = match url.host() {
        Some(Host::Domain(d)) => d.to_ascii_lowercase(),
        Some(Host::Ipv4(_)) | Some(Host::Ipv6(_)) => bail!("cover URL must not use an IP literal"),
        None => bail!("cover URL is missing a host"),
    };

    if domain.is_empty()
        || domain == "localhost"
        || domain.ends_with(".localhost")
        || domain.ends_with('.')
        || domain.contains("..")
        || domain.parse::<std::net::IpAddr>().is_ok()
    {
        bail!("cover URL host is disallowed");
    }

    let allowed = ALLOWED_COVER_DOMAINS.iter().any(|suffix| {
        domain == *suffix || domain.ends_with(&format!(".{suffix}"))
    });
    if !allowed {
        bail!("cover URL host '{domain}' is not in the allowlist");
    }

    Ok(url)
}

fn cover_http_client() -> anyhow::Result<&'static reqwest::Client> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    match CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
            .build()
            .map_err(|e| e.to_string())
    }) {
        Ok(client) => Ok(client),
        Err(msg) => bail!("failed to initialize cover proxy HTTP client: {msg}"),
    }
}

pub async fn proxy_cover(_http: &reqwest::Client, raw_url: &str) -> anyhow::Result<(Bytes, String)> {
    let client = cover_http_client()?;
    let mut current_url = validate_cover_url(raw_url)?;

    let mut resp = {
        let mut hop = 0usize;
        loop {
            let r = client
                .get(current_url.clone())
                .send()
                .await
                .context("cover upstream request failed")?;

            if r.status().is_redirection() {
                if hop >= MAX_COVER_REDIRECTS {
                    bail!("too many cover redirects");
                }
                let Some(location) = r.headers().get(reqwest::header::LOCATION) else {
                    bail!("redirect response missing Location header");
                };
                let location_str = location
                    .to_str()
                    .context("invalid characters in redirect Location header")?;
                let next_url = current_url
                    .join(location_str)
                    .context("invalid redirect target URL")?;
                current_url = validate_cover_url(next_url.as_str())?;
                hop += 1;
                continue;
            }
            break r;
        }
    };

    // Defense in depth: ensure final URL still satisfies the allowlist.
    let _ = validate_cover_url(resp.url().as_str())?;

    if !resp.status().is_success() {
        bail!("cover upstream returned HTTP {}", resp.status());
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or("");
    if !content_type.to_ascii_lowercase().starts_with("image/") {
        bail!("upstream content-type is not an image");
    }
    let clean_content_type = content_type.to_string();

    if let Some(len) = resp.content_length() {
        if len > MAX_COVER_BYTES as u64 {
            bail!("cover image exceeds maximum allowed size of 10 MB");
        }
    }

    let mut buf = BytesMut::new();
    while let Some(chunk) = resp.chunk().await.context("failed reading cover body")? {
        if buf.len().saturating_add(chunk.len()) > MAX_COVER_BYTES {
            bail!("cover image exceeds maximum allowed size of 10 MB");
        }
        buf.extend_from_slice(&chunk);
    }
    if buf.is_empty() {
        bail!("cover image response was empty");
    }

    Ok((buf.freeze(), clean_content_type))
}

#[cfg(test)]
mod tests {
    use super::{
        extract_translated_text, parse_sponsorblock_json, sanitize_target_lang, validate_cover_url,
        SponsorSegment,
    };

    #[test]
    fn cover_ssrf_allowlist() {
        assert!(validate_cover_url("https://lh3.googleusercontent.com/abc=w544-h544").is_ok());
        assert!(validate_cover_url("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg").is_ok());
        assert!(validate_cover_url("https://p1.music.126.net/cover.jpg").is_ok());
        assert!(validate_cover_url("https://i.scdn.co/image/ab67616d0000b273").is_ok());

        // Blocked URLs
        assert!(validate_cover_url("http://127.0.0.1/secret.png").is_err());
        assert!(validate_cover_url("https://127.0.0.1/secret.png").is_err());
        assert!(validate_cover_url("https://evil.com/lh3.googleusercontent.com").is_err());
        assert!(validate_cover_url("https://evilgoogleusercontent.com/a.jpg").is_err());
        assert!(validate_cover_url("http://169.254.169.254/latest/meta-data/").is_err());
        assert!(validate_cover_url("https://[::1]/a.jpg").is_err());
        assert!(validate_cover_url("https://localhost/a.jpg").is_err());
        assert!(validate_cover_url("https://lh3.googleusercontent.com:8443/a.jpg").is_err());
        assert!(validate_cover_url("http://i.ytimg.com/vi/abc/hqdefault.jpg").is_err());
        assert!(validate_cover_url("https://user:pass@i.ytimg.com/vi/abc/hqdefault.jpg").is_err());
        assert!(validate_cover_url("https://i.ytimg.com./vi/abc/hqdefault.jpg").is_err());
        assert!(validate_cover_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn sponsorblock_parsing_and_sorting() {
        let sample = r#"[
            {"segment": [120.5, 145.0], "category": "outro"},
            {"segment": [0.0, 14.2], "category": "intro"},
            {"segment": [30.0, 30.0], "category": "sponsor"},
            {"segment": [-5.0, 2.0], "category": "intro"},
            {"segment": [45.0, 62.5], "category": "music_offtopic"},
            {"segment": [10.0, 20.0], "category": ""}
        ]"#;

        let parsed = parse_sponsorblock_json(sample);
        assert_eq!(
            parsed,
            vec![
                SponsorSegment {
                    start: 0.0,
                    end: 14.2,
                    category: "intro".to_string(),
                },
                SponsorSegment {
                    start: 45.0,
                    end: 62.5,
                    category: "music_offtopic".to_string(),
                },
                SponsorSegment {
                    start: 120.5,
                    end: 145.0,
                    category: "outro".to_string(),
                },
            ]
        );

        assert!(parse_sponsorblock_json("not json").is_empty());
        assert!(parse_sponsorblock_json("{}").is_empty());
    }

    #[test]
    fn translate_helpers() {
        assert_eq!(sanitize_target_lang("zh-CN"), "zh-CN");
        assert_eq!(sanitize_target_lang("en&dt=rm"), "endtrm");
        let payload = serde_json::json!([
            [["Hello\n", "Hola\n"], ["World", "Mundo"]],
            null,
            "es"
        ]);
        assert_eq!(extract_translated_text(&payload), "Hello\nWorld");
    }
}
