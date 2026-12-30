//! PNG decode to RGB8 with PIL `Image.open(path).convert('RGB')` semantics,
//! and L8 PNG encode for `mask.save(path)` / `im.convert('L').save(path)`.
//!
//! Decode semantics (verified against Pillow 12.3.0, see tests/ and README):
//! - colour type 0 (greyscale) 8-bit -> (g, g, g); 1/2/4-bit are expanded by
//!   bit replication (v * 255 / max), same as Pillow; tRNS stays ignored;
//! - colour type 2 (RGB) -> as stored, tRNS ignored;
//! - colour type 3 (palette) -> PLTE entry, tRNS ignored (Pillow's convert('RGB')
//!   ignores palette transparency);
//! - colour type 4 (grey+alpha) -> (g, g, g), alpha dropped;
//! - colour type 6 (RGBA) -> first three channels, alpha dropped (no premultiply);
//! - interlaced (Adam7) PNGs are de-interlaced by the png crate;
//! - 16-bit files are rejected with an error (only 8-bit samples are supported;
//!   the harness never writes 16-bit PNGs).

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

/// An RGB8 image: `data` is row-major, 3 bytes per pixel, `w * h * 3` bytes.
pub struct Rgb8 {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

impl Rgb8 {
    #[inline]
    pub fn px(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y as usize) * (self.w as usize) + (x as usize)) * 3;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }
}

/// Decode a PNG file to RGB8 the way `PIL.Image.open(path).convert('RGB')` does.
pub fn decode_rgb(path: &str) -> Result<Rgb8, String> {
    let file = File::open(path).map_err(|e| format!("cannot open PNG '{}': {}", path, e))?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    // EXPAND: palette -> RGB/RGBA, grayscale <8-bit -> 8-bit, tRNS -> alpha.
    // Dropping the alpha channel afterwards is exactly convert('RGB').
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("cannot read PNG header '{}': {}", path, e))?;
    let (out_color, out_depth) = reader.output_color_type();
    if out_depth != png::BitDepth::Eight {
        return Err(format!(
            "unsupported PNG '{}': bit depth {:?} (only 8-bit samples are supported)",
            path, out_depth
        ));
    }
    let buf_size = reader
        .output_buffer_size()
        .ok_or_else(|| format!("PNG '{}' is too large to decode", path))?;
    let mut buf = vec![0u8; buf_size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("cannot decode PNG '{}': {}", path, e))?;
    let w = info.width;
    let h = info.height;
    let stride = info.line_size;
    let npix = (w as usize)
        .checked_mul(h as usize)
        .ok_or_else(|| format!("PNG '{}' dimensions overflow", path))?;
    let mut data = Vec::with_capacity(npix * 3);
    match out_color {
        png::ColorType::Rgb => {
            if stride < (w as usize) * 3 {
                return Err(format!("PNG '{}': short RGB row stride", path));
            }
            for y in 0..h as usize {
                let row = &buf[y * stride..y * stride + (w as usize) * 3];
                data.extend_from_slice(row);
            }
        }
        png::ColorType::Rgba => {
            if stride < (w as usize) * 4 {
                return Err(format!("PNG '{}': short RGBA row stride", path));
            }
            for y in 0..h as usize {
                let row = &buf[y * stride..y * stride + (w as usize) * 4];
                for px in row.chunks_exact(4) {
                    data.extend_from_slice(&px[..3]);
                }
            }
        }
        png::ColorType::Grayscale => {
            if stride < w as usize {
                return Err(format!("PNG '{}': short greyscale row stride", path));
            }
            for y in 0..h as usize {
                let row = &buf[y * stride..y * stride + w as usize];
                for &g in row {
                    data.extend_from_slice(&[g, g, g]);
                }
            }
        }
        png::ColorType::GrayscaleAlpha => {
            if stride < (w as usize) * 2 {
                return Err(format!("PNG '{}': short grey+alpha row stride", path));
            }
            for y in 0..h as usize {
                let row = &buf[y * stride..y * stride + (w as usize) * 2];
                for px in row.chunks_exact(2) {
                    data.extend_from_slice(&[px[0], px[0], px[0]]);
                }
            }
        }
        png::ColorType::Indexed => {
            return Err(format!(
                "unsupported PNG '{}': indexed colour was not expanded",
                path
            ));
        }
    }
    Ok(Rgb8 { w, h, data })
}

/// Write an 8-bit greyscale ('L') PNG. Pixel values are stored verbatim
/// (`mask.save(path)` / `im.convert('L').save(path)` content); the PNG
/// encoding bytes themselves are not required to match Pillow's encoder.
pub fn save_l8(path: &str, w: u32, h: u32, pixels: &[u8]) -> Result<(), String> {
    if pixels.len() != (w as usize) * (h as usize) {
        return Err(format!(
            "save_l8: pixel buffer has {} bytes, expected {}",
            pixels.len(),
            (w as usize) * (h as usize)
        ));
    }
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create output directory '{}': {}", parent.display(), e))?;
        }
    }
    let file = File::create(path).map_err(|e| format!("cannot create PNG '{}': {}", path, e))?;
    let writer = BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, w, h);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = encoder
        .write_header()
        .map_err(|e| format!("cannot write PNG header '{}': {}", path, e))?;
    png_writer
        .write_image_data(pixels)
        .map_err(|e| format!("cannot write PNG data '{}': {}", path, e))?;
    png_writer
        .finish()
        .map_err(|e| format!("cannot finish PNG '{}': {}", path, e))?;
    Ok(())
}

/// Read an 8-bit greyscale PNG written by `save_l8` (used only by tests).
pub fn read_l8(path: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let file = File::open(path).map_err(|e| format!("cannot open PNG '{}': {}", path, e))?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::IDENTITY);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("cannot read PNG header '{}': {}", path, e))?;
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("cannot decode PNG '{}': {}", path, e))?;
    if info.color_type != png::ColorType::Grayscale || info.bit_depth != png::BitDepth::Eight {
        return Err(format!("'{}' is not an 8-bit greyscale PNG", path));
    }
    let stride = info.line_size;
    let w = info.width as usize;
    let h = info.height as usize;
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        out.extend_from_slice(&buf[y * stride..y * stride + w]);
    }
    Ok((info.width, info.height, out))
}
