use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use anyhow::{bail, Context};
use regex::Regex;
use reqwest::header::{ACCEPT, ACCEPT_LANGUAGE, USER_AGENT};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::state::AppState;
use crate::ytm::Track;

const EMBED_BASE: &str = "https://open.spotify.com/embed";
const DESKTOP_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36";
const MATCH_CONCURRENCY: usize = 6;
const EMBED_TRACK_CAP: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifyRef {
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Clone)]
pub struct SpotifyRawTrack {
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub duration_sec: u64,
}

#[derive(Debug, Clone)]
pub struct SpotifyCollection {
    pub kind: String,
    pub id: String,
    pub name: String,
    pub cover_url: String,
    pub tracks: Vec<SpotifyRawTrack>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedTrack {
    pub id: String,
    pub source: String,
    pub video_id: String,
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_sec: u64,
    pub cover_url: String,
    pub matched: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedSpotifyPlaylist {
    pub id: String,
    pub spotify_id: String,
    pub kind: String,
    pub name: String,
    pub cover_url: String,
    pub source_url: String,
    pub total_count: usize,
    pub matched_count: usize,
    pub unmatched_count: usize,
    pub truncated: bool,
    pub tracks: Vec<ImportedTrack>,
}

fn spotify_url_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:https?://open\.spotify\.com/(?:intl-[a-z-]+/)?(?:embed/)?(playlist|album)/([A-Za-z0-9]{10,40})|spotify:(playlist|album):([A-Za-z0-9]{10,40}))",
        )
        .expect("valid spotify regex")
    })
}

fn next_data_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?s)<script[^>]*id=["']__NEXT_DATA__["'][^>]*>(.*?)</script>"#)
            .expect("valid __NEXT_DATA__ regex")
    })
}

pub fn parse_spotify_url(input: &str) -> Option<SpotifyRef> {
    let caps = spotify_url_regex().captures(input.trim())?;
    if let (Some(kind), Some(id)) = (caps.get(1), caps.get(2)) {
        return Some(SpotifyRef {
            kind: kind.as_str().to_ascii_lowercase(),
            id: id.as_str().to_string(),
        });
    }
    if let (Some(kind), Some(id)) = (caps.get(3), caps.get(4)) {
        return Some(SpotifyRef {
            kind: kind.as_str().to_ascii_lowercase(),
            id: id.as_str().to_string(),
        });
    }
    None
}

