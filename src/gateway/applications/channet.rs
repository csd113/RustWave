//! The six commands accepted by the paired `ChanNet` service.

use super::{ApiError, client, reachable};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChanCommand {
    /// All boards + all active (non-archived) posts. Optional delta via `since`.
    FullExport { since: Option<u64> },
    /// All active posts on a single board. Optional delta via `since`.
    BoardExport { board: String, since: Option<u64> },
    /// All posts in a single thread. Optional delta via `since`.
    ThreadExport { thread_id: u64, since: Option<u64> },
    /// All archived threads + posts for a single board. Always a full export.
    ArchiveExport { board: String },
    /// Entire database — all boards, threads, archives, posts. Use for initial
    /// sync or recovery only; `RustChan` logs a warning when this is received.
    ForceRefresh,
    /// Post a new reply to an existing thread (the only write command).
    ReplyPush {
        board: String,
        thread_id: u64,
        author: String,
        content: String,
        timestamp: u64,
    },
}

pub async fn check_channet_reachable(channet_url: &str) -> bool {
    reachable(&format!("{channet_url}/chan/status")).await
}

/// POST a typed `ChanCommand` to `ChanNet`'s /chan/command endpoint.
/// Returns the raw ZIP bytes from the response body.
///
/// # Errors
///
/// Returns an error if `ChanNet` cannot be reached, returns a non-success HTTP
/// status, or its response body cannot be read.
pub async fn send_chan_command(
    channet_url: &str,
    command: &ChanCommand,
) -> Result<bytes::Bytes, ApiError> {
    let resp = client()?
        .post(format!("{channet_url}/chan/command"))
        .json(command)
        .send()
        .await
        .map_err(|e| {
            ApiError::BroadcasterUnavailable(format!("ChanNet unreachable at {channet_url}: {e}"))
        })?;

    if !resp.status().is_success() {
        return Err(ApiError::BroadcasterUnavailable(format!(
            "ChanNet /chan/command returned HTTP {}",
            resp.status()
        )));
    }

    resp.bytes()
        .await
        .map_err(|e| ApiError::Internal(format!("reading ChanNet response body: {e}")))
}
