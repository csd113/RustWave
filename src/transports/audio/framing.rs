//! Filename and payload lengths are little-endian. CRC-16/CCITT covers
//! the sync word through the final payload byte, excluding the preamble.

use super::configuration::{PREAMBLE_LEN, SYNC};
use std::path::Path;

/// The filename and payload recovered from a validated frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub filename: String,
    pub data: Vec<u8>,
}

/// Wrap `data` in a frame with the basename of `filename`.
///
/// # Errors
///
/// Returns an error for a missing basename, a name longer than `u16::MAX` bytes,
/// a payload longer than `u32::MAX` bytes, or a frame too large to allocate.
pub fn frame(data: &[u8], filename: &str) -> Result<Vec<u8>, String> {
    let filename = Path::new(filename)
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("filename must contain a final path component")?;
    let name_len = u16::try_from(filename.len())
        .map_err(|_| "filename exceeds maximum frame size (u16::MAX bytes)")?;
    let payload_len = u32::try_from(data.len())
        .map_err(|_| "payload exceeds maximum frame size (u32::MAX bytes)")?;

    let capacity = PREAMBLE_LEN + SYNC.len() + 2 + filename.len() + 4 + data.len() + 2;
    let mut out = Vec::new();
    out.try_reserve_exact(capacity).map_err(|e| e.to_string())?;
    out.resize(PREAMBLE_LEN, 0xAA);
    out.extend_from_slice(&SYNC);
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(filename.as_bytes());
    out.extend_from_slice(&payload_len.to_le_bytes());
    out.extend_from_slice(data);

    let (_, body) = out.split_at(PREAMBLE_LEN);
    out.extend_from_slice(&crc16(body).to_le_bytes());
    Ok(out)
}

/// Find and validate the first byte-aligned frame in `raw`.
///
/// # Errors
///
/// Returns an error if no sync word is found, fields are truncated, the
/// filename is invalid UTF-8 or the CRC does not match.
pub fn deframe(raw: &[u8]) -> Result<Decoded, String> {
    let sync = raw
        .windows(SYNC.len())
        .position(|w| w == SYNC)
        .ok_or("sync word not found")?;
    let (_, body) = raw.split_at(sync + SYNC.len());
    read_body(body.iter().copied())
}

fn field<const N: usize>(bytes: &mut impl Iterator<Item = u8>) -> Option<[u8; N]> {
    let mut result = [0; N];
    for byte in &mut result {
        *byte = bytes.next()?;
    }
    Some(result)
}

/// Both the bit-aligned decoder and byte-level API start here after sync.
/// Consume only the candidate frame, updating its CRC as each field is read.
pub(super) fn read_body(mut bytes: impl ExactSizeIterator<Item = u8>) -> Result<Decoded, String> {
    let mut computed = crc16(&SYNC);
    let mut body = bytes
        .by_ref()
        .inspect(|&byte| computed = crc_step(computed, byte));
    let name_len = usize::from(u16::from_le_bytes(
        field(&mut body).ok_or("frame too short: missing name_len")?,
    ));
    if body.len() < name_len {
        return Err("frame too short: missing filename".into());
    }
    let filename = String::from_utf8(body.by_ref().take(name_len).collect())
        .map_err(|_| "filename is not valid UTF-8")?;
    let length =
        u32::from_le_bytes(field(&mut body).ok_or("frame too short: missing payload_len")?);
    let length = usize::try_from(length).map_err(|_| "payload length out of range")?;
    if body
        .len()
        .checked_sub(2)
        .is_none_or(|available| available < length)
    {
        return Err("frame truncated: incomplete payload or CRC".into());
    }
    let data = body.take(length).collect();
    let stored = u16::from_le_bytes(field(&mut bytes).ok_or("frame too short: missing CRC")?);
    if stored != computed {
        return Err(format!(
            "CRC mismatch: stored {stored:#06x}, computed {computed:#06x}"
        ));
    }
    Ok(Decoded { filename, data })
}

/// CRC-16/CCITT lookup table for polynomial 0x1021.
const CRC16_TABLE: [u16; 256] = {
    let mut table = [0; 256];
    let mut slots = table.as_mut_slice();
    let mut i = 0u16;
    while let Some((slot, rest)) = slots.split_first_mut() {
        let mut crc = i << 8;
        let mut j = 0;
        while j < 8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
            j += 1;
        }
        *slot = crc;
        slots = rest;
        i += 1;
    }
    table
};

fn crc_step(crc: u16, byte: u8) -> u16 {
    let [high, _] = crc.to_be_bytes();
    #[expect(
        clippy::indexing_slicing,
        reason = "XOR of two u8 values always indexes the 256-entry CRC table"
    )]
    let entry = CRC16_TABLE[usize::from(high ^ byte)];
    (crc << 8) ^ entry
}

/// CRC-16/CCITT with initial value 0xFFFF and no reflection.
#[must_use]
pub fn crc16(data: &[u8]) -> u16 {
    data.iter().copied().fold(0xFFFF, crc_step)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rt(data: &[u8], name: &str) -> Result<Decoded, String> {
        deframe(&frame(data, name)?)
    }

    #[test]
    fn round_trip_empty_payload() -> Result<(), String> {
        let d = rt(&[], "empty.bin")?;
        assert_eq!(d.data, b"");
        assert_eq!(d.filename, "empty.bin");
        Ok(())
    }

    #[test]
    fn round_trip_ascii() -> Result<(), String> {
        let d = rt(b"Hello, AFSK!", "hello.txt")?;
        assert_eq!(d.data, b"Hello, AFSK!");
        assert_eq!(d.filename, "hello.txt");
        Ok(())
    }

    #[test]
    fn round_trip_binary() -> Result<(), String> {
        let data: Vec<u8> = (0u8..=255).collect();
        let d = rt(&data, "all_bytes.bin")?;
        assert_eq!(d.data, data);
        Ok(())
    }

    #[test]
    fn filename_preserved() -> Result<(), String> {
        let d = rt(b"data", "archive.tar.gz")?;
        assert_eq!(d.filename, "archive.tar.gz");
        Ok(())
    }

    #[test]
    fn long_filename_is_preserved() -> Result<(), String> {
        let filename = format!("{}.txt", "a".repeat(260));
        let d = rt(b"data", &filename)?;
        assert_eq!(d.filename, filename);
        Ok(())
    }

    #[test]
    fn deframe_ignores_leading_garbage() -> Result<(), String> {
        let mut framed = frame(b"test", "test.txt")?;
        framed.insert(0, 0xFF);
        framed.insert(0, 0x42);
        let d = deframe(&framed)?;
        assert_eq!(d.data, b"test");
        assert_eq!(d.filename, "test.txt");
        Ok(())
    }

    #[test]
    fn crc_detects_corruption() -> Result<(), String> {
        let mut framed = frame(b"integrity check", "check.txt")?;
        // Corrupt a payload byte (past preamble+sync+namelen+name+payloadlen)
        let corrupt_pos = PREAMBLE_LEN + 2 + 2 + "check.txt".len() + 4 + 2;
        *framed.get_mut(corrupt_pos).ok_or("missing payload byte")? ^= 0xFF;
        assert!(deframe(&framed).is_err());
        Ok(())
    }

    #[test]
    fn crc16_known_value() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }
}
