//! Application gateway. Only the channel adapter selects an audio transport.

pub mod api;
pub mod applications;
mod channels;
pub mod errors;
pub mod state;

/// Named bytes exchanged between HTTP handlers, application clients and channels.
struct Payload {
    filename: String,
    bytes: bytes::Bytes,
}
