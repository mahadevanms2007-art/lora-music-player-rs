use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::state::AppState;
use crate::ytm::DashboardRequest;

#[derive(Debug, Deserialize, Default)]
pub struct SearchQuery {
    #[serde(default)]
    pub q: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct ArtistCoverQuery {
    #[serde(default)]
    pub name: String,
}

pub async fn ytm_home(State(state): State<Arc<AppState>>) -> Response {
    let country = state.settings.read().await.country.clone();
    match state.ytm.home(&country).await {
        Ok(tracks) => (StatusCode::OK, Json(json!({ "ok": true, "tracks": tracks }))).into_response(),
        Err(err) => {
            tracing::warn!(error = %err, "Failed to load YouTube Music home");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err.to_string(), "tracks": [] })),
            )
                .into_response()
        }
    }
}

pub async fn ytm_search(
    State(state): State<Arc<AppState>>,
    Query(query): Query<SearchQuery>,
) -> Response {
    let q = query.q.trim();
    if q.is_empty() {
        return (StatusCode::OK, Json(json!({ "ok": true, "tracks": [] }))).into_response();
    }

    match state.ytm.search_songs(q, 25).await {
        Ok(tracks) => (StatusCode::OK, Json(json!({ "ok": true, "tracks": tracks }))).into_response(),
        Err(err) => {
            tracing::warn!(query = %q, error = %err, "YouTube Music search failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err.to_string(), "tracks": [] })),
            )
                .into_response()
        }
    }
}

pub async fn ytm_artist_cover(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ArtistCoverQuery>,
) -> Response {
    let name = query.name.trim();
    if name.is_empty() {
        return (StatusCode::OK, Json(json!({ "ok": true, "coverUrl": "" }))).into_response();
    }

    match state.ytm.artist_cover(name).await {
        Ok(cover_url) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "coverUrl": cover_url })),
        )
            .into_response(),
        Err(err) => {
            tracing::debug!(artist = %name, error = %err, "Artist cover lookup failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err.to_string(), "coverUrl": "" })),
            )
                .into_response()
        }
    }
}

pub async fn ytm_radio(
    State(state): State<Arc<AppState>>,
    Path(video_id): Path<String>,
) -> Response {
    let vid = crate::audio::sanitize_video_id(&video_id);
    if vid.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid videoId", "tracks": [] })),
        )
            .into_response();
    }

    match state.ytm.radio(&vid, 15).await {
        Ok(tracks) => (StatusCode::OK, Json(json!({ "ok": true, "tracks": tracks }))).into_response(),
        Err(err) => {
            tracing::warn!(video_id = %vid, error = %err, "YouTube Music radio lookup failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err.to_string(), "tracks": [] })),
            )
                .into_response()
        }
    }
}

pub async fn ytm_album(
    State(state): State<Arc<AppState>>,
    Path(browse_id): Path<String>,
) -> Response {
    let bid = crate::audio::sanitize_video_id(&browse_id);
    if bid.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid album id", "title": "", "tracks": [] })),
        )
            .into_response();
    }

    match state.ytm.album(&bid).await {
        Ok(album) => (StatusCode::OK, Json(album)).into_response(),
        Err(err) => {
            tracing::warn!(browse_id = %bid, error = %err, "YouTube Music album lookup failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err.to_string(), "title": "", "tracks": [] })),
            )
                .into_response()
        }
    }
}

pub async fn ytm_dashboard(State(state): State<Arc<AppState>>, body: Bytes) -> Response {
    let req: DashboardRequest = if body.is_empty() {
        DashboardRequest::default()
    } else {
        serde_json::from_slice(&body).unwrap_or_default()
    };

    match state.ytm.build_dashboard(&req).await {
        Ok(dashboard) => (StatusCode::OK, Json(dashboard)).into_response(),
        Err(err) => {
            tracing::warn!(error = %err, "Failed to build YouTube Music dashboard");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "ok": false,
                    "error": err.to_string(),
                    "topGenreName": "",
                    "featuredRelease": null,
                    "dailyMixes": [],
                    "quickPicks": [],
                    "recommended": [],
                    "related": [],
                    "genrePicks": [],
                    "newReleases": []
                })),
            )
                .into_response()
        }
    }
}
