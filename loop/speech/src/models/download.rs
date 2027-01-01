//! Streaming model download manager: `.part` file, progress callbacks, cancellation,
//! HTTP Range resume, SHA-256 / ETag verification, atomic rename, bounded cleanup.
//!
//! Bounded network waits: connect, response-header and per-read transport timeouts are
//! always set ([`DownloadOptions`]); the body is read in a loop with a short per-read poll
//! interval so cancellation (token, `.cancel` marker, Ctrl+C) is noticed promptly even when
//! a server stalls after sending headers. A stalled body fails typed
//! ([`SpeechError::Timeout`]) after `idle_timeout` without new data, and an optional total
//! body budget bounds trickling servers.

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

/// Default TCP/TLS connect timeout for a download request.
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// Default timeout for receiving response headers.
pub const DEFAULT_RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
/// Default idle timeout: maximum time without body bytes before a download is declared
/// stalled ([`SpeechError::Timeout`]).
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
/// Default per-read transport poll interval (also the worst-case cancel latency while a
/// read is blocked in a stalled body).
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(200);
/// Default total body budget (30 minutes) for one download; guards against servers that
/// trickle a byte at a time forever.
pub const DEFAULT_MAX_TOTAL_DURATION: Duration = Duration::from_secs(30 * 60);

/// Timeout and polling configuration for [`download_entry_with_options`] /
/// [`download_with_options`].
#[derive(Debug, Clone)]
pub struct DownloadOptions {
    pub connect_timeout: Duration,
    pub response_timeout: Duration,
    /// Fail typed [`SpeechError::Timeout`] when no body bytes arrive for this long.
    pub idle_timeout: Duration,
    /// Per-read socket poll interval; cancel token / marker are checked at least this often
    /// while a read is blocked.
    pub poll_interval: Duration,
    /// Optional total body budget from response headers to last byte (`None` disables the
    /// total budget; idle timeout still applies).
    pub max_total_duration: Option<Duration>,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        DownloadOptions {
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            response_timeout: DEFAULT_RESPONSE_TIMEOUT,
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
            poll_interval: DEFAULT_POLL_INTERVAL,
            max_total_duration: Some(DEFAULT_MAX_TOTAL_DURATION),
        }
    }
}

impl DownloadOptions {
    fn effective_poll(&self) -> Duration {
        self.poll_interval.max(Duration::from_millis(5))
    }

    fn effective_idle(&self) -> Duration {
        self.idle_timeout.max(Duration::from_millis(1))
    }
}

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

