//! Clock-phase search and Goertzel detection for AFSK samples.

use super::{
    configuration::{
        BAUD_RATE, MARK_FREQ, SAMPLE_RATE, SPACE_FREQ, SYNC, progress, sample_boundary,
    },
    framing::{self, Decoded},
};
use std::f64::consts::TAU;

const SYNC_BITS: [bool; 16] = {
    let mut word = u16::from_be_bytes(SYNC);
    let mut bits = [false; 16];
    let mut slots = bits.as_mut_slice();
    while let Some((bit, remaining)) = slots.split_first_mut() {
        *bit = word & 0x8000 != 0;
        word <<= 1;
        slots = remaining;
    }
    bits
};

/// Decode PCM samples back to the original filename and payload bytes.
///
/// # Errors
///
/// Returns an error when no valid frame with a matching sync word and CRC can
/// be decoded from the provided samples.
pub fn decode_progress(samples: &[f64], on_progress: impl Fn(f32)) -> Result<Decoded, String> {
    let mut bits = Vec::with_capacity(samples.len() / (SAMPLE_RATE / BAUD_RATE) as usize);
    for offset in 0..sample_boundary(1) {
        bits.clear();
        let mut start = offset;
        for idx in 0usize.. {
            let end = offset + sample_boundary(idx + 1);
            let Some(window) = samples.get(start..end) else {
                break;
            };
            bits.push(
                goertzel(window, MARK_FREQ, SAMPLE_RATE)
                    > goertzel(window, SPACE_FREQ, SAMPLE_RATE),
            );
            if idx.is_multiple_of(32) {
                on_progress(progress(end, samples.len()));
            }
            start = end;
        }
        if let Some(decoded) = find_frame_in_bits(&bits) {
            on_progress(1.0);
            return Ok(decoded);
        }
    }

    Err("could not decode signal — sync word not found at any clock phase".into())
}

/// Convenience wrapper with no progress reporting.
///
/// # Errors
///
/// Returns an error when no valid frame with a matching sync word and CRC can
/// be decoded from the provided samples.
pub fn decode(samples: &[f64]) -> Result<Decoded, String> {
    decode_progress(samples, |_| {})
}

fn find_frame_in_bits(bits: &[bool]) -> Option<Decoded> {
    for (start, window) in bits.windows(SYNC_BITS.len()).enumerate() {
        if window == SYNC_BITS {
            let (_, body) = bits.split_at(start + SYNC_BITS.len());
            let (bytes, _) = body.as_chunks::<8>();
            if let Ok(decoded) = framing::read_body(bytes.iter().map(|bits| pack_byte(bits))) {
                return Some(decoded);
            }
        }
    }
    None
}

fn goertzel(samples: &[f64], freq: f64, sample_rate: u32) -> f64 {
    let w = TAU * freq / f64::from(sample_rate);
    let cos_w = w.cos();
    let sin_w = w.sin();
    let coeff = 2.0 * cos_w;
    let (mut s1, mut s2) = (0.0_f64, 0.0_f64);
    for &x in samples {
        let s0 = x + coeff.mul_add(s1, -s2);
        s2 = s1;
        s1 = s0;
    }
    let real = cos_w.mul_add(-s2, s1);
    let imag = sin_w * s2;
    real.mul_add(real, imag * imag)
}

fn pack_byte(bits: &[bool]) -> u8 {
    bits.iter()
        .enumerate()
        .fold(0, |byte, (i, &bit)| byte | (u8::from(bit) << (7 - i)))
}

/// Pack bits most-significant first, padding the last byte with zero bits.
#[must_use]
pub fn bits_to_bytes(bits: &[bool]) -> Vec<u8> {
    bits.chunks(8).map(pack_byte).collect()
}

#[cfg(test)]
mod tests {
    use super::super::encoder;
    use super::*;

    #[test]
    fn goertzel_discriminates_mark_vs_space() {
        let spb = (SAMPLE_RATE + BAUD_RATE / 2) / BAUD_RATE;
        let mark_samples: Vec<f64> = (0..spb)
            .map(|i| (TAU * MARK_FREQ * f64::from(i) / f64::from(SAMPLE_RATE)).sin())
            .collect();
        let space_samples: Vec<f64> = (0..spb)
            .map(|i| (TAU * SPACE_FREQ * f64::from(i) / f64::from(SAMPLE_RATE)).sin())
            .collect();

        assert!(
            goertzel(&mark_samples, MARK_FREQ, SAMPLE_RATE)
                > goertzel(&mark_samples, SPACE_FREQ, SAMPLE_RATE)
        );
        assert!(
            goertzel(&space_samples, SPACE_FREQ, SAMPLE_RATE)
                > goertzel(&space_samples, MARK_FREQ, SAMPLE_RATE)
        );
    }

    #[test]
    fn unaligned_sync_after_invalid_length() -> Result<(), String> {
        // A spurious sync declares an impossible payload before the real frame.
        let mut stream = vec![0x7e, 0x7e, 0, 0, 0xff, 0xff, 0xff, 0xff];
        stream.extend(framing::frame(b"ok", "file.bin")?);
        let mut bits = vec![true, false, false];
        bits.extend(
            stream
                .into_iter()
                .flat_map(|byte| (0..8).rev().map(move |i| (byte >> i) & 1 != 0)),
        );
        let decoded = find_frame_in_bits(&bits).ok_or("missed valid frame")?;
        assert_eq!(decoded.data, b"ok");
        Ok(())
    }

    #[test]
    fn full_round_trip_text() -> Result<(), String> {
        let payload = b"Hello, AFSK!";
        let framed = framing::frame(payload, "hello.txt")?;
        let samples = encoder::encode(&framed);
        let decoded = decode(&samples)?;
        assert_eq!(decoded.data, payload);
        assert_eq!(decoded.filename, "hello.txt");
        Ok(())
    }

    #[test]
    fn full_round_trip_all_bytes() -> Result<(), String> {
        let payload: Vec<u8> = (0u8..=255).collect();
        let framed = framing::frame(&payload, "all.bin")?;
        let samples = encoder::encode(&framed);
        let decoded = decode(&samples)?;
        assert_eq!(decoded.data, payload);
        assert_eq!(decoded.filename, "all.bin");
        Ok(())
    }

    #[test]
    fn full_round_trip_empty() -> Result<(), String> {
        let framed = framing::frame(&[], "empty.bin")?;
        let samples = encoder::encode(&framed);
        let decoded = decode(&samples)?;
        assert_eq!(decoded.data, b"");
        Ok(())
    }

    #[test]
    fn filename_with_dots_preserved() -> Result<(), String> {
        let payload = b"compressed archive";
        let framed = framing::frame(payload, "archive.tar.gz")?;
        let samples = encoder::encode(&framed);
        let decoded = decode(&samples)?;
        assert_eq!(decoded.filename, "archive.tar.gz");
        Ok(())
    }
}
