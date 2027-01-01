//! Check, manifest fetch/verify, download and staging.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::archive::{archive_kind_for_target, extract_archive, validate_payload_layout};
use crate::error::{UpdateError, UpdateResult};
use crate::manifest::{
    compare_for_check, parse_manifest, resolve_target, CheckReport, Manifest, MANIFEST_ENV,
    DEFAULT_MANIFEST_URL, MAX_ARTIFACT_BYTES, MAX_MANIFEST_BYTES, MAX_SIGNATURE_BYTES,
};
use crate::net::{
    fetch_source_bytes, download_source_to_file, CancelToken, NetworkOptions,
};
use crate::semver::SemVer;
use crate::sign::{hex_encode, is_sha256_hex, signature_path_for, verify_signature};
use crate::state::{
    atomic_write_bytes, load_state, resolve_data_dir, staged_root, MAX_STATE_BYTES,
};
use crate::time::utc_now_iso8601;
use crate::VERSION;

pub const STAGED_SCHEMA: &str = "scarpa.update.staged/1";

/// Resolve the manifest source: explicit flag -> `SCARPA_UPDATE_MANIFEST` -> default URL.
pub fn resolve_manifest_source(explicit: Option<&str>) -> String {
    if let Some(m) = explicit {
        if !m.trim().is_empty() {
            return m.trim().to_string();
        }
    }
    if let Ok(env) = std::env::var(MANIFEST_ENV) {
        if !env.trim().is_empty() {
            return env.trim().to_string();
        }
    }
    DEFAULT_MANIFEST_URL.to_string()
}

pub fn resolve_signature_source(manifest_source: &str, explicit: Option<&str>) -> String {
    match explicit {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => signature_path_for(manifest_source),
    }
}

#[derive(Debug, Clone)]
pub struct CheckOptions {
    pub manifest: Option<String>,
    pub signature: Option<String>,
    pub current: Option<String>,
    pub target: Option<String>,
    pub channel: String,
    pub public_key: Option<String>,
    pub network: NetworkOptions,
    pub cancel: CancelToken,
}

/// Fetch, verify the detached Ed25519 signature, parse the manifest, then compare
/// SemVer. A downgrade is refused; garbage is refused.
pub fn check_update(opts: &CheckOptions) -> UpdateResult<CheckReport> {
    let source = resolve_manifest_source(opts.manifest.as_deref());
    let sig_source = resolve_signature_source(&source, opts.signature.as_deref());
    let (manifest, _bytes, _sig) = fetch_and_verify_manifest(
        &source,
        &sig_source,
        opts.public_key.as_deref(),
        &opts.network,
        &opts.cancel,
    )?;
    let target = resolve_target(opts.target.as_deref())?;
    let entry = manifest.target(&target, &source)?;
    let current = opts.current.clone().unwrap_or_else(|| VERSION.to_string());
    compare_for_check(
        &manifest,
        entry,
        &current,
        &target,
        &opts.channel,
        &source,
        &source,
    )
}

