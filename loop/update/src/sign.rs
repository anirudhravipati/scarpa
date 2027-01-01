//! Ed25519 key generation, signing and detached manifest signature verification.
//!
//! Public key resolution order: explicit argument (tests/API) -> runtime
//! `SCARPA_UPDATE_PUBKEY` -> build-time embedded `SCARPA_UPDATE_PUBKEY` (or the
//! repository default). The public key may be lowercase/uppercase hex (64 chars) or
//! base64 (32 bytes). Signatures are lowercase hex over the exact manifest bytes.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

use crate::error::{UpdateError, UpdateResult};

pub const KEY_SCHEMA: &str = "scarpa.update.key/1";
pub const PUBKEY_ENV: &str = "SCARPA_UPDATE_PUBKEY";
pub const MAX_KEY_FILE_BYTES: u64 = 4096;
pub const MAX_SIGN_INPUT_BYTES: u64 = 16 * 1024 * 1024;

/// Public key embedded at build time (build.rs reads `SCARPA_UPDATE_PUBKEY`, else the
/// committed project update public key).
pub const EMBEDDED_PUBKEY: &str = env!("SCARPA_UPDATE_PUBKEY_DEFAULT");

/// The committed Scarpa project update public key (real release key; private half in
/// the CI secret `SCARPA_UPDATE_SIGNING_KEY`).
pub const PROJECT_UPDATE_PUBKEY: &str = env!("SCARPA_UPDATE_PROJECT_PUBKEY");

/// True when `EMBEDDED_PUBKEY` is the committed project key (no build-time override).
pub const EMBEDDED_PUBKEY_IS_PROJECT_DEFAULT: bool =
    matches!(env!("SCARPA_UPDATE_PUBKEY_IS_DEFAULT").as_bytes(), b"1");

pub fn hex_encode(bytes: &[u8]) -> String {
    const LOWER: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(LOWER[(b >> 4) as usize] as char);
        out.push(LOWER[(b & 0x0f) as usize] as char);
    }
    out
}

