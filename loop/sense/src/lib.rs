//! `scarpa-sense` — the deterministic paper-loop sensor.
//!
//! Three entry points, all producing `scarpa.sensed/1` drawings in integer micrometre
//! paper coordinates (origin bottom-left, +X right, +Y up, angles in signed millidegrees
//! CCW positive):
//!
//! * [`dxf`] — ASCII DXF reader (LINE, LWPOLYLINE with bulges, ARC, CIRCLE, ELLIPSE,
//!   SPLINE, TEXT, MTEXT, layers);
//! * [`synthetic`] — deterministic synthetic A4 test sheet renderer + ground truth;
//! * [`image`] — deterministic raster sensor (paper quad → homography → ink → skeleton →
//!   line/polyline fit → residual).
//!
//! No clocks, randomness (except the fixed-seed speckle of the synthetic generator),
//! locale, network or cloud calls exist in the product paths.

pub mod atomic;
pub mod dxf;
pub mod geom;
pub mod image;
pub mod schema;
pub mod synthetic;

use std::fmt;

/// Typed sensor failure. `Usage` maps to CLI exit code 2, every other variant to exit 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SenseError {
    Io(String),
    Dxf(String),
    Png(String),
    Image(String),
    Usage(String),
}

impl SenseError {
    pub fn exit_code(&self) -> i32 {
        match self {
            SenseError::Usage(_) => 2,
            _ => 1,
        }
    }
}

impl fmt::Display for SenseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SenseError::Io(m) => write!(f, "io: {m}"),
            SenseError::Dxf(m) => write!(f, "dxf: {m}"),
            SenseError::Png(m) => write!(f, "png: {m}"),
            SenseError::Image(m) => write!(f, "image: {m}"),
            SenseError::Usage(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for SenseError {}

pub fn dxf_err(msg: impl Into<String>) -> SenseError {
    SenseError::Dxf(msg.into())
}

pub fn png_err(msg: impl Into<String>) -> SenseError {
    SenseError::Png(msg.into())
}

pub fn image_err(msg: impl Into<String>) -> SenseError {
    SenseError::Image(msg.into())
}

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

/// Format integer micrometres as millimetres without trailing zeros (`420000` → `"420"`).
pub fn fmt_um_as_mm(um: i64) -> String {
    if um % 1000 == 0 {
        format!("{}", um / 1000)
    } else {
        let s = format!("{:.3}", um as f64 / 1000.0);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Format a millimetre value without trailing zeros (`297.0` → `"297"`).
pub fn fmt_mm_f64(mm: f64) -> String {
    let s = format!("{:.3}", mm);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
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
    fn millimetre_formatting() {
        assert_eq!(fmt_um_as_mm(420_000), "420");
        assert_eq!(fmt_um_as_mm(297_500), "297.5");
        assert_eq!(fmt_mm_f64(297.0), "297");
        assert_eq!(fmt_mm_f64(210.25), "210.25");
    }
}
