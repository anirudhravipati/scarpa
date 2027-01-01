//! QR rendering for the pairing URL: terminal ASCII (Dense1x2 half-blocks) and SVG.

use qrcode::render::svg;
use qrcode::render::unicode::Dense1x2;
use qrcode::{EcLevel, QrCode};

use crate::error::RelayError;

fn make_qr(text: &str) -> Result<QrCode, RelayError> {
    // Medium error correction keeps the URL scannable on a phone at arm's length.
    QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M)
        .map_err(|e| RelayError::Tls(format!("cannot encode QR for {text:?}: {e}")))
}

/// Terminal QR: dark modules drawn as █ half-blocks (light background terminals).
pub fn render_ascii(text: &str) -> Result<String, RelayError> {
    let code = make_qr(text)?;
    let image = code
        .render::<Dense1x2>()
        .dark_color(Dense1x2::Light)
        .light_color(Dense1x2::Dark)
        .quiet_zone(true)
        .build();
    Ok(image)
}

/// SVG QR (240×240 minimum, 4-module quiet zone) for saving/sharing on screen.
pub fn render_svg(text: &str) -> Result<String, RelayError> {
    let code = make_qr(text)?;
    let image = code
        .render::<svg::Color>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build();
    Ok(image)
}