/// Decode ASCII hex (either case) into `expected_len` bytes.
pub fn hex_decode_exact(text: &str, expected_len: usize, what: &str) -> UpdateResult<Vec<u8>> {
    if text.len() != expected_len * 2 {
        return Err(UpdateError::Signature {
            subject: what.to_string(),
            reason: format!(
                "expected {} hex characters ({} bytes), got {} characters",
                expected_len * 2,
                expected_len,
                text.len()
            ),
        });
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(expected_len);
    for pair in bytes.chunks(2) {
        let hi = hex_val(pair[0]).ok_or_else(|| UpdateError::Signature {
            subject: what.to_string(),
            reason: "not hexadecimal".to_string(),
        })?;
        let lo = hex_val(pair[1]).ok_or_else(|| UpdateError::Signature {
            subject: what.to_string(),
            reason: "not hexadecimal".to_string(),
        })?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Parse a 32-byte Ed25519 public key from hex or base64.
pub fn parse_public_key(text: &str, subject: &str) -> UpdateResult<[u8; 32]> {
    let raw = text.trim();
    if raw.is_empty() {
        return Err(UpdateError::signature(subject, "empty public key"));
    }
    // `0x` is a hex prefix only: a standard base64 key can legitimately start with
    // the characters "0x", so strip the prefix only for the hex branch.
    let hex_text = raw.strip_prefix("0x").unwrap_or(raw);
    let candidate: Vec<u8> = if hex_text.len() == 64 && hex_text.bytes().all(|c| c.is_ascii_hexdigit()) {
        hex_decode_exact(hex_text, 32, subject)?
    } else {
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(raw)
            .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(raw))
            .ok();
        match decoded {
            Some(b) => b,
            None => {
                return Err(UpdateError::signature(
                    subject,
                    "public key is neither 64-character hex nor base64",
                ))
            }
        }
    };
    if candidate.len() != 32 {
        return Err(UpdateError::signature(
            subject,
            format!("public key decodes to {} bytes, expected 32", candidate.len()),
        ));
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&candidate);
    // Canonical compressed Edwards encoding: the y coordinate (low 255 bits, little
    // endian) must be strictly below the field prime 2^255 - 19.
    let mut y = key;
    y[31] &= 0x7f;
    let mut prime = [0xffu8; 32];
    prime[0] = 0xed;
    prime[31] = 0x7f;
    let y_ge_p = {
        let mut ge = true;
        for i in (0..32).rev() {
            if y[i] != prime[i] {
                ge = y[i] > prime[i];
                break;
            }
        }
        ge
    };
    if y_ge_p {
        return Err(UpdateError::signature(
            subject,
            "invalid Ed25519 public key: non-canonical compressed point (y >= p)",
        ));
    }
    if let Err(e) = VerifyingKey::from_bytes(&key) {
        return Err(UpdateError::signature(
            subject,
            format!("invalid Ed25519 public key: {e}"),
        ));
    }
    Ok(key)
}

/// Resolve the verifying key: explicit -> `SCARPA_UPDATE_PUBKEY` env -> embedded.
pub fn resolve_verifying_key(
    explicit: Option<&str>,
    subject: &str,
) -> UpdateResult<VerifyingKey> {
    let text = if let Some(e) = explicit {
        e.to_string()
    } else if let Ok(env) = std::env::var(PUBKEY_ENV) {
        if env.trim().is_empty() {
            EMBEDDED_PUBKEY.to_string()
        } else {
            env
        }
    } else {
        EMBEDDED_PUBKEY.to_string()
    };
    let bytes = parse_public_key(&text, subject)?;
    VerifyingKey::from_bytes(&bytes)
        .map_err(|e| UpdateError::signature(subject, format!("invalid Ed25519 public key: {e}")))
}

/// Verify a detached lowercase-hex Ed25519 signature over the exact manifest bytes.
pub fn verify_signature(
    bytes: &[u8],
    sig_text: &str,
    explicit_pubkey: Option<&str>,
    subject: &str,
) -> UpdateResult<()> {
    let sig_trim = sig_text.trim();
    if sig_trim.len() != 128 {
        return Err(UpdateError::signature(
            subject,
            format!(
                "signature must be 128 lowercase hex characters, got {}",
                sig_trim.len()
            ),
        ));
    }
    if !sig_trim
        .bytes()
        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err(UpdateError::signature(
            subject,
            "signature is not lowercase hexadecimal",
        ));
    }
    let sig_bytes = hex_decode_exact(sig_trim, 64, subject)?;
    let mut arr = [0u8; 64];
    arr.copy_from_slice(&sig_bytes);
    let signature = Signature::from_bytes(&arr);
    let key = resolve_verifying_key(explicit_pubkey, subject)?;
    key.verify_strict(bytes, &signature)
        .map_err(|_| UpdateError::signature(subject, "Ed25519 verification failed (wrong key or tampered bytes)"))
}

/// Lowercase-hex Ed25519 signature over `bytes`.
pub fn sign_bytes(bytes: &[u8], key: &SigningKey) -> String {
    hex_encode(&key.sign(bytes).to_bytes())
}

/// Generate a fresh Ed25519 keypair from the OS CSPRNG.
pub fn generate_keypair() -> UpdateResult<(SigningKey, VerifyingKey)> {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed)
        .map_err(|e| UpdateError::Config(format!("OS random source failed: {e}")))?;
    let signing = SigningKey::from_bytes(&seed);
    let verifying = signing.verifying_key();
    Ok((signing, verifying))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct KeyFile {
    pub schema: String,
    pub algorithm: String,
    pub public_key: String,
    pub private_key: String,
}

/// Write a new key file (`--out-key`). Refuses to overwrite unless `force`.
pub fn write_key_file(
    path: &Path,
    force: bool,
) -> UpdateResult<(String, VerifyingKey)> {
    if path.exists() && !force {
        return Err(UpdateError::io_reason(
            path,
            "key file already exists (pass --force to overwrite)",
        ));
    }
    let (signing, verifying) = generate_keypair()?;
    let pub_hex = hex_encode(verifying.as_bytes());
    let priv_hex = hex_encode(&signing.to_bytes());
    let file = KeyFile {
        schema: KEY_SCHEMA.to_string(),
        algorithm: "ed25519".to_string(),
        public_key: pub_hex.clone(),
        private_key: priv_hex,
    };
    let mut text = serde_json::to_string_pretty(&file)
        .map_err(|e| UpdateError::Config(format!("serialize key file: {e}")))?;
    text.push('\n');
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| UpdateError::io(parent, &e))?;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut opt = fs::OpenOptions::new();
        opt.write(true).create(true).truncate(true).mode(0o600);
        let mut f = opt.open(path).map_err(|e| UpdateError::io(path, &e))?;
        f.write_all(text.as_bytes())
            .map_err(|e| UpdateError::io(path, &e))?;
        f.sync_all().map_err(|e| UpdateError::io(path, &e))?;
        let _ = fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let mut f = fs::File::create(path).map_err(|e| UpdateError::io(path, &e))?;
        f.write_all(text.as_bytes())
            .map_err(|e| UpdateError::io(path, &e))?;
        f.sync_all().map_err(|e| UpdateError::io(path, &e))?;
    }
    Ok((pub_hex, verifying))
}

