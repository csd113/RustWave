//! Forward an encoded file as the multipart field expected by Broadcaster.

use super::{ApiError, client};
use crate::gateway::Payload;
use tracing::debug;
use uuid::Uuid;

pub(in crate::gateway) async fn post_wav(
    broadcaster_url: &str,
    wav: Payload,
    tx_id: Uuid,
) -> Result<(), ApiError> {
    let part = reqwest::multipart::Part::stream(wav.bytes)
        .file_name(wav.filename)
        .mime_str("audio/wav")
        .map_err(|e| ApiError::Internal(format!("mime error: {e}")))?;
    let form = reqwest::multipart::Form::new().part("file", part);

    let resp = client()?
        .post(broadcaster_url)
        .multipart(form)
        .send()
        .await
        .map_err(|e| {
            ApiError::BroadcasterUnavailable(format!(
                "could not reach Broadcaster at {broadcaster_url}: {e}"
            ))
        })?;

    if !resp.status().is_success() {
        return Err(ApiError::BroadcasterUnavailable(format!(
            "Broadcaster returned HTTP {} for tx_id {tx_id}",
            resp.status()
        )));
    }

    debug!(%tx_id, "Broadcaster accepted WAV");
    Ok(())
}
