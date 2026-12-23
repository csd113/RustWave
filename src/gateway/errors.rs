//! API error type for `RustWave`.

#[derive(Debug)]
pub enum ApiError {
    BadRequest(String),
    EncodeFailed(String),
    DecodeFailed(String),
    BroadcasterUnavailable(String),
    QueueFull(String),
    Internal(String),
}

impl ApiError {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::BadRequest(_) => "BAD_REQUEST",
            Self::EncodeFailed(_) => "ENCODE_FAILED",
            Self::DecodeFailed(_) => "DECODE_FAILED",
            Self::BroadcasterUnavailable(_) => "BROADCASTER_UNAVAILABLE",
            Self::QueueFull(_) => "QUEUE_FULL",
            Self::Internal(_) => "INTERNAL_ERROR",
        }
    }
}
