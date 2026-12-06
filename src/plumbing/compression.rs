// [LAYER: PLUMBING]
//! Winner-take-all zlib compression primitives adapted from HEAV3NS-MICRO's CAS codec.
//! Pure, stateless compression/decompression with strict length and trailing-byte checks.

use std::io::{Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

pub const ENCODING_RAW: u8 = 0;
pub const ENCODING_ZLIB: u8 = 1;

/// Compresses `raw` using `Compression::fast()` and returns `(encoding, payload)`.
/// Uses winner-take-all selection: only returns `ENCODING_ZLIB` if compressed bytes
/// are strictly smaller than `raw.len()`.
pub fn compress_winner_take_all(raw: &[u8]) -> Result<(u8, Vec<u8>), String> {
    if raw.len() <= 16 {
        return Ok((ENCODING_RAW, raw.to_vec()));
    }
    let mut enc = ZlibEncoder::new(Vec::with_capacity(raw.len()), Compression::fast());
    enc.write_all(raw)
        .map_err(|e| format!("ZLIB_WRITE_FAILED: {e}"))?;
    let compressed = enc
        .finish()
        .map_err(|e| format!("ZLIB_FINALIZE_FAILED: {e}"))?;
    if compressed.len() < raw.len() {
        Ok((ENCODING_ZLIB, compressed))
    } else {
        Ok((ENCODING_RAW, raw.to_vec()))
    }
}

/// Decompresses `payload` according to `encoding`, verifying exact `expected_raw_len`
/// and zero trailing bytes.
pub fn decompress_checked(
    encoding: u8,
    expected_raw_len: usize,
    payload: &[u8],
) -> Result<Vec<u8>, String> {
    match encoding {
        ENCODING_RAW => {
            if payload.len() != expected_raw_len {
                return Err(format!(
                    "RAW_LENGTH_MISMATCH: expected {expected_raw_len}, got {}",
                    payload.len()
                ));
            }
            Ok(payload.to_vec())
        }
        ENCODING_ZLIB => {
            let mut decoder = ZlibDecoder::new(payload);
            let mut out = Vec::with_capacity(expected_raw_len);
            let mut buf = [0u8; 8192];
            loop {
                let n = decoder
                    .read(&mut buf)
                    .map_err(|e| format!("ZLIB_DECODE_FAILED: {e}"))?;
                if n == 0 {
                    break;
                }
                if out.len() + n > expected_raw_len {
                    return Err(
                        "ZLIB_LENGTH_EXCEEDED: decompressed bytes exceed expected_raw_len"
                            .to_string(),
                    );
                }
                out.extend_from_slice(&buf[..n]);
            }
            if out.len() != expected_raw_len {
                return Err(format!(
                    "ZLIB_TRUNCATED: decoded {} != expected {expected_raw_len}",
                    out.len()
                ));
            }
            if decoder.total_in() as usize != payload.len() {
                return Err(
                    "ZLIB_TRAILING_DATA: unexpected trailing bytes after zlib stream".to_string(),
                );
            }
            Ok(out)
        }
        other => Err(format!("UNSUPPORTED_ENCODING: {other}")),
    }
}
