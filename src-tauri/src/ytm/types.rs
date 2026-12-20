use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub source: String,
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_sec: u64,
    pub cover_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NewRelease {
    pub id: String,
    pub browse_id: String,
    #[serde(rename = "type")]
    pub release_type: String,
    pub title: String,
    pub artist: String,
    pub year: String,
    pub cover_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeaturedRelease {
    pub id: String,
    pub browse_id: String,
    #[serde(rename = "type")]
    pub release_type: String,
    pub title: String,
    pub artist: String,
    pub year: String,
    pub cover_url: String,
    pub artist_avatar: String,
}

impl FeaturedRelease {
    pub fn from_release(release: &NewRelease, artist_avatar: String) -> Self {
        let avatar = if artist_avatar.is_empty() {
            release.cover_url.clone()
        } else {
            artist_avatar
        };
        Self {
            id: release.id.clone(),
            browse_id: release.browse_id.clone(),
            release_type: release.release_type.clone(),
            title: release.title.clone(),
            artist: release.artist.clone(),
            year: release.year.clone(),
            cover_url: release.cover_url.clone(),
            artist_avatar: avatar,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DailyMix {
    pub id: String,
    pub mix_number: String,
    pub title: String,
    pub subtitle: String,
    pub badge_color: String,
    pub cover_url: String,
    pub genre: String,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QuickPick {
    pub id: String,
    pub title: String,
    pub cover_url: String,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SeedTrack {
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub genre: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DashboardRequest {
    pub top_tracks: Vec<SeedTrack>,
    pub recent_tracks: Vec<SeedTrack>,
    pub top_artists: Vec<String>,
    pub top_genres: Vec<String>,
    pub recent_searches: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardResponse {
    pub ok: bool,
    pub top_genre_name: String,
    pub featured_release: Option<FeaturedRelease>,
    pub daily_mixes: Vec<DailyMix>,
    pub quick_picks: Vec<QuickPick>,
    pub recommended: Vec<Track>,
    pub related: Vec<Track>,
    pub genre_picks: Vec<Track>,
    pub new_releases: Vec<NewRelease>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumResponse {
    pub ok: bool,
    pub title: String,
    pub tracks: Vec<Track>,
}
