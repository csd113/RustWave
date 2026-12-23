//! The same PCM format and quantisation are used for files and in-memory payloads.

use super::configuration::SAMPLE_RATE;
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use std::{
    io::{Cursor, Read, Seek, Write},
    path::Path,
};

const SPEC: WavSpec = WavSpec {
    channels: 1,
    sample_rate: SAMPLE_RATE,
    bits_per_sample: 16,
    sample_format: SampleFormat::Int,
};

/// Write normalised f64 samples (range −1.0 … 1.0) to a 16-bit mono PCM WAV.
///
/// # Errors
///
/// Returns an error if the output file cannot be created, a sample cannot be
/// written, or the WAV writer cannot be finalized.
pub fn write(path: &Path, samples: &[f64]) -> Result<(), String> {
    write_iter(path, samples.iter().copied(), samples.len())
}

// Hound stores the RIFF chunk size (36 header bytes plus sample data) as a u32.
// Reject impossible lengths before creating or truncating an output file.
fn wav_size(count: usize) -> Result<usize, String> {
    let size = count
        .checked_mul(2)
        .and_then(|n| n.checked_add(44))
        .ok_or("signal exceeds WAV size limit")?;
    u32::try_from(size - 8).map_err(|_| "signal exceeds WAV size limit")?;
    Ok(size)
}

pub(super) fn write_iter(
    path: &Path,
    samples: impl Iterator<Item = f64>,
    count: usize,
) -> Result<(), String> {
    wav_size(count)?;
    let writer = WavWriter::create(path, SPEC).map_err(|e| e.to_string())?;
    write_samples(writer, samples)
}

/// Write normalised f64 samples to an in-memory 16-bit mono PCM WAV.
///
/// # Errors
///
/// Returns an error if a sample cannot be written or the WAV writer cannot be
/// finalized.
pub fn write_to_bytes(samples: &[f64]) -> Result<Vec<u8>, String> {
    write_iter_to_bytes(samples.iter().copied(), samples.len())
}

pub(super) fn write_iter_to_bytes(
    samples: impl Iterator<Item = f64>,
    count: usize,
) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(wav_size(count)?)
        .map_err(|e| e.to_string())?;
    let writer = WavWriter::new(Cursor::new(&mut bytes), SPEC).map_err(|e| e.to_string())?;
    write_samples(writer, samples)?;
    Ok(bytes)
}

fn write_samples(
    mut writer: WavWriter<impl Write + Seek>,
    samples: impl Iterator<Item = f64>,
) -> Result<(), String> {
    for s in samples {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "16-bit PCM deliberately truncates toward zero after clamping to the i16 range"
        )]
        let v = (s.clamp(-1.0, 1.0) * 32_767.0) as i16;
        writer.write_sample(v).map_err(|e| e.to_string())?;
    }

    writer.finalize().map_err(|e| e.to_string())
}

/// Read a 16-bit mono PCM WAV and return normalised f64 samples (range −1 … 1).
///
/// Stereo files are accepted; only the first (left) channel is used.
///
/// # Errors
///
/// Returns an error if the file cannot be opened, is not supported 16-bit
/// integer PCM, has zero channels, or contains invalid samples.
pub fn read(path: &Path) -> Result<Vec<f64>, String> {
    read_samples(WavReader::open(path).map_err(|e| e.to_string())?)
}

/// Read a 16-bit mono PCM WAV from memory and return normalised f64 samples.
///
/// # Errors
///
/// Returns an error if the data is not a readable WAV, is not supported 16-bit
/// integer PCM, has zero channels, or contains invalid samples.
pub fn read_from_bytes(data: &[u8]) -> Result<Vec<f64>, String> {
    read_samples(WavReader::new(Cursor::new(data)).map_err(|e| e.to_string())?)
}

fn read_samples(mut reader: WavReader<impl Read>) -> Result<Vec<f64>, String> {
    let spec = reader.spec();

    match (spec.bits_per_sample, spec.sample_format) {
        (16, SampleFormat::Int) => {
            let channels = usize::from(spec.channels);
            if channels == 0 {
                return Err("invalid WAV: 0 channels".into());
            }
            reader
                .samples::<i16>()
                .step_by(channels)
                .map(|s| {
                    s.map(|v| f64::from(v) / 32_768.0)
                        .map_err(|e| e.to_string())
                })
                .collect()
        }
        (bits, fmt) => Err(format!(
            "unsupported WAV format: {bits}-bit {fmt:?}  \
             (rustwave-cli expects 16-bit integer PCM)"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn silence_round_trip() -> Result<(), String> {
        let dir = crate::test_directory().map_err(|e| e.to_string())?;
        let path = dir.join("rustwave_wav_silence.wav");
        let original = vec![0.0_f64; 4_410];
        write(&path, &original)?;
        let recovered = read(&path)?;
        assert_eq!(original.len(), recovered.len());
        for v in recovered {
            assert!(v.abs() < 2.0 / 32_768.0, "expected silence, got {v}");
        }
        Ok(())
    }

    #[test]
    fn sine_round_trip() -> Result<(), String> {
        let dir = crate::test_directory().map_err(|e| e.to_string())?;
        let path = dir.join("rustwave_wav_sine.wav");
        let original: Vec<f64> = (0..44_100_i32)
            .map(|i| 0.5 * (TAU * 440.0 * f64::from(i) / 44_100.0).sin())
            .collect();
        write(&path, &original)?;
        let recovered = read(&path)?;
        assert_eq!(original.len(), recovered.len());
        for (a, b) in original.iter().zip(recovered.iter()) {
            assert!(
                (a - b).abs() < 5e-5,
                "quantisation error too large: {a} vs {b}"
            );
        }
        Ok(())
    }

    #[test]
    fn memory_round_trip() -> Result<(), String> {
        let original: Vec<f64> = (0..4_410_i32)
            .map(|i| 0.5 * (TAU * 440.0 * f64::from(i) / 44_100.0).sin())
            .collect();
        let bytes = write_to_bytes(&original)?;
        let recovered = read_from_bytes(&bytes)?;
        assert_eq!(original.len(), recovered.len());
        for (a, b) in original.iter().zip(recovered.iter()) {
            assert!((a - b).abs() < 5e-5, "quantisation error: {a} vs {b}");
        }
        Ok(())
    }
}