#[allow(deprecated)] // ring `default_provider()` is deprecated only for lacking post-quantum
// kx groups; ring keeps the build free of OpenSSL/aws-lc and matches the relay provider.
fn rustls_ring_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn build_agent(opts: &DownloadOptions, https_only: bool) -> ureq::Agent {
    // rustls + Mozilla webpki roots with the ring provider: no OpenSSL / platform TLS
    // stack required on any OS. The provider is configured explicitly so no process-wide
    // default installation is needed.
    let provider = std::sync::Arc::new(rustls_ring_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(provider)
        .build();
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        // HTTPS catalog URLs may redirect only to HTTPS (no downgrade to plain http);
        // loopback http fixtures stay allowed for tests.
        .https_only(https_only)
        .timeout_global(None)
        .timeout_connect(Some(opts.connect_timeout))
        .timeout_recv_response(Some(opts.response_timeout))
        // Per-read transport poll timeout: a stalled read returns a timeout error so the
        // read loop can check cancellation / idle deadline, then retry reading.
        .timeout_per_read(Some(opts.effective_poll()))
        .timeout_recv_body(None)
        .max_redirects(10)
        .tls_config(tls)
        .build();
    ureq::Agent::new_with_config(config)
}

/// True when a body-read error is a transport timeout (poll tick) rather than a broken
/// connection.
fn is_read_timeout(err: &std::io::Error) -> bool {
    if matches!(
        err.kind(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
    ) {
        return true;
    }
    err.get_ref()
        .and_then(|inner| inner.downcast_ref::<ureq::Error>())
        .map(|e| matches!(e, ureq::Error::Timeout(_)))
        .unwrap_or(false)
}

fn normalize_etag(etag: &str) -> String {
    let t = etag.trim();
    let t = t.strip_prefix("W/").unwrap_or(t).trim();
    t.trim_matches('"').to_ascii_lowercase()
}

fn etag_matches(server: &str, pinned: &str) -> bool {
    normalize_etag(server) == normalize_etag(pinned)
}

/// Download a catalog model by id into `dir` with default [`DownloadOptions`].
pub fn download(
    id: &str,
    dir: &Path,
    progress_cb: &mut dyn FnMut(&DownloadProgress),
    cancel: &CancelToken,
) -> Result<InstalledModel, SpeechError> {
    download_with_options(id, dir, &DownloadOptions::default(), progress_cb, cancel)
}

/// Download a catalog model by id into `dir` with explicit timeout options.
pub fn download_with_options(
    id: &str,
    dir: &Path,
    options: &DownloadOptions,
    progress_cb: &mut dyn FnMut(&DownloadProgress),
    cancel: &CancelToken,
) -> Result<InstalledModel, SpeechError> {
    let catalog = ModelCatalog::load()?;
    let entry = catalog.get(id).ok_or_else(|| {
        SpeechError::Config(format!(
            "unknown model id {id:?}; run `scarpa-speech models list` to see the catalog"
        ))
    })?;
    download_entry_with_options(entry, dir, options, progress_cb, cancel)
}

/// Verify that an already-installed file matches `entry` (size + pinned SHA-256).
/// Entries pinned only by ETag (no SHA-256) never take this shortcut: they are always
/// downloaded again so the ETag and byte count are verified against the server and the
/// actual SHA-256 is recomputed and recorded.
fn already_installed(
    entry: &ModelEntry,
    manifest: &InstalledManifest,
    dir: &Path,
) -> Result<Option<InstalledModel>, SpeechError> {
    let Some(expected) = entry.sha256.as_deref() else {
        return Ok(None);
    };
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
    let (actual, _) = sha256_file(&path)?;
    if actual != expected {
        return Ok(None);
    }
    Ok(Some(existing.clone()))
}

/// Download one catalog entry into `dir` with default [`DownloadOptions`].
pub fn download_entry(
    entry: &ModelEntry,
    dir: &Path,
    progress_cb: &mut dyn FnMut(&DownloadProgress),
    cancel: &CancelToken,
) -> Result<InstalledModel, SpeechError> {
    download_entry_with_options(entry, dir, &DownloadOptions::default(), progress_cb, cancel)
}

/// Download one catalog entry into `dir`:
///
/// 1. Validate the entry (safe filename, URL https or exact loopback http, SHA-256 or ETag
///    pinned; unpinned refused). Load manifest (corrupt fails before any network call).
/// 2. If already installed with the same file/size and matching pinned SHA-256 → return the
///    existing manifest entry without touching the network (progress: one `Started` event at
///    100 %). ETag-only entries do not take this shortcut (they re-download and verify).
/// 3. Stream to `<filename>.part` with a 64 KiB read loop using `ureq` (bounded connect,
///    response-header and per-read timeouts; see [`DownloadOptions`]). Leftover `.part`
///    from a killed process → `Range: bytes=<n>-` (SHA-256-pinned entries only); 206
///    appends, 200 restarts from zero, 416 accepted only when the part is already the full
///    pinned size; a part larger than the pinned size is discarded. Content-Length must
///    equal remaining pinned bytes; more bytes than pinned aborts. Each blocking read waits
///    at most `poll_interval`, so cancel token / cancel marker are checked promptly even on
///    a stalled body; no body data for `idle_timeout` → typed [`SpeechError::Timeout`]; an
///    optional total body budget bounds trickling servers.
/// 4. Progress events: `Started` (with resume offset), `Downloading` after every 64 KiB
///    written (`downloaded_bytes`, `total_bytes`, `percent`, `bytes_per_sec`, `elapsed_ms`),
///    `Verifying` before hashing.
/// 5. Verify byte count and SHA-256; if no SHA-256 is pinned, the server ETag must match the
///    pinned ETag (quotes/weak prefix/case normalised) before streaming, and the actual
///    SHA-256 is still computed and recorded. Mismatch → typed `Http` error.
/// 6. Atomic rename `.part` → `<file>` (replaces a stale file), update manifest with actual
///    SHA-256/size/UTC timestamp, remove marker. Downloads **do not** auto-activate a model;
///    `set-active <id>` (requires installed + file present with recorded size).
/// 7. Any failure/cancel/timeout removes `.part` and the cancel marker (no partial files
///    left).
pub fn download_entry_with_options(
    entry: &ModelEntry,
    dir: &Path,
    options: &DownloadOptions,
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
    let idle_timeout = options.effective_idle();
    let total_budget = options.max_total_duration;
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
        // A leftover part larger than the pinned file cannot be resumed. ETag-only entries
        // (no pinned SHA-256) never resume: a fresh request is needed so the ETag is
        // verified against the server.
        if offset > entry.size_bytes || (entry.sha256.is_none() && offset > 0) {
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
            let agent = build_agent(options, entry.url.starts_with("https://"));
            let mut request = agent
                .get(&entry.url)
                .header("User-Agent", "scarpa-speech/0.1");
            if offset > 0 {
                request = request.header("Range", &format!("bytes={offset}-"));
            }
            let mut resp = request.call().map_err(|e| match &e {
                ureq::Error::Timeout(_) => SpeechError::Timeout(format!(
                    "download request timed out (connect {} ms / response {} ms): {e}",
                    options.connect_timeout.as_millis(),
                    options.response_timeout.as_millis()
                )),
                _ => SpeechError::http(&entry.url, format!("download request failed: {e}")),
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
                let body_started = Instant::now();
                let total_deadline = total_budget.map(|d| body_started + d);
                let mut last_data = Instant::now();
                loop {
                    // Checked at least every poll_interval even while a read is blocked in
                    // a stalled body (per-read timeout returns control here).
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
                    if last_data.elapsed() >= idle_timeout {
                        return Err(SpeechError::Timeout(format!(
                            "download stalled: no data for {} ms at {downloaded} of {} bytes",
                            last_data.elapsed().as_millis(),
                            entry.size_bytes
                        )));
                    }
                    if let Some(deadline) = total_deadline {
                        if Instant::now() >= deadline {
                            return Err(SpeechError::Timeout(format!(
                                "download exceeded the total body budget of {} ms at {downloaded} of {} bytes",
                                total_budget.map(|d| d.as_millis()).unwrap_or(0),
                                entry.size_bytes
                            )));
                        }
                    }
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            last_data = Instant::now();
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
                        Err(e) if is_read_timeout(&e) => {
                            // Poll tick: loop checks cancel, marker, idle and total budgets.
                            continue;
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(e) => {
                            return Err(SpeechError::http(
                                &entry.url,
                                format!("download interrupted at {downloaded} bytes: {e}"),
                            ))
                        }
                    }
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

        // Atomic rename into place (std::fs::rename replaces an existing file on Windows
        // via MoveFileEx with MOVEFILE_REPLACE_EXISTING, and on Unix via rename(2)).
        fs::rename(&part_path, &final_path).map_err(|e| SpeechError::io(&final_path, &e))?;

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
