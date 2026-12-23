//! Outbound clients for Broadcaster and the `RustChan` / `ChanNet` command API.

mod broadcaster;
mod channet;

use super::errors::ApiError;
pub(super) use broadcaster::post_wav;
pub use channet::{ChanCommand, check_channet_reachable, send_chan_command};

fn client() -> Result<reqwest::Client, ApiError> {
    reqwest::Client::builder()
        .build()
        .map_err(|e| ApiError::Internal(format!("HTTP client error: {e}")))
}

pub(super) async fn reachable(url: &str) -> bool {
    let Ok(client) = client() else {
        return false;
    };
    client
        .get(url)
        .timeout(std::time::Duration::from_secs(2))
        .send()
        .await
        .is_ok_and(|r| r.status().is_success())
}
