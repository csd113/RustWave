//! Bell 202-style AFSK, framing and WAV file operations.

pub mod configuration;
pub mod decoder;
pub mod encoder;
pub mod framing;
pub mod wav;

use std::{
    fs::File,
    io::Write as _,
    path::{Path, PathBuf},
};

pub use decoder::{bits_to_bytes, decode, decode_progress};
pub use encoder::{encode, encode_progress};
pub use framing::{Decoded, deframe, frame};
pub use wav::{read, read_from_bytes, write, write_to_bytes};

pub(crate) fn encoded_name(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    format!("{stem}_encoded.wav")
}

pub(crate) fn encode_wav(data: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let framed = frame(data, name)?;
    let count = encoder::sample_count(framed.len()).ok_or("signal exceeds WAV size limit")?;
    wav::write_iter_to_bytes(encoder::samples(&framed, &|_| {}), count)
}

pub(crate) fn decode_wav(data: &[u8]) -> Result<Decoded, String> {
    decode(&read_from_bytes(data)?)
}

/// Encode an input file into an AFSK WAV file at `output`.
///
/// # Errors
///
/// Returns an error if the input cannot be read, the input filename cannot be
/// represented in the frame, or the output WAV cannot be written.
pub fn encode_file(input: impl AsRef<Path>, output: impl AsRef<Path>) -> Result<(), String> {
    encode_file_progress(input.as_ref(), output.as_ref(), |_| {}).map(|_| ())
}

pub(crate) struct EncodedFile {
    pub bytes: usize,
    pub seconds: f64,
}

pub(crate) fn encode_file_progress(
    input: &Path,
    output: &Path,
    on_progress: impl Fn(f32),
) -> Result<EncodedFile, String> {
    let filename = input
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("cannot derive UTF-8 filename from '{}'", input.display()))?;
    let data =
        std::fs::read(input).map_err(|e| format!("cannot read '{}': {e}", input.display()))?;
    let framed = frame(&data, filename)?;
    let count = encoder::sample_count(framed.len()).ok_or("signal exceeds WAV size limit")?;
    let sample_count = u32::try_from(count).map_err(|_| "signal exceeds WAV size limit")?;
    wav::write_iter(output, encoder::samples(&framed, &on_progress), count)
        .map_err(|e| format!("cannot write '{}': {e}", output.display()))?;
    on_progress(1.0);
    Ok(EncodedFile {
        bytes: data.len(),
        seconds: f64::from(sample_count) / f64::from(configuration::SAMPLE_RATE),
    })
}

/// Decode an AFSK WAV and write the restored payload. Without an explicit
/// output path, only a new file beside the WAV may be created.
///
/// # Errors
///
/// Returns an error if the input WAV cannot be read, decoding fails, or the
/// restored output cannot be written safely.
pub fn decode_file(input: impl AsRef<Path>, output: Option<PathBuf>) -> Result<PathBuf, String> {
    decode_file_progress(input.as_ref(), output, None, |_| {}).map(|file| file.path)
}

pub(crate) struct RestoredFile {
    pub path: PathBuf,
    pub filename: String,
    pub bytes: usize,
}

pub(crate) fn decode_file_progress(
    input: &Path,
    output: Option<PathBuf>,
    directory: Option<&Path>,
    on_progress: impl Fn(f32),
) -> Result<RestoredFile, String> {
    let samples = read(input).map_err(|e| format!("cannot read '{}': {e}", input.display()))?;
    let Decoded { filename, data } =
        decode_progress(&samples, on_progress).map_err(|e| format!("decode failed: {e}"))?;
    let path = if let Some(output) = output {
        std::fs::write(&output, &data)
            .map_err(|e| format!("cannot write '{}': {e}", output.display()))?;
        output
    } else {
        validate_filename(&filename)?;
        let path = directory
            .or_else(|| input.parent())
            .unwrap_or_else(|| Path::new("."))
            .join(&filename);
        // Never follow a symlink or overwrite a local file chosen by the sender.
        let mut file = File::create_new(&path)
            .map_err(|e| format!("cannot create '{}': {e}", path.display()))?;
        if let Err(error) = file.write_all(&data) {
            drop(file);
            if let Err(cleanup) = std::fs::remove_file(&path) {
                return Err(format!(
                    "cannot write '{}': {error}, cleanup failed: {cleanup}",
                    path.display()
                ));
            }
            return Err(format!("cannot write '{}': {error}", path.display()));
        }
        path
    };
    Ok(RestoredFile {
        path,
        filename,
        bytes: data.len(),
    })
}

fn validate_filename(name: &str) -> Result<(), String> {
    // A valid CRC says nothing about the trustworthiness of an embedded path.
    if Path::new(name).file_name() != Some(name.as_ref())
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
    {
        return Err("invalid embedded filename".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_restore_requires_a_single_filename() {
        for name in ["", "..", "../other", "/other", "dir\\other", "C:other"] {
            assert!(validate_filename(name).is_err(), "{name:?}");
        }
        assert!(validate_filename("démo.tar.gz").is_ok());
    }

    #[test]
    fn streamed_wav_matches_buffered_encoding() -> Result<(), String> {
        let data: Vec<u8> = (0..=255).collect();
        let samples = encode(&frame(&data, "all.bin")?);
        let wav = encode_wav(&data, "all.bin")?;
        assert_eq!(wav, write_to_bytes(&samples)?);
        assert_eq!(decode_wav(&wav)?.data, data);
        Ok(())
    }
}
