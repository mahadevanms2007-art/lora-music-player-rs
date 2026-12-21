pub mod media_routes;
pub mod system_routes;
pub mod ytm_routes;

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rust_embed::RustEmbed;
use serde_json::json;
use tokio::net::TcpListener;
use tower_http::cors::{Any, CorsLayer};

use crate::state::AppState;

#[derive(RustEmbed)]
#[folder = "../ui/"]
struct UiAssets;

pub fn build_router(state: Arc<AppState>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any)
        .expose_headers([
            header::CONTENT_RANGE,
            header::CONTENT_LENGTH,
            header::ACCEPT_RANGES,
            header::CONTENT_TYPE,
        ]);

    Router::new()
        .route("/api/status", get(system_routes::api_status))
        .route("/_heartbeat", get(system_routes::heartbeat))
        .route("/api/ytm/home", get(ytm_routes::ytm_home))
        .route("/api/ytm/search", get(ytm_routes::ytm_search))
        .route("/api/ytm/artist_cover", get(ytm_routes::ytm_artist_cover))
        .route("/api/ytm/radio/{video_id}", get(ytm_routes::ytm_radio))
        .route("/api/ytm/album/{browse_id}", get(ytm_routes::ytm_album))
        .route(
            "/api/ytm/dashboard",
            get(ytm_routes::ytm_dashboard).post(ytm_routes::ytm_dashboard),
        )
        .route("/api/ytm/stream/{video_id}", get(media_routes::ytm_stream))
        .route(
            "/api/ytm/preload/{video_id}",
            get(media_routes::ytm_preload),
        )
        .route("/api/ytm/proxy/{video_id}", get(media_routes::ytm_proxy))
        .route("/api/lyrics", get(media_routes::api_lyrics))
        .route(
            "/api/sponsorblock/{video_id}",
            get(media_routes::api_sponsorblock),
        )
        .route("/api/translate", post(media_routes::api_translate))
        .route("/api/cover", get(media_routes::api_cover))
        .route("/api/download", post(media_routes::api_download))
        .route("/api/spotify/import", post(media_routes::api_spotify_import))
        .route("/downloads/{filename}", get(media_routes::serve_download))
        .route("/api/tools/status", get(system_routes::tools_status))
        .route(
            "/api/tools/install-ytdlp",
            post(system_routes::install_ytdlp),
        )
        .route(
            "/api/settings",
            get(system_routes::get_settings).post(system_routes::save_settings),
        )
        .route(
            "/api/state",
            get(system_routes::get_state).post(system_routes::save_state),
        )
        .route("/api/library/scan", post(system_routes::scan_library))
        .route("/api/local-file/{id}", get(media_routes::serve_local_file))
        .fallback(static_fallback)
        .layer(cors)
        .with_state(state)
}

pub async fn bind_listener(preferred_port: u16) -> Result<(TcpListener, u16)> {
    let preferred_addr = SocketAddr::from(([127, 0, 0, 1], preferred_port));
    match TcpListener::bind(preferred_addr).await {
        Ok(listener) => {
            let port = listener
                .local_addr()
                .context("Failed to inspect bound listener address")?
                .port();
            Ok((listener, port))
        }
        Err(err) if preferred_port != 0 => {
            tracing::warn!(
                port = preferred_port,
                error = %err,
                "Preferred local port unavailable; falling back to ephemeral port"
            );
            let fallback_addr = SocketAddr::from(([127, 0, 0, 1], 0));
            let listener = TcpListener::bind(fallback_addr)
                .await
                .context("Failed to bind fallback loopback port")?;
            let port = listener
                .local_addr()
                .context("Failed to inspect fallback listener address")?
                .port();
            Ok((listener, port))
        }
        Err(err) => Err(err).context("Failed to bind loopback HTTP listener"),
    }
}

pub async fn run_server(state: Arc<AppState>, listener: TcpListener) -> Result<()> {
    let port = listener
        .local_addr()
        .context("Failed to inspect listener local address")?
        .port();
    *state.backend_port.write().await = port;

    let app = build_router(state);
    axum::serve(listener, app)
        .await
        .context("Local API HTTP server terminated unexpectedly")
}

async fn static_fallback(uri: Uri) -> Response {
    let raw_path = uri.path();
    if raw_path == "/api" || raw_path.starts_with("/api/") || raw_path.starts_with("/downloads/") {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Not found" })),
        )
            .into_response();
    }

    let trimmed = raw_path.trim_start_matches('/');
    let asset_path = if trimmed.is_empty() {
        "index.html"
    } else {
        trimmed
    };

    if let Some(response) = embed_response(asset_path) {
        return response;
    }

    if !asset_path.contains('.') {
        if let Some(response) = embed_response("index.html") {
            return response;
        }
    }

    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "Not Found",
    )
        .into_response()
}

fn embed_response(path: &str) -> Option<Response> {
    let file = UiAssets::get(path)?;
    let mime = mime_guess::from_path(path)
        .first_or_octet_stream()
        .essence_str()
        .to_string();
    let cache_control = if path.ends_with(".html") || path.ends_with(".webmanifest") {
        "no-cache"
    } else {
        "public, max-age=3600"
    };

    let response = (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, cache_control.to_string()),
        ],
        file.data.into_owned(),
    )
        .into_response();

    Some(response)
}