/// Fetch manifest + sig bytes (bounded), verify signature BEFORE parsing, parse.
pub fn fetch_and_verify_manifest(
    manifest_source: &str,
    sig_source: &str,
    public_key: Option<&str>,
    network: &NetworkOptions,
    cancel: &CancelToken,
) -> UpdateResult<(Manifest, Vec<u8>, Vec<u8>)> {
    let (manifest_bytes, _) = fetch_source_bytes(
        manifest_source,
        MAX_MANIFEST_BYTES,
        "manifest bytes",
        network,
        cancel,
    )?;
    let (sig_bytes, _) = fetch_source_bytes(
        sig_source,
        MAX_SIGNATURE_BYTES,
        "signature bytes",
        network,
        cancel,
    )?;
    let sig_text = std::str::from_utf8(&sig_bytes)
        .map_err(|_| UpdateError::signature(manifest_source, "signature file is not UTF-8"))?;
    verify_signature(&manifest_bytes, sig_text, public_key, manifest_source)?;
    let manifest = parse_manifest(&manifest_bytes, manifest_source)?;
    Ok((manifest, manifest_bytes, sig_bytes))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StagedMeta {
    pub schema: String,
    pub version: String,
    pub target: String,
    pub channel: String,
    pub artifact: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub manifest_version: String,
    pub notes_url: String,
    pub published_at: String,
    pub staged_at: String,
    pub install_dir: Option<String>,
    pub payload_dir: String,
}

#[derive(Debug, Clone)]
pub struct DownloadOptions {
    pub manifest: Option<String>,
    pub signature: Option<String>,
    pub target: Option<String>,
    pub channel: String,
    pub current: Option<String>,
    pub install_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub public_key: Option<String>,
    pub network: NetworkOptions,
    pub cancel: CancelToken,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DownloadReport {
    pub status: String,
    pub version: String,
    pub target: String,
    pub channel: String,
    pub staged_dir: String,
    pub payload_dir: String,
    pub artifact: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub manifest_source: String,
    pub notes_url: String,
    pub published_at: String,
    pub install_dir: Option<String>,
}

fn artifact_name_for(entry_url: &str, version: &str, target: &str) -> String {
    let no_frag = entry_url.split(['?', '#']).next().unwrap_or(entry_url);
    let candidate = no_frag.rsplit('/').next().unwrap_or("");
    if !candidate.is_empty()
        && candidate.len() <= 128
        && candidate
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
        && !candidate.starts_with('.')
    {
        return candidate.to_string();
    }
    let ext = if target == "windows-x64" {
        "zip"
    } else {
        "tar.gz"
    };
    format!("scarpa-{version}-{target}.{ext}")
}

fn temp_suffix() -> String {
    let mut bytes = [0u8; 6];
    let _ = getrandom::fill(&mut bytes);
    format!("{}-{}", std::process::id(), hex_encode(&bytes))
}

/// Download, verify size + SHA-256, safely extract, and atomically stage the
/// artifact under `<data-dir>/staged/<version>/`.
pub fn download_update(opts: &DownloadOptions) -> UpdateResult<DownloadReport> {
    let data_dir = resolve_data_dir(opts.data_dir.as_deref())?;
    let source = resolve_manifest_source(opts.manifest.as_deref());
    let sig_source = resolve_signature_source(&source, opts.signature.as_deref());
    let (manifest, manifest_bytes, sig_bytes) = fetch_and_verify_manifest(
        &source,
        &sig_source,
        opts.public_key.as_deref(),
        &opts.network,
        &opts.cancel,
    )?;
    let target = resolve_target(opts.target.as_deref())?;
    let entry = manifest.target(&target, &source)?;
    manifest.check_channel(&opts.channel, &source)?;
    let manifest_ver = SemVer::parse(&manifest.version)?;

    // Application state must be readable; refusals must not overwrite anything.
    let state = load_state(&data_dir)?;
    let current = opts
        .current
        .clone()
        .or_else(|| state.current.clone());
    if let Some(cur) = &current {
        let cur_v = SemVer::parse(cur).map_err(|e| {
            let reason = e.reason();
            UpdateError::version_at(
                &source,
                reason.strip_prefix("version: ").unwrap_or(&reason).to_string(),
            )
        })?;
        if manifest_ver.precedence(&cur_v) == std::cmp::Ordering::Less {
            return Err(UpdateError::version_at(
                &source,
                format!(
                    "refusing downgrade: manifest version {} is lower than current {cur}",
                    manifest.version
                ),
            ));
        }
    }

    let staged_root_dir = staged_root(&data_dir);
    fs::create_dir_all(&staged_root_dir).map_err(|e| UpdateError::io(&staged_root_dir, &e))?;
    let version = manifest.version.clone();
    let tmp = staged_root_dir.join(format!(".tmp-{version}-{}", temp_suffix()));
    fs::create_dir(&tmp).map_err(|e| UpdateError::io(&tmp, &e))?;

    let result = (|| -> UpdateResult<StagedMeta> {
        let archive_path = tmp.join("artifact");
        let (got_size, got_sha) = download_source_to_file(
            &entry.url,
            &archive_path,
            entry.size,
            MAX_ARTIFACT_BYTES,
            &opts.network,
            &opts.cancel,
        )?;
        if got_size != entry.size {
            return Err(UpdateError::SizeMismatch {
                subject: entry.url.clone(),
                expected: entry.size,
                got: got_size,
            });
        }
        let expected_sha = entry.sha256.to_ascii_lowercase();
        if got_sha != expected_sha {
            return Err(UpdateError::Checksum {
                subject: entry.url.clone(),
                expected: expected_sha,
                got: got_sha,
            });
        }
        let payload = tmp.join("payload");
        fs::create_dir(&payload).map_err(|e| UpdateError::io(&payload, &e))?;
        let kind = archive_kind_for_target(&target)?;
        extract_archive(kind, &archive_path, &payload)?;
        validate_payload_layout(&target, &payload)?;
        // The archive bytes are no longer needed once extracted.
        let _ = fs::remove_file(&archive_path);

        atomic_write_bytes(&tmp.join("manifest.json"), &manifest_bytes)?;
        atomic_write_bytes(&tmp.join("manifest.json.sig"), &sig_bytes)?;

        let meta = StagedMeta {
            schema: STAGED_SCHEMA.to_string(),
            version: version.clone(),
            target: target.clone(),
            channel: manifest.channel.clone(),
            artifact: artifact_name_for(&entry.url, &version, &target),
            url: entry.url.clone(),
            sha256: expected_sha,
            size: entry.size,
            manifest_version: manifest.version.clone(),
            notes_url: manifest.notes_url.clone(),
            published_at: manifest.published_at.clone(),
            staged_at: utc_now_iso8601(),
            install_dir: opts
                .install_dir
                .as_ref()
                .map(|p| p.display().to_string()),
            payload_dir: "payload".to_string(),
        };
        let mut text = serde_json::to_string_pretty(&meta)
            .map_err(|e| UpdateError::Config(format!("serialize staged.json: {e}")))?;
        text.push('\n');
        atomic_write_bytes(&tmp.join("staged.json"), text.as_bytes())?;
        Ok(meta)
    })();

    let meta = match result {
        Ok(m) => m,
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };

    // Atomically replace the destination staging directory. Previous staged state for
    // this or other versions stays intact until the rename succeeds.
    let final_dir = staged_root_dir.join(&version);
    let suffix = temp_suffix();
    let backup = staged_root_dir.join(format!(".old-{version}-{suffix}"));
    let had_existing = fs::symlink_metadata(&final_dir).is_ok();
    if had_existing {
        if let Err(e) = fs::rename(&final_dir, &backup) {
            let _ = fs::remove_dir_all(&tmp);
            return Err(UpdateError::io(&final_dir, &e));
        }
    }
    if let Err(e) = fs::rename(&tmp, &final_dir) {
        let _ = fs::remove_dir_all(&tmp);
        if had_existing {
            let _ = fs::rename(&backup, &final_dir);
        }
        return Err(UpdateError::io(&final_dir, &e));
    }
    if had_existing {
        let _ = fs::remove_dir_all(&backup);
    }

    Ok(DownloadReport {
        status: "staged".to_string(),
        version: meta.version.clone(),
        target: meta.target.clone(),
        channel: meta.channel.clone(),
        staged_dir: final_dir.display().to_string(),
        payload_dir: final_dir.join("payload").display().to_string(),
        artifact: meta.artifact.clone(),
        url: meta.url.clone(),
        sha256: meta.sha256.clone(),
        size: meta.size,
        manifest_source: source,
        notes_url: meta.notes_url.clone(),
        published_at: meta.published_at.clone(),
        install_dir: meta.install_dir.clone(),
    })
}

pub fn read_staged_meta(staged_dir: &Path) -> UpdateResult<StagedMeta> {
    let path = staged_dir.join("staged.json");
    let meta = fs::metadata(&path).map_err(|e| UpdateError::io(&path, &e))?;
    if meta.len() > MAX_STATE_BYTES {
        return Err(UpdateError::limit(
            "staged.json bytes",
            MAX_STATE_BYTES,
            meta.len(),
        ));
    }
    let bytes = fs::read(&path).map_err(|e| UpdateError::io(&path, &e))?;
    let m: StagedMeta = serde_json::from_slice(&bytes)
        .map_err(|e| UpdateError::staged(format!("{}: invalid staged.json: {e}", path.display())))?;
    if m.schema != STAGED_SCHEMA {
        return Err(UpdateError::staged(format!(
            "{}: unsupported staged schema {:?}",
            path.display(),
            m.schema
        )));
    }
    SemVer::parse(&m.version)?;
    if m.payload_dir != "payload" {
        return Err(UpdateError::staged(format!(
            "{}: staged payload_dir {:?} is not confined to \"payload\"",
            path.display(),
            m.payload_dir
        )));
    }
    if !is_sha256_hex(&m.sha256) || m.sha256.len() != 64 {
        return Err(UpdateError::staged(format!(
            "{}: staged sha256 is not 64 hex characters",
            path.display()
        )));
    }
    if m.size == 0 || m.size > MAX_ARTIFACT_BYTES {
        return Err(UpdateError::staged(format!(
            "{}: staged size {} is outside 1..={}",
            path.display(),
            m.size,
            MAX_ARTIFACT_BYTES
        )));
    }
    Ok(m)
}

/// Re-verify a staged directory against its stored signed manifest and payload:
/// signature, manifest version == staged version == payload target version, target
/// entry sha256/size/url equality, and payload layout. This is the
/// "staged payload target version != manifest version" refusal.
pub fn verify_staged(
    staged_dir: &Path,
    public_key: Option<&str>,
) -> UpdateResult<(StagedMeta, Manifest)> {
    let meta = read_staged_meta(staged_dir)?;
    let manifest_path = staged_dir.join("manifest.json");
    let sig_path = staged_dir.join("manifest.json.sig");
    let manifest_meta = fs::metadata(&manifest_path).map_err(|e| UpdateError::io(&manifest_path, &e))?;
    if manifest_meta.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::limit(
            "staged manifest bytes",
            MAX_MANIFEST_BYTES,
            manifest_meta.len(),
        ));
    }
    let manifest_bytes = fs::read(&manifest_path).map_err(|e| UpdateError::io(&manifest_path, &e))?;
    let sig_meta = fs::metadata(&sig_path).map_err(|e| UpdateError::io(&sig_path, &e))?;
    if sig_meta.len() > MAX_SIGNATURE_BYTES {
        return Err(UpdateError::limit(
            "staged signature bytes",
            MAX_SIGNATURE_BYTES,
            sig_meta.len(),
        ));
    }
    let sig_bytes = fs::read(&sig_path).map_err(|e| UpdateError::io(&sig_path, &e))?;
    let sig_text = std::str::from_utf8(&sig_bytes)
        .map_err(|_| UpdateError::signature(&manifest_path.display().to_string(), "signature is not UTF-8"))?;
    let subject = manifest_path.display().to_string();
    verify_signature(&manifest_bytes, sig_text, public_key, &subject)?;
    let manifest = parse_manifest(&manifest_bytes, &subject)?;
    if manifest.version != meta.version || manifest.version != meta.manifest_version {
        return Err(UpdateError::version_at(
            &manifest_path.display().to_string(),
            format!(
                "staged payload version {} != manifest version {} (staged.json says {})",
                meta.version, manifest.version, meta.manifest_version
            ),
        ));
    }
    if manifest.channel != meta.channel {
        return Err(UpdateError::staged(format!(
            "staged channel {:?} != manifest channel {:?}",
            meta.channel, manifest.channel
        )));
    }
    let entry = manifest.target(&meta.target, &subject)?;
    if entry.sha256.to_ascii_lowercase() != meta.sha256.to_ascii_lowercase() {
        return Err(UpdateError::staged(
            "staged sha256 does not match the signed manifest target entry",
        ));
    }
    if entry.size != meta.size {
        return Err(UpdateError::staged(format!(
            "staged size {} does not match the signed manifest size {}",
            meta.size, entry.size
        )));
    }
    if entry.url != meta.url {
        return Err(UpdateError::staged(
            "staged url does not match the signed manifest target url",
        ));
    }
    let payload = staged_dir.join("payload");
    validate_payload_layout(&meta.target, &payload)?;
    Ok((meta, manifest))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StagedInfo {
    pub version: String,
    pub target: Option<String>,
    pub staged_dir: String,
    pub valid: bool,
    pub problem: Option<String>,
    pub size: Option<u64>,
    pub sha256: Option<String>,
    pub staged_at: Option<String>,
}

/// List staged version directories (ignoring hidden temp siblings).
pub fn list_staged(
    data_dir: &Path,
    public_key: Option<&str>,
) -> UpdateResult<Vec<StagedInfo>> {
    let root = staged_root(data_dir);
    let entries = match fs::read_dir(&root) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(UpdateError::io(&root, &e)),
    };
    let mut out = Vec::new();
    for item in entries {
        let item = item.map_err(|e| UpdateError::io(&root, &e))?;
        let name = item.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let p = item.path();
        let meta = match fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() && !m.file_type().is_symlink() => m,
            _ => continue,
        };
        let _ = meta;
        let parsed = read_staged_meta(&p);
        let (version, target, size, sha256, staged_at) = match &parsed {
            Ok(m) => (
                m.version.clone(),
                Some(m.target.clone()),
                Some(m.size),
                Some(m.sha256.clone()),
                Some(m.staged_at.clone()),
            ),
            Err(_) => (name.clone(), None, None, None, None),
        };
        let verify = verify_staged(&p, public_key);
        let (valid, problem) = match verify {
            Ok(_) => (true, None),
            Err(e) => (false, Some(e.reason())),
        };
        out.push(StagedInfo {
            version,
            target,
            staged_dir: p.display().to_string(),
            valid,
            problem,
            size,
            sha256,
            staged_at,
        });
    }
    out.sort_by(|a, b| a.version.cmp(&b.version));
    Ok(out)
}

