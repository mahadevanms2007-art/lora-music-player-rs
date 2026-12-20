use serde::Deserialize;

use super::is_synced_lrc;

const NETEASE_SEARCH_URL: &str = "https://music.163.com/api/search/get";
const NETEASE_LYRIC_URL: &str = "https://music.163.com/api/song/lyric";
const NETEASE_REFERER: &str = "https://music.163.com/";

#[derive(Debug, Deserialize)]
struct SearchResponse {
    #[serde(default)]
    result: Option<SearchResult>,
}

#[derive(Debug, Deserialize)]
struct SearchResult {
    #[serde(default)]
    songs: Vec<SearchSong>,
}

#[derive(Debug, Deserialize)]
struct SearchSong {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    artists: Vec<ArtistRef>,
    #[serde(default)]
    ar: Vec<ArtistRef>,
}

#[derive(Debug, Deserialize)]
struct ArtistRef {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct LyricResponse {
    #[serde(default)]
    lrc: Option<LyricTrack>,
}

#[derive(Debug, Deserialize)]
struct LyricTrack {
    #[serde(default)]
    lyric: Option<String>,
}

pub async fn fetch_netease(
    http: &reqwest::Client,
    title: &str,
    artist: &str,
) -> anyhow::Result<Option<(String, bool)>> {
    let title = title.trim();
    if title.is_empty() {
        return Ok(None);
    }
    let primary_artist = artist
        .split(',')
        .next()
        .map(str::trim)
        .unwrap_or_else(|| artist.trim());

    let query = format!("{title} {primary_artist}").trim().to_string();

    let search_resp = http
        .get(NETEASE_SEARCH_URL)
        .query(&[("s", query.as_str()), ("type", "1"), ("limit", "5")])
        .header(reqwest::header::REFERER, NETEASE_REFERER)
        .header(reqwest::header::ORIGIN, "https://music.163.com")
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await?;

    if !search_resp.status().is_success() {
        return Ok(None);
    }

    let parsed: SearchResponse = search_resp.json().await?;
    let songs = match parsed.result {
        Some(r) => r.songs,
        None => return Ok(None),
    };
    if songs.is_empty() {
        return Ok(None);
    }

    let norm_title = normalize(title);
    let norm_artist = normalize(primary_artist);

    let mut ranked: Vec<(i32, u64)> = songs
        .iter()
        .enumerate()
        .filter_map(|(idx, song)| {
            let song_title = normalize(&song.name);
            let title_score = if !norm_title.is_empty() && song_title == norm_title {
                50
            } else if !norm_title.is_empty()
                && !song_title.is_empty()
                && (song_title.contains(&norm_title) || norm_title.contains(&song_title))
            {
                28
            } else {
                0
            };

            if title_score == 0 {
                return None;
            }

            let artist_names = if !song.artists.is_empty() {
                &song.artists
            } else {
                &song.ar
            };
            let artist_score = if norm_artist.is_empty() {
                0
            } else if artist_names.iter().any(|a| normalize(&a.name) == norm_artist) {
                35
            } else if artist_names.iter().any(|a| {
                let n = normalize(&a.name);
                !n.is_empty() && (n.contains(&norm_artist) || norm_artist.contains(&n))
            }) {
                18
            } else {
                0
            };

            // Slight preference for earlier NetEase search results on ties.
            let rank_bonus = (5_i32 - idx as i32).max(0);
            Some((title_score + artist_score + rank_bonus, song.id))
        })
        .collect();

    ranked.sort_by_key(|a| std::cmp::Reverse(a.0));

    let mut fallback_plain: Option<String> = None;

    for (_, song_id) in ranked.into_iter().take(2) {
        let id_str = song_id.to_string();
        let Ok(lyric_resp) = http
            .get(NETEASE_LYRIC_URL)
            .query(&[("id", id_str.as_str()), ("lv", "1"), ("tv", "1")])
            .header(reqwest::header::REFERER, NETEASE_REFERER)
            .header(reqwest::header::ORIGIN, "https://music.163.com")
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
        else {
            continue;
        };

        if !lyric_resp.status().is_success() {
            continue;
        }

        let Ok(lyric_data) = lyric_resp.json::<LyricResponse>().await else {
            continue;
        };

        let Some(text) = lyric_data
            .lrc
            .and_then(|l| l.lyric)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };

        // Keep lrc.lyric clean (translation is handled separately by the app).
        if is_synced_lrc(&text) {
            return Ok(Some((text, true)));
        }
        if fallback_plain.is_none() {
            fallback_plain = Some(text);
        }
    }

    Ok(fallback_plain.map(|p| (p, false)))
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
