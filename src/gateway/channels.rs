//! Bridge application payloads to the WAV channel. Keep codec work off the async runtime.

use super::{Payload, applications, errors::ApiError};
use crate::transports::audio;
use bytes::Bytes;
use std::path::Path;
use uuid::Uuid;

pub(super) async fn encode(file: Payload) -> Result<Payload, ApiError> {
    tokio::task::spawn_blocking(move || {
        let wav = audio::encode_wav(&file.bytes, &file.filename).map_err(ApiError::EncodeFailed)?;
        Ok(Payload {
            filename: audio::encoded_name(Path::new(&file.filename)),
            bytes: wav.into(),
        })
    })
    .await
    .map_err(|e| ApiError::Internal(format!("encoder task failed: {e}")))?
}

pub(super) async fn decode(bytes: Bytes) -> Result<Payload, ApiError> {
    tokio::task::spawn_blocking(move || {
        let file = audio::decode_wav(&bytes).map_err(ApiError::DecodeFailed)?;
        Ok(Payload {
            filename: file.filename,
            bytes: file.data.into(),
        })
    })
    .await
    .map_err(|e| ApiError::Internal(format!("decoder task failed: {e}")))?
}

pub(super) async fn transmit(
    broadcaster_url: &str,
    file: Payload,
) -> Result<(Uuid, usize), ApiError> {
    let wav = encode(file).await?;
    let size = wav.bytes.len();
    let tx_id = Uuid::new_v4();
    applications::post_wav(broadcaster_url, wav, tx_id).await?;
    Ok((tx_id, size))
}

/// Forward an encoded WAV payload to the configured broadcaster endpoint.
///
/// # Errors
///
/// Returns an error if the multipart request cannot be built, the broadcaster
/// cannot be reached, or it returns a non-success HTTP status.
pub async fn forward_to_broadcaster(
    broadcaster_url: &str,
    original_filename: &str,
    wav_bytes: Vec<u8>,
    tx_id: Uuid,
) -> Result<(), ApiError> {
    let wav = Payload {
        filename: audio::encoded_name(Path::new(original_filename)),
        bytes: wav_bytes.into(),
    };
    applications::post_wav(broadcaster_url, wav, tx_id).await
}
