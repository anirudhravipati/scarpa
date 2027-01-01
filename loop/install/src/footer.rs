//! Fixed self-extracting setup footer (`SCARPA-SETUP/1`).
//!
//! The footer is the last [`FOOTER_SIZE`] bytes of the installer executable;
//! the compressed payload archive sits immediately before it. Layout
//! (little-endian):
//!
//! | offset | size | field |
//! | --- | --- | --- |
//! | 0 | 16 | magic `SCARPA-SETUP/1\0\0` |
//! | 16 | 4 | footer format version (`1`) |
//! | 20 | 4 | payload compression id (`0` none, `1` deflate, `2` zstd) |
//! | 24 | 4 | payload archive format (`1` = `SCARPA-AR/1`) |
//! | 28 | 4 | target id length (`1..=32`) |
//! | 32 | 4 | product version length (`1..=32`) |
//! | 36 | 4 | payload entry (file) count (`>= 1`) |
//! | 40 | 8 | compressed payload size |
//! | 48 | 8 | uncompressed archive size |
//! | 56 | 32 | SHA-256 of the compressed payload bytes |
//! | 88 | 32 | SHA-256 of the uncompressed archive bytes |
//! | 120 | 32 | target id UTF-8, zero padded |
//! | 152 | 32 | product version UTF-8, zero padded |
//! | 184 | 72 | reserved, must be zero |

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::archive::{MAX_ARCHIVE_BYTES, MAX_ARCHIVE_ENTRIES, MAX_EXTRACTED_BYTES};
use crate::compress::Compression;
use crate::error::{InstallError, InstallResult};
use crate::semver::SemVer;
use crate::target::is_supported_target;
use crate::util::hex_encode;

pub const MAGIC: &[u8; 16] = b"SCARPA-SETUP/1\0\0";
pub const FOOTER_SIZE: usize = 256;
pub const FORMAT_VERSION: u32 = 1;
pub const ARCHIVE_FORMAT_VERSION: u32 = 1;
/// Compressed payload bound (matches the updater's extracted-bytes cap with a
/// little headroom for incompressible data).
pub const MAX_COMPRESSED_BYTES: u64 = MAX_EXTRACTED_BYTES + 4 * 1024 * 1024;
pub const MAX_UNCOMPRESSED_BYTES: u64 = MAX_ARCHIVE_BYTES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Footer {
    pub target: String,
    pub version: String,
    pub compression: Compression,
    pub entry_count: u32,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub payload_sha256: [u8; 32],
    pub archive_sha256: [u8; 32],
}

fn put_u32(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

fn put_u64(buf: &mut [u8], off: usize, v: u64) {
    buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
}

fn get_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn get_u64(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
        buf[off + 4],
        buf[off + 5],
        buf[off + 6],
        buf[off + 7],
    ])
}

fn encode_fixed_str(buf: &mut [u8], off: usize, text: &str, what: &str) -> InstallResult<()> {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return Err(InstallError::setup(
            "setup footer",
            format!("{what} length {} is outside 1..=32", bytes.len()),
        ));
    }
    buf[off..off + bytes.len()].copy_from_slice(bytes);
    Ok(())
}

fn decode_fixed_str(
    buf: &[u8],
    off: usize,
    len: u32,
    what: &str,
) -> InstallResult<String> {
    let len = len as usize;
    if len == 0 || len > 32 {
        return Err(InstallError::setup(
            "setup footer",
            format!("{what} length {len} is outside 1..=32"),
        ));
    }
    if buf[off + len..off + 32].iter().any(|&b| b != 0) {
        return Err(InstallError::setup(
            "setup footer",
            format!("{what} has non-zero bytes after its length"),
        ));
    }
    let text = std::str::from_utf8(&buf[off..off + len])
        .map_err(|_| InstallError::setup("setup footer", format!("{what} is not UTF-8")))?;
    Ok(text.to_string())
}

