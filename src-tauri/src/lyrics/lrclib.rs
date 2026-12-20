use serde::Deserialize;

use super::is_synced_lrc;

const LRCLIB_GET_URL: &str = "https://lrclib.net/api/get";
const LRCLIB_SEARCH_URL: &str = "https://lrclib.net/api/search";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibItem {
    #[serde(default)]
    track_name: String,
    #[serde(default)]
    artist_name: String,
    #[serde(default)]
    album_name: String,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    plain_lyrics: Option<String>,
}

pub async fn fetch_lrclib(
    http: &reqwest::Client,
    title: &str,
    artist: &str,
    album: &str,
    duration_sec: Option<u64>,
) -> anyhow::Result<Option<(String, bool)>> {
    let title = title.trim();
    if title.is_empty() {
        return Ok(None);
    }
    let primary_artist = first_artist(artist);
    let album = album.trim();

    let mut fallback_plain: Option<String> = None;

    // 1. Direct lookup via /api/get
    let mut query: Vec<(&str, String)> = vec![("track_name", title.to_string())];
    if !primary_artist.is_empty() {
        query.push(("artist_name", primary_artist.to_string()));
    }
    if !album.is_empty() {
        query.push(("album_name", album.to_string()));
    }
    if let Some(dur) = duration_sec.filter(|&d| d > 0) {
        query.push(("duration", dur.to_string()));
    }

    if let Ok(resp) = http
        .get(LRCLIB_GET_URL)
        .query(&query)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(item) = resp.json::<LrclibItem>().await {
                if let Some((text, synced)) = extract_lyrics(&item) {
                    if synced {
                        return Ok(Some((text, true)));
                    }
                    fallback_plain = Some(text);
                }
            }
        }
    }

    // 2. Fallback search via /api/search
    let search_q = format!("{title} {primary_artist}").trim().to_string();
    let resp = http
        .get(LRCLIB_SEARCH_URL)
        .query(&[("q", search_q.as_str())])
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await?;

    if !resp.status().is_success() {
        return Ok(fallback_plain.map(|p| (p, false)));
    }

    let items: Vec<LrclibItem> = resp.json().await.unwrap_or_default();
    if let Some((best_text, best_synced)) =
        pick_best_candidate(&items, title, primary_artist, artist, album, duration_sec)
    {
        if best_synced {
            return Ok(Some((best_text, true)));
        }
        if fallback_plain.is_none() {
            fallback_plain = Some(best_text);
        }
    }

    Ok(fallback_plain.map(|p| (p, false)))
}

fn first_artist(artist: &str) -> &str {
    artist
        .split(',')
        .next()
        .map(str::trim)
        .unwrap_or_else(|| artist.trim())
}

fn extract_lyrics(item: &LrclibItem) -> Option<(String, bool)> {
    if let Some(synced) = item.synced_lyrics.as_deref().map(str::trim) {
        if !synced.is_empty() && is_synced_lrc(synced) {
            return Some((synced.to_string(), true));
        }
    }
    if let Some(plain) = item.plain_lyrics.as_deref().map(str::trim) {
        if !plain.is_empty() {
            return Some((plain.to_string(), false));
        }
    }
    None
}

fn normalize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = false;

    for ch in input.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_space = false;
        } else if !prev_space && !out.is_empty() {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn token_overlap_score(a: &str, b: &str) -> i32 {
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    let a_tokens: Vec<&str> = a.split_whitespace().collect();
    let b_tokens: Vec<&str> = b.split_whitespace().collect();
    if a_tokens.is_empty() || b_tokens.is_empty() {
        return 0;
    }
    let hits = a_tokens.iter().filter(|t| b_tokens.contains(t)).count();
    ((hits * 20) / a_tokens.len()) as i32
}

fn pick_best_candidate(
    items: &[LrclibItem],
    title: &str,
    primary_artist: &str,
    full_artist: &str,
    album: &str,
    duration_sec: Option<u64>,
) -> Option<(String, bool)> {
    let norm_title = normalize(title);
    let norm_primary_artist = normalize(primary_artist);
    let norm_full_artist = normalize(full_artist);
    let norm_album = normalize(album);

    let mut best: Option<(i32, String, bool)> = None;

    for item in items {
        let Some((text, synced)) = extract_lyrics(item) else {
            continue;
        };

        let cand_title = normalize(&item.track_name);
        let cand_artist = normalize(&item.artist_name);
        let cand_album = normalize(&item.album_name);

        let title_score = if !norm_title.is_empty() && cand_title == norm_title {
            40
        } else if !norm_title.is_empty()
            && (cand_title.contains(&norm_title) || norm_title.contains(&cand_title))
            && !cand_title.is_empty()
        {
            22
        } else {
            token_overlap_score(&norm_title, &cand_title)
        };

        // Require meaningful title relevance so unrelated songs are skipped.
        if title_score < 10 {
            continue;
        }

        let artist_score = if norm_primary_artist.is_empty() {
            0
        } else if cand_artist == norm_primary_artist || cand_artist == norm_full_artist {
            30
        } else if cand_artist.contains(&norm_primary_artist)
            || norm_full_artist.contains(&cand_artist) && !cand_artist.is_empty()
        {
            18
        } else {
            token_overlap_score(&norm_primary_artist, &cand_artist)
        };

        let duration_score = match (duration_sec.filter(|&d| d > 0), item.duration) {
            (Some(target), Some(cand_dur)) if cand_dur.is_finite() && cand_dur > 0.0 => {
                let diff = (cand_dur - target as f64).abs();
                if diff <= 2.0 {
                    30
                } else if diff <= 4.0 {
                    20
                } else if diff <= 10.0 {
                    5
                } else if diff > 20.0 {
                    -25
                } else {
                    0
                }
            }
            _ => 0,
        };

        let album_score = if !norm_album.is_empty() && cand_album == norm_album {
            10
        } else {
            0
        };

        let sync_score = if synced { 100 } else { 0 };
        let total = sync_score + title_score + artist_score + duration_score + album_score;

        let replace = match &best {
            None => true,
            Some((best_score, _, best_synced)) => {
                (synced && !best_synced) || (synced == *best_synced && total > *best_score)
            }
        };
        if replace {
            best = Some((total, text, synced));
        }
    }

    best.map(|(_, text, synced)| (text, synced))
}
