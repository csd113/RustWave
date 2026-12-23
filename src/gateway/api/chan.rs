//! Proxy commands to `ChanNet` and relay its ZIP response via Broadcaster.

use axum::{Json, extract::State};
use tracing::info;

use super::{
    errors::ApiError,
    models::{ChanCommand, ChanRequestResponse},
    state::AppState,
};
pub use crate::gateway::applications::{check_channet_reachable, send_chan_command};
use crate::gateway::{Payload, channels};

/// Forward a typed `ChanCommand` to `ChanNet`, encode the ZIP response, and
/// transmit it through the configured broadcaster.
///
/// # Errors
///
/// Returns an error if `ChanNet` fails, WAV encoding fails, the blocking task
/// fails, or the broadcaster rejects the generated WAV.
pub async fn chan_request(
    State(state): State<AppState>,
    Json(command): Json<ChanCommand>,
) -> Result<Json<ChanRequestResponse>, ApiError> {
    info!(channet_url = %state.channet_url, "POST /chan/request");

    let zip_bytes = send_chan_command(&state.channet_url, &command).await?;
    let zip_len = zip_bytes.len();

    let (tx_id, _) = channels::transmit(
        &state.broadcaster_url,
        Payload {
            filename: "channet_payload.zip".to_owned(),
            bytes: zip_bytes,
        },
    )
    .await?;

    info!(%tx_id, zip_bytes = zip_len, "POST /chan/request transmitted successfully");

    Ok(Json(ChanRequestResponse {
        status: "transmitted",
        tx_id,
        zip_bytes: zip_len,
    }))
}