impl Footer {
    /// Serialize and validate the footer.
    pub fn encode(&self) -> InstallResult<[u8; FOOTER_SIZE]> {
        self.validate()?;
        let mut buf = [0u8; FOOTER_SIZE];
        buf[0..16].copy_from_slice(MAGIC);
        put_u32(&mut buf, 16, FORMAT_VERSION);
        put_u32(&mut buf, 20, self.compression.id());
        put_u32(&mut buf, 24, ARCHIVE_FORMAT_VERSION);
        put_u32(&mut buf, 28, self.target.len() as u32);
        put_u32(&mut buf, 32, self.version.len() as u32);
        put_u32(&mut buf, 36, self.entry_count);
        put_u64(&mut buf, 40, self.compressed_size);
        put_u64(&mut buf, 48, self.uncompressed_size);
        buf[56..88].copy_from_slice(&self.payload_sha256);
        buf[88..120].copy_from_slice(&self.archive_sha256);
        encode_fixed_str(&mut buf, 120, &self.target, "target id")?;
        encode_fixed_str(&mut buf, 152, &self.version, "product version")?;
        Ok(buf)
    }

    /// Validate all footer fields (shared by encode/decode).
    pub fn validate(&self) -> InstallResult<()> {
        if !is_supported_target(&self.target) {
            return Err(InstallError::setup(
                "setup footer",
                format!("unsupported target id {:?}", self.target),
            ));
        }
        if self.target.len() > 32 {
            return Err(InstallError::setup(
                "setup footer",
                format!("target id length {} exceeds 32", self.target.len()),
            ));
        }
        SemVer::parse(&self.version).map_err(|reason| {
            InstallError::setup(
                "setup footer",
                format!("invalid product version {:?}: {reason}", self.version),
            )
        })?;
        if self.version.len() > 32 {
            return Err(InstallError::setup(
                "setup footer",
                format!("product version length {} exceeds 32", self.version.len()),
            ));
        }
        if self.entry_count == 0 || self.entry_count as usize > MAX_ARCHIVE_ENTRIES {
            return Err(InstallError::setup(
                "setup footer",
                format!(
                    "entry count {} is outside 1..={MAX_ARCHIVE_ENTRIES}",
                    self.entry_count
                ),
            ));
        }
        if self.compressed_size == 0 || self.compressed_size > MAX_COMPRESSED_BYTES {
            return Err(InstallError::setup(
                "setup footer",
                format!(
                    "compressed payload size {} is outside 1..={MAX_COMPRESSED_BYTES}",
                    self.compressed_size
                ),
            ));
        }
        if self.uncompressed_size == 0 || self.uncompressed_size > MAX_UNCOMPRESSED_BYTES {
            return Err(InstallError::setup(
                "setup footer",
                format!(
                    "uncompressed payload size {} is outside 1..={MAX_UNCOMPRESSED_BYTES}",
                    self.uncompressed_size
                ),
            ));
        }
        Ok(())
    }

