//! Update manifest (`scarpa.update/1`) parsing, validation and check comparison.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{UpdateError, UpdateResult};
use crate::semver::SemVer;
use crate::sign::is_sha256_hex;
use crate::time::is_rfc3339_timestamp;

pub const MANIFEST_SCHEMA: &str = "scarpa.update/1";
pub const DEFAULT_MANIFEST_URL: &str =
    "https://github.com/anirudhravipati/scarpa/releases/latest/download/scarpa-update.json";
pub const MANIFEST_ENV: &str = "SCARPA_UPDATE_MANIFEST";
pub const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
pub const MAX_SIGNATURE_BYTES: u64 = 4096;
pub const MAX_ARTIFACT_BYTES: u64 = 256 * 1024 * 1024;
pub const SUPPORTED_TARGETS: [&str; 4] = [
    "windows-x64",
    "macos-arm64",
    "linux-x64",
    "linux-arm64",
];

/// Map an `(os, arch)` pair (`std::env::consts::OS` / `ARCH`) to its supported
/// update target id and Rust target triple, or `None` when unsupported.
pub fn target_for_platform(os: &str, arch: &str) -> Option<(&'static str, &'static str)> {
    match (os, arch) {
        ("windows", "x86_64") => Some(("windows-x64", "x86_64-pc-windows-msvc")),
        ("macos", "aarch64") => Some(("macos-arm64", "aarch64-apple-darwin")),
        ("linux", "x86_64") => Some(("linux-x64", "x86_64-unknown-linux-gnu")),
        ("linux", "aarch64") => Some(("linux-arm64", "aarch64-unknown-linux-gnu")),
        _ => None,
    }
}

/// Target id for the host this binary was built for (`None` on unsupported hosts).
pub fn host_target() -> Option<&'static str> {
    target_for_platform(std::env::consts::OS, std::env::consts::ARCH).map(|(id, _)| id)
}

/// Rust target triple string for the host's supported update target, if any.
pub fn host_target_triple() -> Option<&'static str> {
    target_for_platform(std::env::consts::OS, std::env::consts::ARCH).map(|(_, triple)| triple)
}

/// Resolve the target: explicit flag (must be a supported target id) or host target.
pub fn resolve_target(explicit: Option<&str>) -> UpdateResult<String> {
    match explicit {
        Some(t) => {
            if SUPPORTED_TARGETS.contains(&t) {
                Ok(t.to_string())
            } else {
                Err(UpdateError::Unsupported(format!(
                    "target {t:?} is not supported (supported: {})",
                    SUPPORTED_TARGETS.join(", ")
                )))
            }
        }
        None => host_target().map(|s| s.to_string()).ok_or_else(|| {
            UpdateError::Unsupported(format!(
                "this host ({}/{}) is not a supported update target",
                std::env::consts::OS,
                std::env::consts::ARCH
            ))
        }),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManifestTarget {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub schema: String,
    pub version: String,
    pub channel: String,
    pub published_at: String,
    pub notes_url: String,
    pub targets: BTreeMap<String, ManifestTarget>,
}

/// Parse and validate the exact manifest bytes. The caller must verify the detached
/// signature over these same bytes *before* calling this function.
pub fn parse_manifest(bytes: &[u8], subject: &str) -> UpdateResult<Manifest> {
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(UpdateError::limit(
            "manifest bytes",
            MAX_MANIFEST_BYTES,
            bytes.len() as u64,
        ));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| UpdateError::manifest(subject, "manifest is not UTF-8"))?;
    let manifest: Manifest = serde_json::from_str(text)
        .map_err(|e| UpdateError::manifest(subject, format!("invalid manifest JSON: {e}")))?;
    validate_manifest(&manifest, subject)?;
    Ok(manifest)
}

pub fn validate_manifest(m: &Manifest, subject: &str) -> UpdateResult<()> {
    if m.schema != MANIFEST_SCHEMA {
        return Err(UpdateError::manifest(
            subject,
            format!("unsupported schema {:?} (expected {MANIFEST_SCHEMA:?})", m.schema),
        ));
    }
    let version = SemVer::parse(&m.version)
        .map_err(|e| UpdateError::manifest(subject, format!("invalid version: {}", e.reason())))?;
    if m.channel.trim().is_empty()
        || m.channel.len() > 32
        || !m
            .channel
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        return Err(UpdateError::manifest(
            subject,
            format!("invalid channel {:?}", m.channel),
        ));
    }
    validate_channel_version(&m.channel, &version, &m.version, subject)?;
    if !is_rfc3339_timestamp(&m.published_at) {
        return Err(UpdateError::manifest(
            subject,
            format!("invalid published_at {:?} (expected RFC 3339)", m.published_at),
        ));
    }
    if m.notes_url.trim().is_empty()
        || !(m.notes_url.starts_with("https://") || m.notes_url.starts_with("http://"))
    {
        return Err(UpdateError::manifest(
            subject,
            format!("invalid notes_url {:?}", m.notes_url),
        ));
    }
    if m.targets.is_empty() {
        return Err(UpdateError::manifest(subject, "manifest lists no targets"));
    }
    for (id, t) in &m.targets {
        if id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        {
            return Err(UpdateError::manifest(
                subject,
                format!("invalid target id {id:?}"),
            ));
        }
        if t.url.trim().is_empty()
            || !(t.url.starts_with("https://") || t.url.starts_with("http://"))
        {
            return Err(UpdateError::manifest(
                subject,
                format!("target {id}: invalid url {:?}", t.url),
            ));
        }
        if !is_sha256_hex(&t.sha256) || t.sha256.len() != 64 {
            return Err(UpdateError::manifest(
                subject,
                format!("target {id}: sha256 must be 64 hex characters"),
            ));
        }
        if t.size == 0 {
            return Err(UpdateError::manifest(
                subject,
                format!("target {id}: size must be greater than 0"),
            ));
        }
        if t.size > MAX_ARTIFACT_BYTES {
            return Err(UpdateError::limit(
                format!("target {id} artifact bytes"),
                MAX_ARTIFACT_BYTES,
                t.size,
            ));
        }
    }
    Ok(())
}

