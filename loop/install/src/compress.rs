//! Payload compression backends (none / deflate / zstd).
//!
//! The footer records the compression id of the appended payload. Both real
//! backends are pure-enough to keep the stub lean: `flate2` with its
//! `miniz_oxide` Rust backend and `zstd` with default features disabled. The
//! measured comparison lives in `docs/research/installer-build.md`; the
//! default for new setup packages is [`DEFAULT_COMPRESSION`].

use std::io::{Read, Write};

use crate::archive::MAX_ARCHIVE_BYTES;
use crate::error::{InstallError, InstallResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    None,
    Deflate,
    Zstd,
}

/// Compression used by `append_setup` when none is specified.
pub const DEFAULT_COMPRESSION: Compression = Compression::Zstd;

impl Compression {
    pub fn id(self) -> u32 {
        match self {
            Compression::None => 0,
            Compression::Deflate => 1,
            Compression::Zstd => 2,
        }
    }

    pub fn from_id(id: u32) -> InstallResult<Self> {
        match id {
            0 => Ok(Compression::None),
            1 => Ok(Compression::Deflate),
            2 => Ok(Compression::Zstd),
            other => Err(InstallError::setup(
                "setup footer",
                format!("unsupported payload compression id {other}"),
            )),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Compression::None => "none",
            Compression::Deflate => "deflate",
            Compression::Zstd => "zstd",
        }
    }

    pub fn parse(text: &str) -> InstallResult<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "none" | "raw" | "store" => Ok(Compression::None),
            "deflate" | "flate2" | "miniz" => Ok(Compression::Deflate),
            "zstd" => Ok(Compression::Zstd),
            other => Err(InstallError::Config(format!(
                "unknown compression {other:?} (expected none | deflate | zstd)"
            ))),
        }
    }
}

/// Compress `data` with `compression` (fast levels only; installers are speed
/// bound, not size bound).
pub fn compress(data: &[u8], compression: Compression) -> InstallResult<Vec<u8>> {
    match compression {
        Compression::None => Ok(data.to_vec()),
        Compression::Deflate => {
            let mut enc =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(1));
            enc.write_all(data).map_err(|e| {
                InstallError::setup("payload compression", format!("deflate failed: {e}"))
            })?;
            enc.finish().map_err(|e| {
                InstallError::setup("payload compression", format!("deflate finish failed: {e}"))
            })
        }
        Compression::Zstd => zstd::bulk::compress(data, 1).map_err(|e| {
            InstallError::setup("payload compression", format!("zstd failed: {e}"))
        }),
    }
}

/// Decompress `compressed` expecting exactly `expected_len` bytes, never
/// producing more than `expected_len` (or `MAX_ARCHIVE_BYTES`). The output is
/// fully materialised before any file is written.
pub fn decompress_bounded(
    compressed: &[u8],
    expected_len: u64,
    compression: Compression,
) -> InstallResult<Vec<u8>> {
    let subject = "setup payload";
    if expected_len == 0 {
        return Err(InstallError::setup(
            subject,
            "uncompressed payload size is zero",
        ));
    }
    if expected_len > MAX_ARCHIVE_BYTES {
        return Err(InstallError::limit(
            "uncompressed payload bytes",
            MAX_ARCHIVE_BYTES,
            expected_len,
        ));
    }
    let expected_usize = usize::try_from(expected_len)
        .map_err(|_| InstallError::setup(subject, "uncompressed payload size does not fit usize"))?;
    match compression {
        Compression::None => {
            if compressed.len() as u64 != expected_len {
                return Err(InstallError::SizeMismatch {
                    subject: subject.to_string(),
                    expected: expected_len,
                    got: compressed.len() as u64,
                });
            }
            Ok(compressed.to_vec())
        }
        Compression::Deflate => {
            let mut dec = flate2::read::DeflateDecoder::new(compressed);
            let mut out: Vec<u8> = Vec::new();
            out.try_reserve_exact(expected_usize.min(8 * 1024 * 1024))
                .map_err(|_| InstallError::setup(subject, "cannot allocate decompression buffer"))?;
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = dec.read(&mut buf).map_err(|e| {
                    InstallError::setup(subject, format!("deflate decompression failed: {e}"))
                })?;
                if n == 0 {
                    break;
                }
                if (out.len() as u64).saturating_add(n as u64) > expected_len {
                    return Err(InstallError::SizeMismatch {
                        subject: subject.to_string(),
                        expected: expected_len,
                        got: (out.len() as u64).saturating_add(n as u64),
                    });
                }
                out.extend_from_slice(&buf[..n]);
            }
            if out.len() as u64 != expected_len {
                return Err(InstallError::SizeMismatch {
                    subject: subject.to_string(),
                    expected: expected_len,
                    got: out.len() as u64,
                });
            }
            Ok(out)
        }
        Compression::Zstd => {
            let mut out = Vec::new();
            out.try_reserve_exact(expected_usize)
                .map_err(|_| InstallError::setup(subject, "cannot allocate decompression buffer"))?;
            out.resize(expected_usize, 0);
            let written = zstd::bulk::decompress_to_buffer(compressed, &mut out).map_err(|e| {
                InstallError::setup(subject, format!("zstd decompression failed: {e}"))
            })?;
            if written as u64 != expected_len {
                return Err(InstallError::SizeMismatch {
                    subject: subject.to_string(),
                    expected: expected_len,
                    got: written as u64,
                });
            }
            out.truncate(written);
            Ok(out)
        }
    }
}

