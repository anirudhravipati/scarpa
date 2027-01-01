//! Streaming model download manager: `.part` file, progress callbacks, cancellation,
//! HTTP Range resume, SHA-256 / ETag verification, atomic rename, bounded cleanup.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::catalog::{ModelCatalog, ModelEntry};
use super::store::{sha256_file, utc_now_iso8601, InstalledManifest, InstalledModel};
use super::{confine_join, validate_filename};
use crate::SpeechError;

const READ_CHUNK_BYTES: usize = 64 * 1024;

/// Cooperative cancellation flag shared with a running download.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        CancelToken {
            flag: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    /// Reset the token so it can be reused (e.g. after a cancelled download).
    pub fn reset(&self) {
        self.flag.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadPhase {
    /// Emitted once at the start (with the resume offset already downloaded, if any).
    Started,
    /// Emitted after each 64 KiB chunk written.
    Downloading,
    /// Emitted once before hashing the completed `.part` file.
    Verifying,
}

/// Progress event passed to the download callback.
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadProgress {
    pub id: String,
    pub phase: DownloadPhase,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    /// `downloaded / total * 100` (0.0 when total is 0).
    pub percent: f64,
    pub bytes_per_sec: u64,
    pub elapsed_ms: u64,
}

/// Path of the in-progress `.part` file for a validated model filename.
pub fn part_path_for(dir: &Path, filename: &str) -> PathBuf {
    dir.join(format!("{filename}.part"))
}

/// Path of the cancel marker file that `scarpa-speech models cancel <id>` creates and a
/// running download polls.
pub fn download_marker_path(dir: &Path, filename: &str) -> PathBuf {
    dir.join(format!("{filename}.cancel"))
}

fn emit(
    cb: &mut dyn FnMut(&DownloadProgress),
    id: &str,
    phase: DownloadPhase,
    downloaded: u64,
    total: u64,
    started: Instant,
) {
    let elapsed = started.elapsed();
    let elapsed_ms = elapsed.as_millis() as u64;
    let secs = elapsed.as_secs_f64();
    let bytes_per_sec = if secs > 0.0 {
        (downloaded as f64 / secs) as u64
    } else {
        0
    };
    let percent = if total > 0 {
        (downloaded as f64 / total as f64 * 100.0).min(100.0)
    } else {
        0.0
    };
    cb(&DownloadProgress {
        id: id.to_string(),
        phase,
        downloaded_bytes: downloaded,
        total_bytes: total,
        percent,
        bytes_per_sec,
        elapsed_ms,
    });
}

fn build_agent() -> ureq::Agent {
    // ureq's default TLS provider is Rustls; this build enables only the `native-tls`
    // feature (Windows SChannel, no C toolchain) so the provider must be selected
    // explicitly. Platform verification uses the OS trust store.
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(None)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(None)
        .max_redirects(10)
        .tls_config(tls)
        .build();
    ureq::Agent::new_with_config(config)
}

fn normalize_etag(etag: &str) -> String {
    let t = etag.trim();
    let t = t.strip_prefix("W/").unwrap_or(t).trim();
    t.trim_matches('"').to_ascii_lowercase()
}

fn etag_matches(server: &str, pinned: &str) -> bool {
    normalize_etag(server) == normalize_etag(pinned)
}

/// Download a catalog model by id into `dir`. See [`download_entry`] for the full
/// behaviour.
pub fn download(
    id: &str,
    dir: &Path,
    progress_cb: &mut dyn FnMut(&DownloadProgress),
    cancel: &CancelToken,
) -> Result<InstalledModel, SpeechError> {
    let catalog = ModelCatalog::load()?;
    let entry = catalog.get(id).ok_or_else(|| {
        SpeechError::Config(format!(
            "unknown model id {id:?}; run `scarpa-speech models list` to see the catalog"
        ))
    })?;
    download_entry(entry, dir, progress_cb, cancel)
}

/// Verify that an already-installed file matches `entry` (size + pinned SHA-256 when
/// pinned). Returns the manifest entry when valid.
fn already_installed(
    entry: &ModelEntry,
    manifest: &InstalledManifest,
    dir: &Path,
) -> Result<Option<InstalledModel>, SpeechError> {
    let Some(existing) = manifest.models.get(&entry.id) else {
        return Ok(None);
    };
    if existing.file != entry.filename || existing.size_bytes != entry.size_bytes {
        return Ok(None);
    }
    let path = confine_join(dir, &existing.file)?;
    let meta = match fs::metadata(&path) {
        Ok(m) => m,
        Err(_) => return Ok(None),
    };
    if !meta.is_file() || meta.len() != entry.size_bytes {
        return Ok(None);
    }
    if let Some(expected) = &entry.sha256 {
        let (actual, _) = sha256_file(&path)?;
        if &actual != expected {
            return Ok(None);
        }
    }
    Ok(Some(existing.clone()))
}

/// Download one catalog entry into `dir`:
///
/// 1. Validate the entry (safe filename, https/localhost URL, pinned sha256 or etag).
/// 2. If the model is already installed and verified, return the existing manifest entry
///    without touching the network.
/// 3. Stream to `<filename>.part` (resuming with `Range` when a leftover `.part` exists;
///    servers that ignore `Range` restart from zero). Emit [`DownloadPhase::Started`], then
///    [`DownloadPhase::Downloading`] after every chunk written, then
///    [`DownloadPhase::Verifying`] before hashing.
/// 4. Verify the byte count, the SHA-256 (or the pinned ETag when no hash is pinned), then
///    atomically rename `.part` to `<filename>` and record it in `installed.json`.
/// 5. On any failure or cancellation, remove `.part` and the cancel marker; no partial
///    files remain.
///
/// The model is **not** made active automatically; call [`super::set_active`] afterwards
/// (or select it in Preferences).
pub fn download_entry(
    entry: &ModelEntry,
    dir: &Path,
    progress_cb: &mut dyn FnMut(&DownloadProgress),
    cancel: &CancelToken,
) -> Result<InstalledModel, SpeechError> {
    entry.validate()?;
    validate_filename(&entry.filename)?;
    fs::create_dir_all(dir).map_err(|e| SpeechError::io(dir, &e))?;
    let mut manifest = InstalledManifest::load(dir)?;
    let final_path = confine_join(dir, &entry.filename)?;
    let part_path = part_path_for(dir, &entry.filename);
    let marker_path = download_marker_path(dir, &entry.filename);

    // A cancel marker from a previous (killed) attempt must not cancel this new attempt.
    if marker_path.exists() {
        let _ = fs::remove_file(&marker_path);
    }

    if cancel.is_cancelled() {
        return Err(SpeechError::Cancelled(format!(
            "download of {:?} cancelled before it started",
            entry.id
        )));
    }

    if let Some(existing) = already_installed(entry, &manifest, dir)? {
        let started = Instant::now();
        emit(
            progress_cb,
            &entry.id,
            DownloadPhase::Started,
            entry.size_bytes,
            entry.size_bytes,
            started,
        );
        return Ok(existing);
    }

    let started = Instant::now();
    let result = (|| -> Result<InstalledModel, SpeechError> {
        let mut offset = match fs::metadata(&part_path) {
            Ok(meta) if meta.is_file() => meta.len(),
            Ok(_) => {
                return Err(SpeechError::io_reason(
                    &part_path,
                    "partial download path exists and is not a file",
                ))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
            Err(e) => return Err(SpeechError::io(&part_path, &e)),
        };
        if offset > entry.size_bytes {
            // A leftover part larger than the pinned file cannot be resumed.
            let _ = fs::remove_file(&part_path);
            offset = 0;
        }
        emit(
            progress_cb,
            &entry.id,
            DownloadPhase::Started,
            offset,
            entry.size_bytes,
            started,
        );

        if offset < entry.size_bytes {
            let agent = build_agent();
            let mut request = agent
                .get(&entry.url)
                .header("User-Agent", "scarpa-speech/0.1");
            if offset > 0 {
                request = request.header("Range", &format!("bytes={offset}-"));
            }
            let mut resp = request.call().map_err(|e| {
                SpeechError::http(&entry.url, format!("download request failed: {e}"))
            })?;
            let status = resp.status().as_u16();
            let content_length = resp
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok());
            let server_etag = resp
                .headers()
                .get("etag")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            match status {
                206 => {
                    if offset == 0 {
                        return Err(SpeechError::http(
                            &entry.url,
                            "server answered 206 Partial Content to a full download request",
                        ));
                    }
                }
                200 => {
                    // Server ignored (or had no) Range: start from zero.
                    offset = 0;
                }
                416 => {
                    if offset != entry.size_bytes {
                        return Err(SpeechError::http(
                            &entry.url,
                            format!(
                                "server refused the resume range at {offset} bytes (HTTP 416)"
                            ),
                        ));
                    }
                }
                other => {
                    return Err(SpeechError::http(
                        &entry.url,
                        format!("server answered HTTP {other}"),
                    ))
                }
            }
            if offset < entry.size_bytes {
                if entry.sha256.is_none() {
                    let pinned = entry.etag.as_deref().ok_or_else(|| {
                        SpeechError::Config(format!(
                            "model {:?} pins neither sha256 nor etag; refusing an unverifiable download",
                            entry.id
                        ))
                    })?;
                    let got = server_etag.as_deref().ok_or_else(|| {
                        SpeechError::http(
                            &entry.url,
                            "server sent no ETag; cannot verify the pinned etag",
                        )
                    })?;
                    if !etag_matches(got, pinned) {
                        return Err(SpeechError::http(
                            &entry.url,
                            format!("ETag mismatch: expected {pinned}, server sent {got}"),
                        ));
                    }
                }
                let remaining = entry.size_bytes - offset;
                if let Some(cl) = content_length {
                    if cl != remaining {
                        return Err(SpeechError::http(
                            &entry.url,
                            format!(
                                "server reports {cl} bytes but the catalog pins {remaining} bytes remaining"
                            ),
                        ));
                    }
                }
                let mut file = if offset > 0 {
                    OpenOptions::new()
                        .append(true)
                        .open(&part_path)
                        .map_err(|e| SpeechError::io(&part_path, &e))?
                } else {
                    File::create(&part_path).map_err(|e| SpeechError::io(&part_path, &e))?
                };
                let mut reader = resp.body_mut().as_reader();
                let mut buf = [0u8; READ_CHUNK_BYTES];
                let mut downloaded = offset;
                loop {
                    if cancel.is_cancelled() {
                        return Err(SpeechError::Cancelled(format!(
                            "download of {:?} cancelled at {downloaded} of {} bytes",
                            entry.id, entry.size_bytes
                        )));
                    }
                    if marker_path.exists() {
                        return Err(SpeechError::Cancelled(format!(
                            "download of {:?} cancelled by marker file at {downloaded} of {} bytes",
                            entry.id, entry.size_bytes
                        )));
                    }
                    let n = reader.read(&mut buf).map_err(|e| {
                        SpeechError::http(
                            &entry.url,
                            format!("download interrupted at {downloaded} bytes: {e}"),
                        )
                    })?;
                    if n == 0 {
                        break;
                    }
                    if downloaded + n as u64 > entry.size_bytes {
                        return Err(SpeechError::http(
                            &entry.url,
                            format!(
                                "server sent more than the pinned {} bytes",
                                entry.size_bytes
                            ),
                        ));
                    }
                    file.write_all(&buf[..n])
                        .map_err(|e| SpeechError::io(&part_path, &e))?;
                    downloaded += n as u64;
                    emit(
                        progress_cb,
                        &entry.id,
                        DownloadPhase::Downloading,
                        downloaded,
                        entry.size_bytes,
                        started,
                    );
                }
                file.flush().map_err(|e| SpeechError::io(&part_path, &e))?;
                drop(file);
                if downloaded != entry.size_bytes {
                    return Err(SpeechError::http(
                        &entry.url,
                        format!(
                            "incomplete download: got {downloaded} of {} bytes",
                            entry.size_bytes
                        ),
                    ));
                }
            }
        }

        emit(
            progress_cb,
            &entry.id,
            DownloadPhase::Verifying,
            entry.size_bytes,
            entry.size_bytes,
            started,
        );
        let (actual_sha, actual_size) = sha256_file(&part_path)?;
        if actual_size != entry.size_bytes {
            return Err(SpeechError::http(
                &entry.url,
                format!(
                    "downloaded file is {actual_size} bytes, catalog pins {} bytes",
                    entry.size_bytes
                ),
            ));
        }
        if let Some(expected) = &entry.sha256 {
            if &actual_sha != expected {
                return Err(SpeechError::http(
                    &entry.url,
                    format!("sha256 mismatch: expected {expected}, got {actual_sha}"),
                ));
            }
        }

        // Atomic rename into place (replace a stale file if one exists).
        if let Err(first_err) = fs::rename(&part_path, &final_path) {
            if final_path.exists() {
                fs::remove_file(&final_path).map_err(|e| SpeechError::io(&final_path, &e))?;
                fs::rename(&part_path, &final_path)
                    .map_err(|e| SpeechError::io(&final_path, &e))?;
            } else {
                return Err(SpeechError::io(&final_path, &first_err));
            }
        }

        let installed = InstalledModel {
            id: entry.id.clone(),
            file: entry.filename.clone(),
            sha256: actual_sha,
            size_bytes: actual_size,
            installed_at: utc_now_iso8601(),
            engine: entry.engine.clone(),
            name: entry.name.clone(),
            source_url: entry.url.clone(),
        };
        manifest.models.insert(entry.id.clone(), installed.clone());
        manifest.save(dir)?;
        let _ = fs::remove_file(&marker_path);
        Ok(installed)
    })();

    if result.is_err() {
        let _ = fs::remove_file(&part_path);
        let _ = fs::remove_file(&marker_path);
    }
    result
}

/// Request cancellation of a running download by creating its `<file>.cancel` marker.
///
/// Fails typed when no `.part` file exists for the model id (nothing is downloading).
/// Returns the marker path on success.
pub fn cancel_download(id: &str, dir: &Path) -> Result<PathBuf, SpeechError> {
    let catalog = ModelCatalog::load()?;
    let entry = catalog.get(id).ok_or_else(|| {
        SpeechError::Config(format!(
            "unknown model id {id:?}; run `scarpa-speech models list` to see the catalog"
        ))
    })?;
    validate_filename(&entry.filename)?;
    let part = part_path_for(dir, &entry.filename);
    if !part.is_file() {
        return Err(SpeechError::Config(format!(
            "no download is in progress for model {id:?} (no `.part` file in {})",
            dir.display()
        )));
    }
    let marker = download_marker_path(dir, &entry.filename);
    fs::write(&marker, b"cancel\n").map_err(|e| SpeechError::io(&marker, &e))?;
    Ok(marker)
}
