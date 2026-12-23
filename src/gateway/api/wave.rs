//! Handlers for the /wave/* general-purpose codec endpoints.
//! Only registered in `serve` mode — NOT in GUI mode.

use super::{errors::ApiError, extract_file_field, models::WaveStatusResponse};
use crate::gateway::{Payload, channels};
use axum::{
    Json,
    extract::Multipart,
    http::{HeaderValue, header},
    response::{IntoResponse as _, Response},
};
use tracing::info;

pub async fn wave_status() -> Json<WaveStatusResponse> {
    info!("GET /wave/status");
    Json(WaveStatusResponse {
        service: "rustwave",
        codec: "afsk-1200",
        version: env!("CARGO_PKG_VERSION"),
    })
}

// ── POST /wave/encode ──────────────────────────────────────────────────────

/// Encode an uploaded file into an AFSK WAV response.
///
/// # Errors
///
/// Returns an error if the multipart upload is invalid, framing or encoding
/// fails, or the blocking task fails.
pub async fn wave_encode(mut multipart: Multipart) -> Result<Response, ApiError> {
    let file = extract_file_field(&mut multipart).await?;

    info!(filename = %file.filename, input_bytes = file.bytes.len(), "POST /wave/encode starting");

    let wav = channels::encode(file).await?;
    info!(output_filename = %wav.filename, wav_bytes = wav.bytes.len(), "POST /wave/encode complete");

    attachment("audio/wav", wav)
}

// ── POST /wave/decode ──────────────────────────────────────────────────────

/// Decode an uploaded AFSK WAV and return the restored payload.
///
/// # Errors
///
/// Returns an error if the multipart upload is invalid, WAV decoding fails, or
/// the blocking task fails.
pub async fn wave_decode(mut multipart: Multipart) -> Result<Response, ApiError> {
    let wav = extract_file_field(&mut multipart).await?;

    info!(wav_bytes = wav.bytes.len(), "POST /wave/decode starting");

    let result = channels::decode(wav.bytes).await?;

    info!(
        original_filename = %result.filename,
        decoded_bytes = result.bytes.len(),
        "POST /wave/decode complete"
    );

    attachment("application/octet-stream", result)
}

fn attachment(
    content_type: &'static str,
    Payload { filename, bytes }: Payload,
) -> Result<Response, ApiError> {
    if filename.is_empty()
        || filename.contains(['/', '\\', '"'])
        || filename.chars().any(char::is_control)
    {
        return Err(ApiError::BadRequest("invalid attachment filename".into()));
    }
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
        .map_err(|_| ApiError::BadRequest("invalid attachment filename".into()))?;
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        bytes,
    )
        .into_response())
}