/// Read a signing key from a keygen-created JSON key file.
pub fn read_key_file(path: &Path) -> UpdateResult<SigningKey> {
    let meta = fs::metadata(path).map_err(|e| UpdateError::io(path, &e))?;
    if meta.len() > MAX_KEY_FILE_BYTES {
        return Err(UpdateError::limit(
            "key file bytes",
            MAX_KEY_FILE_BYTES,
            meta.len(),
        ));
    }
    let bytes = fs::read(path).map_err(|e| UpdateError::io(path, &e))?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| UpdateError::signature(&path.display().to_string(), "key file is not UTF-8"))?;
    let file: KeyFile = serde_json::from_str(text).map_err(|e| {
        UpdateError::signature(
            &path.display().to_string(),
            format!("invalid key file JSON: {e}"),
        )
    })?;
    if file.schema != KEY_SCHEMA || file.algorithm != "ed25519" {
        return Err(UpdateError::signature(
            &path.display().to_string(),
            format!(
                "unsupported key file schema/algorithm ({:?}/{:?})",
                file.schema, file.algorithm
            ),
        ));
    }
    let seed = hex_decode_exact(
        file.private_key.trim(),
        32,
        &path.display().to_string(),
    )?;
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&seed);
    let signing = SigningKey::from_bytes(&arr);
    let derived_pub = hex_encode(signing.verifying_key().as_bytes());
    if !file.public_key.trim().is_empty()
        && !file.public_key.trim().eq_ignore_ascii_case(&derived_pub)
    {
        return Err(UpdateError::signature(
            &path.display().to_string(),
            "key file public_key does not match private_key",
        ));
    }
    Ok(signing)
}

/// Default detached signature path for a manifest file or URL (`<source>.sig`).
pub fn signature_path_for(source: &str) -> String {
    format!("{source}.sig")
}

/// Sign `input` bytes with the key in `key_path`; write lowercase hex + newline to
/// `out` (default `<input>.sig`). Returns `(out_path, signature_hex, public_key_hex)`.
pub fn sign_file(
    input: &Path,
    key_path: &Path,
    out: Option<&Path>,
) -> UpdateResult<(PathBuf, String, String)> {
    let meta = fs::metadata(input).map_err(|e| UpdateError::io(input, &e))?;
    if meta.len() > MAX_SIGN_INPUT_BYTES {
        return Err(UpdateError::limit(
            "sign input bytes",
            MAX_SIGN_INPUT_BYTES,
            meta.len(),
        ));
    }
    let bytes = fs::read(input).map_err(|e| UpdateError::io(input, &e))?;
    let key = read_key_file(key_path)?;
    let sig = sign_bytes(&bytes, &key);
    let out_path = out
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from(signature_path_for(&input.display().to_string())));
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| UpdateError::io(parent, &e))?;
        }
    }
    let mut f = fs::File::create(&out_path).map_err(|e| UpdateError::io(&out_path, &e))?;
    f.write_all(format!("{sig}\n").as_bytes())
        .map_err(|e| UpdateError::io(&out_path, &e))?;
    f.sync_all().map_err(|e| UpdateError::io(&out_path, &e))?;
    let pub_hex = hex_encode(key.verifying_key().as_bytes());
    Ok((out_path, sig, pub_hex))
}

/// True when `text` is exactly 64 lowercase/uppercase hex characters (SHA-256).
pub fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip_and_errors() {
        let b = [0u8, 1, 0xab, 0xff];
        let h = hex_encode(&b);
        assert_eq!(h, "0001abff");
        assert_eq!(hex_decode_exact(&h, 4, "t").unwrap(), b);
        assert!(hex_decode_exact("zz", 1, "t").is_err());
        assert!(hex_decode_exact("0", 1, "t").is_err());
    }

    #[test]
    fn parse_pubkey_hex_base64_and_bad() {
        let (_, verifying) = generate_keypair().unwrap();
        let key: [u8; 32] = *verifying.as_bytes();
        let h = hex_encode(&key);
        assert_eq!(parse_public_key(&h, "t").unwrap(), key);
        let b64 = base64::engine::general_purpose::STANDARD.encode(key);
        assert_eq!(parse_public_key(&b64, "t").unwrap(), key);
        assert!(parse_public_key("", "t").is_err());
        assert!(parse_public_key("abcd", "t").is_err());
        assert!(parse_public_key(&"zz".repeat(32), "t").is_err());
        // Non-canonical compressed point (all-0xff bytes) is refused.
        assert!(parse_public_key(&"ff".repeat(32), "t").is_err());
    }
}