impl Manifest {
    pub fn target(&self, target: &str, subject: &str) -> UpdateResult<&ManifestTarget> {
        self.targets.get(target).ok_or_else(|| {
            UpdateError::manifest(
                subject,
                format!("manifest has no entry for target {target:?}"),
            )
        })
    }

    pub fn check_channel(&self, requested: &str, subject: &str) -> UpdateResult<()> {
        if self.channel != requested {
            return Err(UpdateError::manifest(
                subject,
                format!(
                    "manifest channel {:?} differs from requested channel {:?}",
                    self.channel, requested
                ),
            ));
        }
        Ok(())
    }
}

/// Channel/version rule: the `stable` channel refuses pre-release versions
/// (`-alpha`, `-beta`, `-rc`, …); `beta` accepts both pre-release and stable versions.
pub fn validate_channel_version(
    channel: &str,
    version: &SemVer,
    raw_version: &str,
    subject: &str,
) -> UpdateResult<()> {
    if channel == "stable" && !version.prerelease.is_empty() {
        return Err(UpdateError::version_at(
            subject,
            format!(
                "channel \"stable\" refuses pre-release version {raw_version}; pre-release versions require channel \"beta\""
            ),
        ));
    }
    Ok(())
}

/// Outcome of `check`: compare manifest version against current version.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckReport {
    pub status: String,
    pub current_version: String,
    pub manifest_version: String,
    pub version: String,
    pub channel: String,
    pub target: String,
    pub notes_url: String,
    pub size: u64,
    pub sha256: String,
    pub url: String,
    pub published_at: String,
    pub manifest_source: String,
}

/// Compare manifest version with current: equal -> up_to_date, greater -> available,
/// lower -> typed refusal (downgrade).
pub fn compare_for_check(
    manifest: &Manifest,
    target_entry: &ManifestTarget,
    current: &str,
    target: &str,
    channel: &str,
    manifest_source: &str,
    subject: &str,
) -> UpdateResult<CheckReport> {
    manifest.check_channel(channel, subject)?;
    let manifest_v = SemVer::parse(&manifest.version)?;
    validate_channel_version(&manifest.channel, &manifest_v, &manifest.version, subject)?;
    let current_v = SemVer::parse(current).map_err(|e| {
        let reason = e.reason();
        UpdateError::version_at(
            subject,
            reason.strip_prefix("version: ").unwrap_or(&reason).to_string(),
        )
    })?;
    let status = match manifest_v.precedence(&current_v) {
        std::cmp::Ordering::Less => {
            return Err(UpdateError::version_at(
                subject,
                format!(
                    "refusing downgrade: manifest version {} is lower than current {current}",
                    manifest.version
                ),
            ))
        }
        std::cmp::Ordering::Equal => "up_to_date",
        std::cmp::Ordering::Greater => "available",
    };
    Ok(CheckReport {
        status: status.to_string(),
        current_version: current.to_string(),
        manifest_version: manifest.version.clone(),
        version: manifest.version.clone(),
        channel: manifest.channel.clone(),
        target: target.to_string(),
        notes_url: manifest.notes_url.clone(),
        size: target_entry.size,
        sha256: target_entry.sha256.to_ascii_lowercase(),
        url: target_entry.url.clone(),
        published_at: manifest.published_at.clone(),
        manifest_source: manifest_source.to_string(),
    })
}