fn normalize_ws(raw: &str) -> String {
    raw.replace('\u{00a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn pick_largest_image(entity: &Value) -> String {
    let arrays = [
        entity.pointer("/visualIdentity/image"),
        entity.pointer("/coverArt/sources"),
    ];
    let mut best_url = String::new();
    let mut best_width = 0u64;

    for arr in arrays.into_iter().flatten().filter_map(Value::as_array) {
        for img in arr {
            let Some(url) = img.get("url").and_then(Value::as_str) else {
                continue;
            };
            if url.trim().is_empty() {
                continue;
            }
            let width = img
                .get("maxWidth")
                .or_else(|| img.get("width"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if best_url.is_empty() || width >= best_width {
                best_url = url.trim().to_string();
                best_width = width;
            }
        }
    }
    best_url
}

pub fn parse_embed_html(html: &str, kind: &str, id: &str) -> anyhow::Result<SpotifyCollection> {
    let caps = next_data_regex()
        .captures(html)
        .context("Spotify embed payload not found (playlist may be private or unavailable)")?;
    let raw_json = caps
        .get(1)
        .map(|m| m.as_str())
        .context("Empty Spotify embed payload")?;

    let root: Value =
        serde_json::from_str(raw_json).context("Invalid JSON in Spotify embed payload")?;
    let entity = root
        .pointer("/props/pageProps/state/data/entity")
        .context("Spotify playlist entity missing (playlist may be private or deleted)")?;

    let name = entity
        .get("name")
        .or_else(|| entity.get("title"))
        .and_then(Value::as_str)
        .map(normalize_ws)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Spotify {}", capitalize(kind)));

    let cover_url = pick_largest_image(entity);
    let track_list = entity
        .get("trackList")
        .and_then(Value::as_array)
        .map(|arr| arr.as_slice())
        .unwrap_or(&[]);

    let mut tracks = Vec::with_capacity(track_list.len());
    for item in track_list {
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .map(normalize_ws)
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let artist = item
            .get("subtitle")
            .and_then(Value::as_str)
            .map(normalize_ws)
            .unwrap_or_default();
        let uri = item
            .get("uri")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let duration_ms = item.get("duration").and_then(Value::as_u64).unwrap_or(0);
        let duration_sec = duration_ms / 1000;

        tracks.push(SpotifyRawTrack {
            uri,
            title,
            artist,
            duration_sec,
        });
    }

    if tracks.is_empty() {
        bail!("Spotify {kind} is private, unavailable, or contains no tracks");
    }

    Ok(SpotifyCollection {
        kind: kind.to_string(),
        id: id.to_string(),
        name,
        cover_url,
        tracks,
    })
}

fn capitalize(s: &str) -> &'static str {
    match s {
        "album" => "Album",
        _ => "Playlist",
    }
}

pub async fn fetch_spotify_collection(
    http: &reqwest::Client,
    spec: &SpotifyRef,
) -> anyhow::Result<SpotifyCollection> {
    let embed_url = format!("{EMBED_BASE}/{}/{}", spec.kind, spec.id);
    let resp = http
        .get(&embed_url)
        .header(USER_AGENT, DESKTOP_UA)
        .header(
            ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header(ACCEPT_LANGUAGE, "en-US,en;q=0.9")
        .send()
        .await
        .context("Failed to reach Spotify")?;

    let status = resp.status();
    if status.as_u16() == 404 {
        bail!("Spotify {} not found or set to private", spec.kind);
    }
    if !status.is_success() {
        bail!("Spotify returned HTTP {status}");
    }
    let html = resp
        .text()
        .await
        .context("Failed to read Spotify response body")?;
    parse_embed_html(&html, &spec.kind, &spec.id)
}

fn norm_cmp(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn score_candidate(raw: &SpotifyRawTrack, cand: &Track) -> i64 {
    let mut score = 0i64;
    let want_title = norm_cmp(&raw.title);
    let got_title = norm_cmp(&cand.title);
    if !want_title.is_empty() && got_title == want_title {
        score += 40;
    } else if !want_title.is_empty()
        && (got_title.contains(&want_title) || want_title.contains(&got_title))
    {
        score += 22;
    }

    let first_artist = raw
        .artist
        .split(',')
        .next()
        .map(norm_cmp)
        .unwrap_or_default();
    let got_artist = norm_cmp(&cand.artist);
    if !first_artist.is_empty() && got_artist.contains(&first_artist) {
        score += 30;
    }

    if raw.duration_sec > 0 && cand.duration_sec > 0 {
        let diff = raw.duration_sec.abs_diff(cand.duration_sec);
        if diff <= 3 {
            score += 20;
        } else if diff <= 8 {
            score += 10;
        } else if diff > 30 {
            score -= 15;
        }
    }

    score
}

pub async fn import_and_match_playlist(
    state: &Arc<AppState>,
    raw_url: &str,
) -> anyhow::Result<ImportedSpotifyPlaylist> {
    let spec = parse_spotify_url(raw_url)
        .context("Please provide a valid Spotify playlist or album link")?;
    let collection = fetch_spotify_collection(&state.http, &spec).await?;
    let total_count = collection.tracks.len();
    let truncated = collection.kind == "playlist" && total_count >= EMBED_TRACK_CAP;
    let playlist_cover = collection.cover_url.clone();

    let sem = Arc::new(Semaphore::new(MATCH_CONCURRENCY));
    let mut tasks = JoinSet::new();

    for (idx, raw) in collection.tracks.into_iter().enumerate() {
        let ytm = Arc::clone(&state.ytm);
        let permit_sem = Arc::clone(&sem);
        let fallback_cover = playlist_cover.clone();
        let fallback_album = collection.name.clone();
        tasks.spawn(async move {
            let _permit = permit_sem.acquire_owned().await.ok();
            let query = format!("{} {}", raw.title, raw.artist).trim().to_string();
            let best = match ytm.search_songs(&query, 3).await {
                Ok(cands) => cands
                    .into_iter()
                    .max_by_key(|c| score_candidate(&raw, c)),
                Err(_) => None,
            };

            let track = if let Some(hit) = best {
                ImportedTrack {
                    id: hit.id,
                    source: "ytm".to_string(),
                    video_id: hit.video_id,
                    uri: raw.uri,
                    title: if raw.title.is_empty() {
                        hit.title
                    } else {
                        raw.title
                    },
                    artist: if raw.artist.is_empty() {
                        hit.artist
                    } else {
                        raw.artist
                    },
                    album: if hit.album.is_empty() {
                        fallback_album
                    } else {
                        hit.album
                    },
                    duration_sec: if hit.duration_sec > 0 {
                        hit.duration_sec
                    } else {
                        raw.duration_sec
                    },
                    cover_url: if hit.cover_url.is_empty() {
                        fallback_cover
                    } else {
                        hit.cover_url
                    },
                    matched: true,
                }
            } else {
                let sp_key = raw
                    .uri
                    .rsplit(':')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("unknown");
                ImportedTrack {
                    id: format!("sp-track-{sp_key}"),
                    source: "spotify".to_string(),
                    video_id: String::new(),
                    uri: raw.uri,
                    title: raw.title,
                    artist: if raw.artist.is_empty() {
                        "Unknown Artist".to_string()
                    } else {
                        raw.artist
                    },
                    album: fallback_album,
                    duration_sec: raw.duration_sec,
                    cover_url: fallback_cover,
                    matched: false,
                }
            };
            (idx, track)
        });
    }

    let mut indexed = Vec::with_capacity(total_count);
    while let Some(res) = tasks.join_next().await {
        if let Ok(pair) = res {
            indexed.push(pair);
        }
    }
    indexed.sort_by_key(|(idx, _)| *idx);

    let mut seen_ids = HashSet::new();
    let mut tracks = Vec::with_capacity(indexed.len());
    let mut matched_count = 0usize;
    let mut unmatched_count = 0usize;

    for (_, track) in indexed {
        if !seen_ids.insert(track.id.clone()) {
            continue;
        }
        if track.matched {
            matched_count += 1;
        } else {
            unmatched_count += 1;
        }
        tracks.push(track);
    }

    let source_url = format!("https://open.spotify.com/{}/{}", collection.kind, collection.id);

    Ok(ImportedSpotifyPlaylist {
        id: format!("pl-sp-{}-{}", collection.kind, collection.id),
        spotify_id: collection.id,
        kind: collection.kind,
        name: collection.name,
        cover_url: collection.cover_url,
        source_url,
        total_count: tracks.len(),
        matched_count,
        unmatched_count,
        truncated,
        tracks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spotify_urls_and_uris() {
        assert_eq!(
            parse_spotify_url("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc123"),
            Some(SpotifyRef {
                kind: "playlist".into(),
                id: "37i9dQZF1DXcBWIGoYBM5M".into(),
            })
        );
        assert_eq!(
            parse_spotify_url("https://open.spotify.com/intl-ja/playlist/37i9dQZF1DXcBWIGoYBM5M/"),
            Some(SpotifyRef {
                kind: "playlist".into(),
                id: "37i9dQZF1DXcBWIGoYBM5M".into(),
            })
        );
        assert_eq!(
            parse_spotify_url("https://open.spotify.com/embed/album/4aawyAB9vmqN3uQ7FjRGTy"),
            Some(SpotifyRef {
                kind: "album".into(),
                id: "4aawyAB9vmqN3uQ7FjRGTy".into(),
            })
        );
        assert_eq!(
            parse_spotify_url("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"),
            Some(SpotifyRef {
                kind: "playlist".into(),
                id: "37i9dQZF1DXcBWIGoYBM5M".into(),
            })
        );
        assert_eq!(parse_spotify_url("https://example.com/playlist/1234567890"), None);
        assert_eq!(parse_spotify_url("not a link"), None);
    }

    #[test]
    fn parses_embed_next_data_payload() {
        let html = r#"<html><head><script id="__NEXT_DATA__" type="application/json">{
          "props":{"pageProps":{"state":{"data":{"entity":{
            "name":"Late Night Mix",
            "visualIdentity":{"image":[
              {"url":"https://image-cdn-ak.spotifycdn.com/small.jpg","maxWidth":64},
              {"url":"https://image-cdn-ak.spotifycdn.com/large.jpg","maxWidth":640}
            ]},
            "trackList":[
              {"uri":"spotify:track:abc123","title":"BIRDBRAIN","subtitle":"Jamie\u00a0Paige, OK Glass","duration":256687},
              {"uri":"spotify:track:def456","title":"Color Your Night","subtitle":"Lotus Juice","duration":227000}
            ]
          }}}}}
        }</script></head></html>"#;

        let col = parse_embed_html(html, "playlist", "37i9dQZF1DXcBWIGoYBM5M").unwrap();
        assert_eq!(col.name, "Late Night Mix");
        assert_eq!(col.cover_url, "https://image-cdn-ak.spotifycdn.com/large.jpg");
        assert_eq!(col.tracks.len(), 2);
        assert_eq!(col.tracks[0].title, "BIRDBRAIN");
        assert_eq!(col.tracks[0].artist, "Jamie Paige, OK Glass");
        assert_eq!(col.tracks[0].duration_sec, 256);
    }
}
