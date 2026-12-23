//! Handlers for the /broadcast/* channel network endpoints.
//! Exposed in both `serve` mode and `gui` mode.

use axum::{
    Json,
    extract::{Multipart, State},
    http::{StatusCode, header},
    response::{IntoResponse as _, Response},
};
use tracing::{debug, info};
use uuid::Uuid;

use super::{
    errors::ApiError,
    extract_file_field,
    models::{BroadcastStatusResponse, QueueEmptyResponse, ReceiveResponse, TransmitResponse},
    state::{AppState, QueuedFile},
};
use crate::gateway::{applications, channels};
pub use channels::forward_to_broadcaster;

pub async fn broadcast_status(State(state): State<AppState>) -> Json<BroadcastStatusResponse> {
    let queue_depth = state.queue_depth().await;
    let broadcaster_connected = applications::reachable(&state.broadcaster_url).await;
    let channet_connected = applications::check_channet_reachable(&state.channet_url).await;

    info!(
        queue_depth,
        broadcaster_connected,
        channet_connected,
        broadcaster_url = %state.broadcaster_url,
        channet_url = %state.channet_url,
        "GET /broadcast/status"
    );

    Json(BroadcastStatusResponse {
        service: "rustwave",
        broadcaster_connected,
        channet_connected,
        broadcaster_url: state.broadcaster_url,
        queue_depth,
        queue_limit: state.max_queue_depth,
    })
}

/// Accept a file, encode it as a WAV payload, and forward it to the broadcaster.
///
/// # Errors
///
/// Returns an error if the multipart upload is invalid, encoding fails, the
/// blocking task fails, or the broadcaster rejects the generated WAV.
pub async fn broadcast_transmit(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<Json<TransmitResponse>, ApiError> {
    let file = extract_file_field(&mut multipart).await?;

    info!(filename = %file.filename, input_bytes = file.bytes.len(), "POST /broadcast/transmit received file");

    let (tx_id, wav_size) = channels::transmit(&state.broadcaster_url, file).await?;

    Ok(Json(TransmitResponse {
        status: "ok",
        tx_id,
        wav_bytes: wav_size,
    }))
}

/// Decode an uploaded WAV and queue the restored payload for `ChanNet`.
///
/// # Errors
///
/// Returns an error if the multipart upload is invalid, WAV decoding fails, the
/// blocking task fails, or the incoming queue is full.
pub async fn broadcast_receive(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<Json<ReceiveResponse>, ApiError> {
    let wav = extract_file_field(&mut multipart).await?;

    info!(
        wav_bytes = wav.bytes.len(),
        "POST /broadcast/receive decoding WAV"
    );

    let decoded = channels::decode(wav.bytes).await?;
    let decoded_size = decoded.bytes.len();
    let queued_id = Uuid::new_v4();

    info!(
        %queued_id,
        original_filename = %decoded.filename,
        decoded_bytes = decoded_size,
        "POST /broadcast/receive queuing decoded file"
    );

    state
        .try_enqueue(QueuedFile {
            queued_id,
            bytes: decoded.bytes,
        })
        .await
        .map_err(|file| {
            ApiError::QueueFull(format!(
                "incoming queue full at {} entries; queued_id {} dropped",
                state.max_queue_depth, file.queued_id
            ))
        })?;

    Ok(Json(ReceiveResponse {
        status: "ok",
        queued_id,
        decoded_bytes: decoded_size,
    }))
}

// ── GET /broadcast/incoming ────────────────────────────────────────────────

pub async fn broadcast_incoming(State(state): State<AppState>) -> Response {
    if let Some(file) = state.dequeue().await {
        info!(queued_id = %file.queued_id, bytes = file.bytes.len(),
            "GET /broadcast/incoming dequeuing file");
        (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/octet-stream"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"snapshot.zip\"",
                ),
            ],
            file.bytes,
        )
            .into_response()
    } else {
        debug!("GET /broadcast/incoming queue is empty");
        (StatusCode::OK, Json(QueueEmptyResponse { status: "empty" })).into_response()
    }
}
