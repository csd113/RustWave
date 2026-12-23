//! Continuous-phase AFSK. The file and HTTP paths consume samples as they are generated.

use super::configuration::{
    AMPLITUDE, MARK_FREQ, SAMPLE_RATE, SPACE_FREQ, progress, sample_boundary,
};
use std::{f64::consts::TAU, iter::repeat_n};

const SILENCE: usize = (SAMPLE_RATE / 20) as usize; // 50 ms at each end

// A byte spans exactly 294 samples at 44,100 Hz and 1,200 baud.
pub(super) const fn sample_count(bytes: usize) -> Option<usize> {
    let Some(signal) = bytes.checked_mul(sample_boundary(8)) else {
        return None;
    };
    signal.checked_add(2 * SILENCE)
}

pub(super) fn samples(framed: &[u8], on_progress: &impl Fn(f32)) -> impl Iterator<Item = f64> {
    let mark = TAU * MARK_FREQ / f64::from(SAMPLE_RATE);
    let space = TAU * SPACE_FREQ / f64::from(SAMPLE_RATE);
    let bits = framed
        .iter()
        .flat_map(|byte| (0..8).rev().map(move |i| (byte >> i) & 1 == 1));
    let increments = bits.enumerate().flat_map(move |(index, bit)| {
        if index.is_multiple_of(64) {
            on_progress(progress(index, framed.len() * 8));
        }
        let width = sample_boundary(index + 1) - sample_boundary(index);
        repeat_n(if bit { mark } else { space }, width)
    });

    // Keep phase continuous across both symbol and byte boundaries.
    let mut phase = 0.0_f64;
    let signal = increments.map(move |increment| {
        let sample = AMPLITUDE * phase.sin();
        phase = (phase + increment) % TAU;
        sample
    });
    repeat_n(0.0, SILENCE)
        .chain(signal)
        .chain(repeat_n(0.0, SILENCE))
}

/// Encode `framed` bytes into PCM audio samples.
/// Calls `on_progress` with a value in 0.0..=1.0 as bits are processed.
pub fn encode_progress(framed: &[u8], on_progress: impl Fn(f32)) -> Vec<f64> {
    let mut output = Vec::with_capacity(sample_count(framed.len()).unwrap_or_default());
    output.extend(samples(framed, &on_progress));
    on_progress(1.0);
    output
}

/// Encode bytes without progress reporting.
#[must_use]
pub fn encode(framed: &[u8]) -> Vec<f64> {
    encode_progress(framed, |_| {})
}
