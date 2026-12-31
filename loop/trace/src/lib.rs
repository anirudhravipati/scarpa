//! `scarpa-trace` — deterministic curve trace, fit, check and overlay sensor for the
//! Scarpa paper loop (`scarpa.trace/1`, results `scarpa.trace.result/1`).
//!
//! Given a reference raster image and a region of interest:
//!
//! * **`fit`** extracts ink pixels in the ROI, keeps those near a model seed, fits the
//!   requested curve model deterministically and returns the fitted parameters as a
//!   `drawing.*.create` command (integer µm, millidegrees) plus measured statistics and an
//!   overlay PNG.
//! * **`check`** takes an already-authored Scarpa curve (command args, command object or
//!   entity JSON) in paper coordinates and measures it against the same ink and overlay.
//!
//! There is no clock, randomness, network, OpenCV or Python in any product path. Same
//! input bytes + same build → byte-identical `result.json` and `overlay.png`.

pub mod atomic;
pub mod calib;
pub mod curve;
pub mod fitcore;
pub mod geom;
pub mod image;
pub mod ops;
pub mod overlay;
pub mod result;
pub mod spec;
pub mod stats;
pub mod synth;

use std::fmt;

/// Typed tool failure. `Usage` maps to exit code 2, everything else to exit code 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceError {
    /// Spec / caller error (bad schema, missing calibration, bad seed/entity, bad ROI…).
    Spec(String),
    /// Filesystem / image decoding failure.
    Io(String),
    /// Image decoding / format failure.
    Image(String),
    /// CLI usage error (exit code 2).
    Usage(String),
}

impl TraceError {
    pub fn exit_code(&self) -> i32 {
        match self {
            TraceError::Usage(_) => 2,
            _ => 1,
        }
    }
}

impl fmt::Display for TraceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TraceError::Spec(m) => write!(f, "{m}"),
            TraceError::Io(m) => write!(f, "io: {m}"),
            TraceError::Image(m) => write!(f, "image: {m}"),
            TraceError::Usage(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for TraceError {}

/// Lower-case hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn exit_codes_map_usage_to_2() {
        assert_eq!(TraceError::Usage("x".into()).exit_code(), 2);
        assert_eq!(TraceError::Spec("x".into()).exit_code(), 1);
        assert_eq!(TraceError::Io("x".into()).exit_code(), 1);
        assert_eq!(TraceError::Image("x".into()).exit_code(), 1);
    }
}
