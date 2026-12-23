//! JSON request and response types for the `RustWave` API.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ── /wave/* responses ──────────────────────────────────────────────────────

#[derive(Serialize)]
pub struct WaveStatusResponse {
    pub service: &'static str,
    pub codec: &'static str,
    pub version: &'static str,
}

// ── /broadcast/* responses ─────────────────────────────────────────────────

#[derive(Serialize)]
pub struct BroadcastStatusResponse {
    pub service: &'static str,
    pub broadcaster_connected: bool,
    pub channet_connected: bool,
    pub broadcaster_url: String,
    pub queue_depth: usize,
    pub queue_limit: usize,
}

#[derive(Serialize)]
pub struct TransmitResponse {
    pub status: &'static str,
    pub tx_id: Uuid,
    pub wav_bytes: usize,
}

#[derive(Serialize)]
pub struct ReceiveResponse {
    pub status: &'static str,
    pub queued_id: Uuid,
    pub decoded_bytes: usize,
}

/// Returned by GET /broadcast/incoming when the queue is empty.
#[derive(Serialize, Deserialize)]
pub struct QueueEmptyResponse {
    pub status: &'static str,
}

pub use crate::gateway::applications::ChanCommand;

/// Returned by POST /chan/request on success.
#[derive(Serialize)]
pub struct ChanRequestResponse {
    pub status: &'static str, // "transmitted"
    pub tx_id: uuid::Uuid,
    pub zip_bytes: usize,
}

// ── Error envelope ─────────────────────────────────────────────────────────

#[derive(Serialize)]
pub struct ErrorDetail {
    pub code: String,
    pub message: String,
    pub status: u16,
}

#[derive(Serialize)]
pub struct ErrorEnvelope {
    pub error: ErrorDetail,
}
