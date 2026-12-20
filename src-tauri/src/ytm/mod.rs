mod dashboard;
mod parser;
mod types;

use std::collections::{HashMap, HashSet};

use anyhow::{bail, Context};
use reqwest::header::{ACCEPT_LANGUAGE, CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT};
use serde_json::{json, Value};
use tokio::sync::RwLock;

pub use parser::safe_id;
pub use types::{
    AlbumResponse, DailyMix, DashboardRequest, DashboardResponse, FeaturedRelease, NewRelease,
    QuickPick, SeedTrack, Track,
};

const INNERTUBE_BASE: &str = "https://music.youtube.com/youtubei/v1";
const CLIENT_NAME: &str = "WEB_REMIX";
const CLIENT_ID_HEADER: &str = "67";
const CLIENT_VERSION: &str = "1.20250401.01.00";
const DESKTOP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36";

const PARAMS_SONGS: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA==";
const PARAMS_ALBUMS: &str = "EgWKAQIYAWoKEAkQBRAKEAMQBA==";
const PARAMS_ARTISTS: &str = "EgWKAQIgAWoKEAkQBRAKEAMQBA==";

pub struct YtmClient {
    http: reqwest::Client,
    artist_cover_cache: RwLock<HashMap<String, String>>,
}

impl YtmClient {
    pub fn new(http: reqwest::Client) -> Self {
        Self {
            http,
            artist_cover_cache: RwLock::new(HashMap::new()),
        }
    }

    fn normalize_country(country: &str) -> String {
        let cleaned: String = country
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .take(2)
            .collect();
        if cleaned.len() == 2 {
            cleaned.to_ascii_uppercase()
        } else {
            "ZZ".to_string()
        }
    }

    fn build_context(gl: &str) -> Value {
        let client_gl = if gl.is_empty() || gl.eq_ignore_ascii_case("ZZ") {
            "US"
        } else {
            gl
        };
        json!({
            "client": {
                "clientName": CLIENT_NAME,
                "clientVersion": CLIENT_VERSION,
                "hl": "en",
                "gl": client_gl,
            }
        })
    }

    async fn post_innertube(&self, endpoint: &str, body: Value) -> anyhow::Result<Value> {
        let url = format!("{INNERTUBE_BASE}/{endpoint}?prettyPrint=false");
        let resp = self
            .http
            .post(&url)
            .header(CONTENT_TYPE, "application/json")
            .header(ORIGIN, "https://music.youtube.com")
            .header(REFERER, "https://music.youtube.com/")
            .header("X-YouTube-Client-Name", CLIENT_ID_HEADER)
            .header("X-YouTube-Client-Version", CLIENT_VERSION)
            .header(USER_AGENT, DESKTOP_UA)
            .header(ACCEPT_LANGUAGE, "en-US,en;q=0.9")
            .json(&body)
            .send()
            .await
            .with_context(|| format!("InnerTube POST {endpoint} failed"))?;

        let status = resp.status();
        if !status.is_success() {
            bail!("InnerTube {endpoint} returned HTTP {status}");
        }
        resp.json::<Value>()
            .await
            .with_context(|| format!("InnerTube {endpoint} returned invalid JSON"))
    }

    async fn browse(&self, browse_id: &str, gl: &str, form_data: Option<Value>) -> anyhow::Result<Value> {
        let mut body = json!({
            "context": Self::build_context(gl),
            "browseId": browse_id,
        });
        if let (Some(fd), Some(obj)) = (form_data, body.as_object_mut()) {
            obj.insert("formData".to_string(), fd);
        }
        self.post_innertube("browse", body).await
    }

    async fn search_raw(&self, query: &str, params: &str) -> anyhow::Result<Value> {
        let body = json!({
            "context": Self::build_context("US"),
            "query": query,
            "params": params,
        });
        self.post_innertube("search", body).await
    }

    pub async fn home(&self, country: &str) -> anyhow::Result<Vec<Track>> {
        let norm_country = Self::normalize_country(country);
        let mut tracks = Vec::new();
        let mut seen = HashSet::new();
        let mut last_err: Option<anyhow::Error> = None;

        let charts_form = json!({ "selectedValues": [norm_country] });
        match self
            .browse("FEmusic_charts", &norm_country, Some(charts_form))
            .await
        {
            Ok(resp) => {
                for track in parser::extract_chart_songs(&resp, 30) {
                    if seen.insert(track.video_id.clone()) {
                        tracks.push(track);
                    }
                }
            }
            Err(err) => {
                tracing::debug!(error = %err, "YTM charts fetch failed; will fall back to home");
                last_err = Some(err);
            }
        }

        if tracks.len() < 12 {
            match self.browse("FEmusic_home", &norm_country, None).await {
                Ok(resp) => {
                    for track in parser::extract_songs(&resp, 30) {
                        if seen.insert(track.video_id.clone()) {
                            tracks.push(track);
                            if tracks.len() >= 30 {
                                break;
                            }
                        }
                    }
                }
                Err(err) => {
                    tracing::debug!(error = %err, "YTM home fetch failed");
                    if tracks.is_empty() {
                        last_err = Some(err);
                    }
                }
            }
        }

        if tracks.is_empty() {
            if let Ok(fallback) = self.search_songs("top hits", 25).await {
                for track in fallback {
                    if seen.insert(track.video_id.clone()) {
                        tracks.push(track);
                        if tracks.len() >= 30 {
                            break;
                        }
                    }
                }
            }
        }

        if tracks.is_empty() {
            if let Some(err) = last_err {
                return Err(err);
            }
        }

        tracks.truncate(30);
        Ok(tracks)
    }

