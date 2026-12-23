//! `RustWave` HTTP API server.
//!
//! `full_router()` — /wave/* + /broadcast/* + /chan/* (serve subcommand)
//! `gui_router()`  — /broadcast/* + /chan/*            (gui subcommand)

pub mod broadcast;
pub mod chan;
pub use super::{errors, state};
pub mod models;
mod response;
pub mod wave;

use super::Payload;
use axum::{Router, extract::Multipart, routing::get, routing::post};
use errors::ApiError;
use std::net::SocketAddr;
use tower_http::cors::CorsLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tracing::{info, warn};

use state::AppState;

const BODY_LIMIT: usize = 10 * 1024 * 1024; // 10 MB

pub fn full_router(state: AppState) -> Router {
    let wave_routes = Router::new()
        .route("/wave/status", get(wave::wave_status))
        .route("/wave/encode", post(wave::wave_encode))
        .route("/wave/decode", post(wave::wave_decode));

    router(state, wave_routes)
}

pub fn gui_router(state: AppState) -> Router {
    router(state, Router::new())
}

fn router(state: AppState, routes: Router<AppState>) -> Router {
    routes
        .merge(broadcast_routes())
        .merge(chan_routes())
        .layer(CorsLayer::permissive())
        .layer(RequestBodyLimitLayer::new(BODY_LIMIT))
        .with_state(state)
}

fn broadcast_routes() -> Router<AppState> {
    Router::new()
        .route("/broadcast/status", get(broadcast::broadcast_status))
        .route("/broadcast/transmit", post(broadcast::broadcast_transmit))
        .route("/broadcast/receive", post(broadcast::broadcast_receive))
        .route("/broadcast/incoming", get(broadcast::broadcast_incoming))
}

fn chan_routes() -> Router<AppState> {
    Router::new().route("/chan/request", post(chan::chan_request))
}

/// Bind and run the HTTP API server.
///
/// # Errors
///
/// Returns an error if the TCP listener cannot bind or the server exits with an
/// error.
pub async fn run_server(router: Router, bind_addr: SocketAddr) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    info!(addr = %listener.local_addr()?, "RustWave API server listening");
    axum::serve(listener, router).await
}

async fn extract_file_field(multipart: &mut Multipart) -> Result<Payload, ApiError> {
    let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::BadRequest(format!("multipart error: {e}")))?
    else {
        return Err(ApiError::BadRequest(
            "no file field found in multipart body".into(),
        ));
    };

    let filename = field.file_name().unwrap_or("upload").to_owned();
    let data = field
        .bytes()
        .await
        .map_err(|e| ApiError::BadRequest(format!("could not read field bytes: {e}")))?;

    if data.is_empty() {
        warn!(filename = %filename, "received empty file field");
        return Err(ApiError::BadRequest("file field is empty".into()));
    }

    Ok(Payload {
        filename,
        bytes: data,
    })
}

#[cfg(test)]
mod tests;