    /// Parse and strictly validate a 256-byte footer.
    pub fn decode(bytes: &[u8]) -> InstallResult<Footer> {
        if bytes.len() != FOOTER_SIZE {
            return Err(InstallError::setup(
                "setup footer",
                format!(
                    "footer must be {FOOTER_SIZE} bytes, got {}",
                    bytes.len()
                ),
            ));
        }
        if &bytes[0..16] != MAGIC {
            return Err(InstallError::setup(
                "setup footer",
                "magic is not SCARPA-SETUP/1 (not a Scarpa setup executable)",
            ));
        }
        let format_version = get_u32(bytes, 16);
        if format_version != FORMAT_VERSION {
            return Err(InstallError::setup(
                "setup footer",
                format!("unsupported footer format version {format_version}"),
            ));
        }
        let compression = Compression::from_id(get_u32(bytes, 20))?;
        let archive_format = get_u32(bytes, 24);
        if archive_format != ARCHIVE_FORMAT_VERSION {
            return Err(InstallError::setup(
                "setup footer",
                format!("unsupported payload archive format {archive_format}"),
            ));
        }
        let target_len = get_u32(bytes, 28);
        let version_len = get_u32(bytes, 32);
        let entry_count = get_u32(bytes, 36);
        let compressed_size = get_u64(bytes, 40);
        let uncompressed_size = get_u64(bytes, 48);
        let mut payload_sha256 = [0u8; 32];
        payload_sha256.copy_from_slice(&bytes[56..88]);
        let mut archive_sha256 = [0u8; 32];
        archive_sha256.copy_from_slice(&bytes[88..120]);
        let target = decode_fixed_str(bytes, 120, target_len, "target id")?;
        let version = decode_fixed_str(bytes, 152, version_len, "product version")?;
        if bytes[184..FOOTER_SIZE].iter().any(|&b| b != 0) {
            return Err(InstallError::setup(
                "setup footer",
                "reserved footer bytes must be zero",
            ));
        }
        let footer = Footer {
            target,
            version,
            compression,
            entry_count,
            compressed_size,
            uncompressed_size,
            payload_sha256,
            archive_sha256,
        };
        footer.validate()?;
        Ok(footer)
    }

    pub fn payload_sha256_hex(&self) -> String {
        hex_encode(&self.payload_sha256)
    }

    pub fn archive_sha256_hex(&self) -> String {
        hex_encode(&self.archive_sha256)
    }
}

/// Offset of the footer in a file of `file_len` bytes, and of the payload.
pub fn layout_offsets(file_len: u64, footer: &Footer) -> InstallResult<(u64, u64)> {
    if file_len < FOOTER_SIZE as u64 {
        return Err(InstallError::setup(
            "setup executable",
            format!("file length {file_len} is smaller than the {FOOTER_SIZE}-byte footer"),
        ));
    }
    let footer_offset = file_len - FOOTER_SIZE as u64;
    if footer.compressed_size > footer_offset {
        return Err(InstallError::setup(
            "setup executable",
            format!(
                "compressed payload size {} exceeds the {} bytes before the footer",
                footer.compressed_size, footer_offset
            ),
        ));
    }
    let payload_offset = footer_offset - footer.compressed_size;
    Ok((payload_offset, footer_offset))
}