    pub async fn search_songs(&self, query: &str, limit: usize) -> anyhow::Result<Vec<Track>> {
        let q = query.trim();
        if q.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let resp = self.search_raw(q, PARAMS_SONGS).await?;
        Ok(parser::extract_songs(&resp, limit))
    }

    pub async fn search_albums(&self, query: &str, limit: usize) -> anyhow::Result<Vec<NewRelease>> {
        let q = query.trim();
        if q.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let resp = self.search_raw(q, PARAMS_ALBUMS).await?;
        Ok(parser::extract_albums(&resp, q, limit))
    }

    pub async fn artist_cover(&self, name: &str) -> anyhow::Result<String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Ok(String::new());
        }
        let key = trimmed.to_ascii_lowercase();
        if let Some(cached) = self.artist_cover_cache.read().await.get(&key).cloned() {
            return Ok(cached);
        }

        let resp = self.search_raw(trimmed, PARAMS_ARTISTS).await?;
        let cover = parser::extract_artist_cover(&resp);
        self.artist_cover_cache
            .write()
            .await
            .insert(key, cover.clone());
        Ok(cover)
    }

    pub async fn radio(&self, video_id: &str, limit: usize) -> anyhow::Result<Vec<Track>> {
        let vid = parser::sanitize_id(video_id);
        if vid.is_empty() {
            bail!("Invalid videoId");
        }
        if limit == 0 {
            return Ok(Vec::new());
        }
        let body = json!({
            "context": Self::build_context("US"),
            "videoId": vid,
            "playlistId": format!("RDAMVM{vid}"),
            "isAudioOnly": true,
            "enablePersistentPlaylistPanel": true,
            "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
            "watchEndpointMusicSupportedConfigs": {
                "watchEndpointMusicConfig": {
                    "hasPersistentPlaylistPanel": true,
                    "musicVideoType": "MUSIC_VIDEO_TYPE_ATV"
                }
            }
        });
        let resp = self.post_innertube("next", body).await?;
        Ok(parser::extract_radio_songs(&resp, &vid, limit))
    }

    pub async fn album(&self, browse_id: &str) -> anyhow::Result<AlbumResponse> {
        let bid = parser::sanitize_id(browse_id);
        if bid.is_empty() {
            bail!("Invalid album id");
        }

        let resp = if bid.starts_with("OLAK") {
            let vl_id = format!("VL{bid}");
            match self.browse(&vl_id, "US", None).await {
                Ok(v) => {
                    let (_, tracks) = parser::parse_album_response(&v);
                    if !tracks.is_empty() {
                        v
                    } else {
                        self.browse(&bid, "US", None).await.unwrap_or(v)
                    }
                }
                Err(_) => self.browse(&bid, "US", None).await?,
            }
        } else {
            self.browse(&bid, "US", None).await?
        };

        let (title, tracks) = parser::parse_album_response(&resp);
        Ok(AlbumResponse {
            ok: true,
            title,
            tracks,
        })
    }

    pub(crate) async fn explore_new_releases(&self, limit: usize) -> anyhow::Result<Vec<NewRelease>> {
        let mut releases = Vec::new();
        let mut seen = HashSet::new();
        let mut last_err: Option<anyhow::Error> = None;

        match self.browse("FEmusic_explore", "US", None).await {
            Ok(resp) => {
                for rel in parser::extract_explore_new_releases(&resp, limit) {
                    if seen.insert(rel.browse_id.clone()) {
                        releases.push(rel);
                    }
                }
            }
            Err(err) => {
                tracing::debug!(error = %err, "YTM explore fetch failed");
                last_err = Some(err);
            }
        }

        if releases.len() < 6 {
            match self.browse("FEmusic_new_releases_albums", "US", None).await {
                Ok(resp) => {
                    for rel in parser::extract_albums(&resp, "", limit) {
                        if seen.insert(rel.browse_id.clone()) {
                            releases.push(rel);
                            if releases.len() >= limit {
                                break;
                            }
                        }
                    }
                }
                Err(err) => {
                    tracing::debug!(error = %err, "YTM new releases albums fetch failed");
                    if releases.is_empty() {
                        last_err = Some(err);
                    }
                }
            }
        }

        if releases.is_empty() {
            if let Some(err) = last_err {
                return Err(err);
            }
        }

        releases.truncate(limit);
        Ok(releases)
    }
}
