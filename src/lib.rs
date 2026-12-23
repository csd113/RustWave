//! Shared codec, application gateway and native interfaces for `RustWave`.

pub mod gateway;
pub mod interface;
pub mod storage;
pub mod transports;

// Keep existing callers working through the original library paths.
pub use gateway::api;
pub use interface::{gui, logging};
pub use transports::audio::{
    Decoded, bits_to_bytes, configuration as config, decode, decode_file, decode_progress, decoder,
    deframe, encode, encode_file, encode_progress, encoder, frame, framing as framer, read,
    read_from_bytes, wav, write, write_to_bytes,
};

#[cfg(test)]
fn test_directory() -> std::io::Result<impl std::ops::Deref<Target = std::path::PathBuf>> {
    let directory = std::env::temp_dir().join(format!("rustwave-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&directory)?;
    Ok(std::mem::DropGuard::new(directory, |path| {
        if let Err(error) = std::fs::remove_dir_all(path) {
            tracing::warn!(%error, "could not remove test directory");
        }
    }))
}