/// Decompress and return `(bytes, elapsed)` using the same bounded path; used
/// by measurement tests and callers that want to record decompression speed.
pub fn decompress_timed(
    compressed: &[u8],
    expected_len: u64,
    compression: Compression,
) -> InstallResult<(Vec<u8>, std::time::Duration, f64)> {
    let started = std::time::Instant::now();
    let bytes = decompress_bounded(compressed, expected_len, compression)?;
    let elapsed = started.elapsed();
    let mbps = if elapsed.as_secs_f64() > 0.0 {
        (bytes.len() as f64 / (1024.0 * 1024.0)) / elapsed.as_secs_f64()
    } else {
        0.0
    };
    Ok((bytes, elapsed, mbps))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut data = Vec::new();
        for i in 0..20_000u32 {
            data.extend_from_slice(format!("scarpa sample line {i}\n").as_bytes());
        }
        data
    }

    #[test]
    fn roundtrips_every_compression_mode() {
        let data = sample();
        for c in [Compression::None, Compression::Deflate, Compression::Zstd] {
            assert_eq!(Compression::from_id(c.id()).unwrap(), c);
            assert_eq!(Compression::parse(c.name()).unwrap(), c);
            let compressed = compress(&data, c).unwrap();
            let out = decompress_bounded(&compressed, data.len() as u64, c).unwrap();
            assert_eq!(out, data, "{c:?}");
        }
    }

    #[test]
    fn compression_actually_shrinks_repetitive_data() {
        let data = sample();
        for c in [Compression::Deflate, Compression::Zstd] {
            let compressed = compress(&data, c).unwrap();
            assert!(
                compressed.len() < data.len() / 4,
                "{c:?} produced {} bytes from {}",
                compressed.len(),
                data.len()
            );
        }
    }

    #[test]
    fn decompression_throughput_floor_for_default_compression() {
        // Meaningful in release builds only; debug builds skip the benchmark so
        // `cargo test` stays fast. Run with:
        //   cargo test --release decompression_throughput_floor -- --nocapture
        if cfg!(debug_assertions) {
            eprintln!("decompression throughput floor test: skipped in debug build");
            return;
        }
        let mut data = Vec::with_capacity(24 * 1024 * 1024);
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        while data.len() < 24 * 1024 * 1024 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let block = format!(
                "scarpa-install-benchmark-block {:08x} {:08x} {:08x}\n",
                state as u32,
                (state >> 32) as u32,
                (state.rotate_left(17)) as u32
            );
            data.extend_from_slice(block.as_bytes());
        }
        let compressed = compress(&data, DEFAULT_COMPRESSION).unwrap();
        // Warm caches and verify correctness.
        let decoded = decompress_bounded(&compressed, data.len() as u64, DEFAULT_COMPRESSION).unwrap();
        assert_eq!(decoded.len(), data.len());
        drop(decoded);
        let mut best_mbps = 0.0f64;
        let mut best_elapsed = std::time::Duration::ZERO;
        for _ in 0..5 {
            let (decoded, elapsed, mbps) =
                decompress_timed(&compressed, data.len() as u64, DEFAULT_COMPRESSION).unwrap();
            assert_eq!(decoded.len(), data.len());
            if mbps > best_mbps {
                best_mbps = mbps;
                best_elapsed = elapsed;
            }
        }
        eprintln!(
            "{} decompression: {:.2} MiB in {:.2} ms = {:.1} MB/s (best of 5)",
            DEFAULT_COMPRESSION.name(),
            data.len() as f64 / (1024.0 * 1024.0),
            best_elapsed.as_secs_f64() * 1000.0,
            best_mbps
        );
        assert!(
            best_mbps >= 150.0,
            "default compression {} decompression {:.1} MB/s is below the 150 MB/s floor",
            DEFAULT_COMPRESSION.name(),
            best_mbps
        );
    }

    #[test]
    fn rejects_wrong_sizes_truncation_and_garbage() {
        let data = sample();
        for c in [Compression::Deflate, Compression::Zstd] {
            let compressed = compress(&data, c).unwrap();
            // Wrong expected length (too small) must be refused, not silently truncated.
            assert!(decompress_bounded(&compressed, data.len() as u64 - 1, c).is_err());
            // Wrong expected length (too large) must be refused.
            assert!(decompress_bounded(&compressed, data.len() as u64 + 1, c).is_err());
            // Truncated stream.
            let trunc = &compressed[..compressed.len() / 2];
            assert!(decompress_bounded(trunc, data.len() as u64, c).is_err());
            // Garbage bytes.
            assert!(decompress_bounded(b"not compressed at all", data.len() as u64, c).is_err());
        }
        assert!(decompress_bounded(b"abc", 4, Compression::None).is_err());
        assert!(decompress_bounded(b"", 0, Compression::None).is_err());
        assert!(Compression::from_id(99).is_err());
        assert!(Compression::parse("brotli").is_err());
    }
}