/// Pick the highest staged version directory that has parseable metadata (or the
/// exact requested version). Returns its path.
pub fn find_staged_dir(data_dir: &Path, version: Option<&str>) -> UpdateResult<PathBuf> {
    let root = staged_root(data_dir);
    if let Some(v) = version {
        // Path confinement: a staged version id must be a plain SemVer single path
        // component (never `..`, separators, an absolute path, or a drive prefix).
        SemVer::parse(v).map_err(|e| {
            UpdateError::staged(format!(
                "invalid staged version {v:?} (must be a SemVer path component): {}",
                e.reason()
            ))
        })?;
        let p = root.join(v);
        // Belt-and-braces: the joined path must remain confined under `root`.
        if p.parent() != Some(root.as_path()) {
            return Err(UpdateError::staged(format!(
                "staged version {v:?} escapes the staged root"
            )));
        }
        if fs::symlink_metadata(&p).is_ok() {
            return Ok(p);
        }
        return Err(UpdateError::staged(format!(
            "no staged update for version {v} under {}",
            root.display()
        )));
    }
    let entries = match fs::read_dir(&root) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(UpdateError::staged(format!(
                "no staged update under {}; run `scarpa-update download` first",
                root.display()
            )))
        }
        Err(e) => return Err(UpdateError::io(&root, &e)),
    };
    let mut best: Option<(SemVer, PathBuf)> = None;
    for item in entries {
        let item = item.map_err(|e| UpdateError::io(&root, &e))?;
        let name = item.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let p = item.path();
        let m = match fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() && !m.file_type().is_symlink() => m,
            _ => continue,
        };
        let _ = m;
        let Ok(meta) = read_staged_meta(&p) else {
            continue;
        };
        let Ok(v) = SemVer::parse(&meta.version) else {
            continue;
        };
        match &best {
            Some((bv, _)) if bv.precedence(&v) != std::cmp::Ordering::Less => {}
            _ => best = Some((v, p)),
        }
    }
    best.map(|(_, p)| p).ok_or_else(|| {
        UpdateError::staged(format!(
            "no valid staged update under {}; run `scarpa-update download` first",
            root.display()
        ))
    })
}