/// Read the footer from the end of `file` and return `(footer, file_len)`.
pub fn read_footer_from_file(file: &mut File, path: &Path) -> InstallResult<(Footer, u64)> {
    let file_len = file
        .metadata()
        .map_err(|e| InstallError::io(path, &e))?
        .len();
    let subject = path.display().to_string();
    if file_len < FOOTER_SIZE as u64 {
        return Err(InstallError::setup(
            subject,
            "no appended Scarpa payload footer (this is the bare stub binary; build a setup \
             executable with the append helper or run the released Scarpa-Setup file)",
        ));
    }
    file.seek(SeekFrom::End(-(FOOTER_SIZE as i64)))
        .map_err(|e| InstallError::io(path, &e))?;
    let mut buf = [0u8; FOOTER_SIZE];
    file.read_exact(&mut buf).map_err(|e| InstallError::io(path, &e))?;
    match Footer::decode(&buf) {
        Ok(f) => Ok((f, file_len)),
        Err(InstallError::Setup { reason, .. }) => Err(InstallError::setup(subject, reason)),
        Err(other) => Err(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_footer() -> Footer {
        Footer {
            target: "windows-x64".to_string(),
            version: "0.1.0".to_string(),
            compression: Compression::Zstd,
            entry_count: 17,
            compressed_size: 1234,
            uncompressed_size: 4321,
            payload_sha256: [0xaa; 32],
            archive_sha256: [0xbb; 32],
        }
    }

    #[test]
    fn footer_roundtrips_and_has_expected_size() {
        let f = sample_footer();
        let bytes = f.encode().unwrap();
        assert_eq!(bytes.len(), FOOTER_SIZE);
        assert_eq!(&bytes[0..16], MAGIC);
        assert_eq!(Footer::decode(&bytes).unwrap(), f);
        assert_eq!(f.payload_sha256_hex(), "aa".repeat(32));
        assert_eq!(f.archive_sha256_hex(), "bb".repeat(32));
    }

    #[test]
    fn footer_is_deterministic() {
        let f = sample_footer();
        assert_eq!(f.encode().unwrap(), f.encode().unwrap());
        let mut g = f.clone();
        g.compression = Compression::Deflate;
        assert_ne!(f.encode().unwrap(), g.encode().unwrap());
    }

    #[test]
    fn decode_rejects_magic_truncation_and_tampered_fields() {
        let f = sample_footer();
        let good = f.encode().unwrap();
        // Wrong magic.
        let mut bad = good;
        bad[0] = b'X';
        assert!(matches!(Footer::decode(&bad), Err(InstallError::Setup { .. })));
        // Wrong length.
        assert!(Footer::decode(&good[..FOOTER_SIZE - 1]).is_err());
        // Non-zero reserved byte.
        let mut reserved = good;
        reserved[200] = 1;
        assert!(Footer::decode(&reserved).is_err());
        // Unsupported format version.
        let mut fmt = good;
        put_u32(&mut fmt, 16, 2);
        assert!(Footer::decode(&fmt).is_err());
        // Unsupported compression id.
        let mut comp = good;
        put_u32(&mut comp, 20, 99);
        assert!(Footer::decode(&comp).is_err());
        // Unsupported target id.
        let mut tgt = good;
        let bad_target = b"windows-arm64";
        tgt[120..152].fill(0);
        tgt[120..120 + bad_target.len()].copy_from_slice(bad_target);
        put_u32(&mut tgt, 28, bad_target.len() as u32);
        assert!(Footer::decode(&tgt).is_err());
        // Non-zero padding after target.
        let mut pad = good;
        pad[150] = 1;
        assert!(Footer::decode(&pad).is_err());
        // Invalid version.
        let mut ver = good;
        ver[152..184].fill(0);
        ver[152..157].copy_from_slice(b"v1.0!");
        put_u32(&mut ver, 32, 5);
        assert!(Footer::decode(&ver).is_err());
    }

    #[test]
    fn footer_validation_bounds_sizes_and_entries() {
        let mut f = sample_footer();
        f.entry_count = 0;
        assert!(f.encode().is_err());
        f.entry_count = MAX_ARCHIVE_ENTRIES as u32 + 1;
        assert!(f.encode().is_err());
        let mut f = sample_footer();
        f.compressed_size = 0;
        assert!(f.encode().is_err());
        f.compressed_size = MAX_COMPRESSED_BYTES + 1;
        assert!(f.encode().is_err());
        let mut f = sample_footer();
        f.uncompressed_size = MAX_UNCOMPRESSED_BYTES + 1;
        assert!(f.encode().is_err());
        let mut f = sample_footer();
        f.target = "windows-arm64".into();
        assert!(f.encode().is_err());
        let mut f = sample_footer();
        f.version = "not a version".into();
        assert!(f.encode().is_err());
    }

    #[test]
    fn layout_offsets_enforce_payload_bounds() {
        let f = sample_footer();
        let (payload, footer) = layout_offsets(2000 + FOOTER_SIZE as u64, &f).unwrap();
        assert_eq!(payload, 2000 - f.compressed_size);
        assert_eq!(footer, 2000);
        // File smaller than footer.
        assert!(layout_offsets(10, &f).is_err());
        // Compressed size claims more bytes than exist before the footer.
        assert!(layout_offsets(FOOTER_SIZE as u64 + 10, &f).is_err());
        // Exact fit is accepted (payload offset 0).
        assert_eq!(
            layout_offsets(f.compressed_size + FOOTER_SIZE as u64, &f).unwrap(),
            (0, f.compressed_size)
        );
    }
}
