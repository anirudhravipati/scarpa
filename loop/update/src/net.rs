//! Bounded network/file fetching: caps, connect/response/idle/total timeouts,
//! at most 5 redirects (never to a non-HTTPS URL except loopback HTTP for tests),
//! cooperative cancellation, and streaming artifact download with SHA-256.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::error::{UpdateError, UpdateResult};
use crate::sign::hex_encode;

pub const MAX_REDIRECTS: usize = 5;
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
pub const DEFAULT_RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(100);
pub const DEFAULT_TOTAL_TIMEOUT: Duration = Duration::from_secs(30 * 60);

const READ_CHUNK_BYTES: usize = 64 * 1024;
const USER_AGENT: &str = "scarpa-update/0.1";

#[derive(Debug, Clone)]
pub struct NetworkOptions {
    pub connect_timeout: Duration,
    pub response_timeout: Duration,
    /// Fail typed when no body bytes arrive for this long.
    pub idle_timeout: Duration,
    /// Per-read transport poll interval; cancellation is noticed at least this often.
    pub poll_interval: Duration,
    /// Total wall-clock budget for one fetch/download (`None` disables).
    pub total_timeout: Option<Duration>,
}

impl Default for NetworkOptions {
    fn default() -> Self {
        NetworkOptions {
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            response_timeout: DEFAULT_RESPONSE_TIMEOUT,
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
            poll_interval: DEFAULT_POLL_INTERVAL,
            total_timeout: Some(DEFAULT_TOTAL_TIMEOUT),
        }
    }
}

impl NetworkOptions {
    fn effective_poll(&self) -> Duration {
        self.poll_interval.max(Duration::from_millis(5))
    }
}

/// Cooperative cancellation flag shared with a running fetch/download/apply.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
    pub fn reset(&self) {
        self.flag.store(false, Ordering::SeqCst);
    }
}

/// True when `s` is an http(s) URL rather than a local path.
pub fn is_url(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn host_of(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    if let Some(stripped) = authority.strip_prefix('[') {
        let end = stripped.find(']')?;
        return Some(stripped[..end].to_ascii_lowercase());
    }
    Some(
        authority
            .split(':')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase(),
    )
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

/// Validate a source URL: https anywhere, plain http only on loopback (tests/dev).
pub fn validate_url(url: &str) -> UpdateResult<()> {
    let lower = url.to_ascii_lowercase();
    let scheme = if lower.starts_with("https://") {
        "https"
    } else if lower.starts_with("http://") {
        "http"
    } else {
        return Err(UpdateError::network(
            url,
            "only https:// URLs are allowed (http:// is accepted on loopback only)",
        ));
    };
    let host = host_of(url).ok_or_else(|| UpdateError::network(url, "URL has no valid host"))?;
    if host.is_empty() {
        return Err(UpdateError::network(url, "URL has no host"));
    }
    if scheme == "http" && !is_loopback_host(&host) {
        return Err(UpdateError::network(
            url,
            format!("refusing non-HTTPS URL with host {host:?}"),
        ));
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(UpdateError::network(url, "URL contains whitespace/control characters"));
    }
    Ok(())
}

fn resolve_location(current: &str, location: &str) -> String {
    let loc = location.trim();
    if is_url(loc) {
        return loc.to_string();
    }
    if let Some(rest) = loc.strip_prefix("//") {
        let scheme = if current.to_ascii_lowercase().starts_with("https://") {
            "https:"
        } else {
            "http:"
        };
        return format!("{scheme}//{rest}");
    }
    let (scheme, rest) = match current.split_once("://") {
        Some(v) => v,
        None => return loc.to_string(),
    };
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let origin = format!("{scheme}://{}", &rest[..authority_end]);
    if loc.starts_with('/') {
        format!("{origin}{loc}")
    } else {
        // Relative to the directory of the current path.
        let path = &rest[authority_end..];
        let dir = match path.rfind('/') {
            Some(i) => &path[..=i],
            None => "/",
        };
        format!("{origin}{dir}{loc}")
    }
}

#[allow(deprecated)]
fn build_agent(opts: &NetworkOptions) -> UpdateResult<ureq::Agent> {
    // Install the ring crypto provider once; ureq is built with rustls-no-provider
    // (aws-lc-rs is deliberately not pulled in).
    let _ = rustls::crypto::ring::default_provider().install_default();
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::WebPki)
        .build();
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(None)
        .timeout_connect(Some(opts.connect_timeout))
        .timeout_recv_response(Some(opts.response_timeout))
        .timeout_per_read(Some(opts.effective_poll()))
        .timeout_recv_body(None)
        .max_redirects(0)
        .tls_config(tls)
        .build();
    Ok(ureq::Agent::new_with_config(config))
}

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

/// Follow at most 5 redirects manually so redirect targets are validated (HTTPS
/// required except loopback HTTP) and the count is exact.
fn open_get(
    agent: &ureq::Agent,
    start_url: &str,
    opts: &NetworkOptions,
    cancel: &CancelToken,
) -> UpdateResult<(String, ureq::http::Response<ureq::Body>)> {
    let mut url = start_url.to_string();
    let mut redirects = 0usize;
    loop {
        if cancel.is_cancelled() {
            return Err(UpdateError::Cancelled(format!(
                "request to {url} cancelled"
            )));
        }
        validate_url(&url)?;
        // The per-read poll timeout is short so stalled bodies notice cancellation and
        // idle deadlines promptly; during the request/response-header phase a poll tick
        // can fire before the server responds, so retry the GET within the response
        // timeout budget instead of treating it as a stalled body.
        let call_started = Instant::now();
        let resp = loop {
            if cancel.is_cancelled() {
                return Err(UpdateError::Cancelled(format!(
                    "request to {url} cancelled"
                )));
            }
            match agent.get(&url).header("User-Agent", USER_AGENT).call() {
                Ok(r) => break r,
                Err(ureq::Error::Timeout(ureq::Timeout::PerRead))
                | Err(ureq::Error::Timeout(ureq::Timeout::PerWrite)) => {
                    if call_started.elapsed() >= opts.response_timeout {
                        return Err(UpdateError::Timeout(format!(
                            "request to {url} timed out waiting for response headers ({} ms)",
                            opts.response_timeout.as_millis()
                        )));
                    }
                    continue;
                }
                Err(ureq::Error::Timeout(t)) => {
                    return Err(UpdateError::Timeout(format!(
                        "request to {url} timed out ({t}; connect {} ms / response {} ms)",
                        opts.connect_timeout.as_millis(),
                        opts.response_timeout.as_millis()
                    )));
                }
                Err(e) => {
                    return Err(UpdateError::network(
                        &url,
                        format!("request failed: {e}"),
                    ));
                }
            }
        };
        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            let Some(location) = location else {
                return Err(UpdateError::network(
                    &url,
                    format!("HTTP {status} redirect without a Location header"),
                ));
            };
            if redirects >= MAX_REDIRECTS {
                return Err(UpdateError::network(
                    &url,
                    format!("too many redirects (maximum {MAX_REDIRECTS})"),
                ));
            }
            let next = resolve_location(&url, &location);
            validate_url(&next).map_err(|e| {
                UpdateError::network(
                    &url,
                    format!("refusing redirect to {}: {}", next, e.reason()),
                )
            })?;
            redirects += 1;
            url = next;
            continue;
        }
        return Ok((url, resp));
    }
}

fn check_cancel(cancel: &CancelToken, what: &str, got: u64) -> UpdateResult<()> {
    if cancel.is_cancelled() {
        return Err(UpdateError::Cancelled(format!(
            "{what} cancelled at {got} bytes"
        )));
    }
    Ok(())
}

/// Read a local file with a byte cap.
pub fn read_file_bounded(
    path: &Path,
    max: u64,
    what: &str,
    cancel: &CancelToken,
) -> UpdateResult<Vec<u8>> {
    let meta = std::fs::metadata(path).map_err(|e| UpdateError::io(path, &e))?;
    if !meta.is_file() {
        return Err(UpdateError::io_reason(path, "not a regular file"));
    }
    if meta.len() > max {
        return Err(UpdateError::limit(what, max, meta.len()));
    }
    let mut file = File::open(path).map_err(|e| UpdateError::io(path, &e))?;
    let mut out = Vec::with_capacity(meta.len() as usize);
    let mut buf = [0u8; READ_CHUNK_BYTES];
    loop {
        check_cancel(cancel, what, out.len() as u64)?;
        let n = file.read(&mut buf).map_err(|e| UpdateError::io(path, &e))?;
        if n == 0 {
            break;
        }
        if out.len() as u64 + n as u64 > max {
            return Err(UpdateError::limit(what, max, out.len() as u64 + n as u64));
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

/// Fetch a bounded byte body from an https/loopback-http URL.
pub fn fetch_url_bytes(
    start_url: &str,
    max: u64,
    what: &str,
    opts: &NetworkOptions,
    cancel: &CancelToken,
) -> UpdateResult<Vec<u8>> {
    if cancel.is_cancelled() {
        return Err(UpdateError::Cancelled(format!("{what} fetch cancelled")));
    }
    let agent = build_agent(opts)?;
    let started = Instant::now();
    let (url, mut resp) = open_get(&agent, start_url, opts, cancel)?;
    let status = resp.status().as_u16();
    if !(200..=299).contains(&status) {
        return Err(UpdateError::network(
            &url,
            format!("HTTP {status} while fetching {what}"),
        ));
    }
    if let Some(cl) = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
    {
        if cl > max {
            return Err(UpdateError::limit(what, max, cl));
        }
    }
    let idle = opts.idle_timeout.max(Duration::from_millis(1));
    let total_deadline = opts.total_timeout.map(|d| started + d);
    let mut last_data = Instant::now();
    let mut out = Vec::new();
    let mut buf = [0u8; READ_CHUNK_BYTES];
    let mut reader = resp.body_mut().as_reader();
    loop {
        check_cancel(cancel, what, out.len() as u64)?;
        if last_data.elapsed() >= idle {
            return Err(UpdateError::Timeout(format!(
                "{what} body stalled: no data for {} ms at {} of at most {max} bytes",
                last_data.elapsed().as_millis(),
                out.len()
            )));
        }
        if let Some(deadline) = total_deadline {
            if Instant::now() >= deadline {
                return Err(UpdateError::Timeout(format!(
                    "{what} exceeded the total timeout of {} ms at {} bytes",
                    opts.total_timeout.map(|d| d.as_millis()).unwrap_or(0),
                    out.len()
                )));
            }
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                last_data = Instant::now();
                if out.len() as u64 + n as u64 > max {
                    return Err(UpdateError::limit(what, max, out.len() as u64 + n as u64));
                }
                out.extend_from_slice(&buf[..n]);
            }
            Err(e) if is_read_timeout(&e) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(UpdateError::network(
                    &url,
                    format!("body read failed at {} bytes: {e}", out.len()),
                ))
            }
        }
    }
    Ok(out)
}

/// Fetch a manifest or signature from a URL or local path with a byte cap.
pub fn fetch_source_bytes(
    source: &str,
    max: u64,
    what: &str,
    opts: &NetworkOptions,
    cancel: &CancelToken,
) -> UpdateResult<(Vec<u8>, String)> {
    if is_url(source) {
        let bytes = fetch_url_bytes(source, max, what, opts, cancel)?;
        Ok((bytes, source.to_string()))
    } else {
        let path = Path::new(source);
        let bytes = read_file_bounded(path, max, what, cancel)?;
        Ok((bytes, source.to_string()))
    }
}

/// Stream an artifact URL to `dest`, verifying the server sends exactly
/// `expected_size` bytes (cap) and computing its SHA-256 while writing.
pub fn download_url_to_file(
    start_url: &str,
    dest: &Path,
    expected_size: u64,
    max_size: u64,
    opts: &NetworkOptions,
    cancel: &CancelToken,
) -> UpdateResult<(u64, String)> {
    if expected_size > max_size {
        return Err(UpdateError::limit(
            "artifact bytes",
            max_size,
            expected_size,
        ));
    }
    if cancel.is_cancelled() {
        return Err(UpdateError::Cancelled("artifact download cancelled".to_string()));
    }
    let agent = build_agent(opts)?;
    let started = Instant::now();
    let (url, mut resp) = open_get(&agent, start_url, opts, cancel)?;
    let status = resp.status().as_u16();
    if !(200..=299).contains(&status) {
        return Err(UpdateError::network(
            &url,
            format!("HTTP {status} while downloading artifact"),
        ));
    }
    if let Some(cl) = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
    {
        if cl != expected_size {
            return Err(UpdateError::SizeMismatch {
                subject: url.clone(),
                expected: expected_size,
                got: cl,
            });
        }
    }
    let mut file = File::create(dest).map_err(|e| UpdateError::io(dest, &e))?;
    let mut hasher = Sha256::new();
    let idle = opts.idle_timeout.max(Duration::from_millis(1));
    let total_deadline = opts.total_timeout.map(|d| started + d);
    let mut last_data = Instant::now();
    let mut downloaded = 0u64;
    let mut buf = [0u8; READ_CHUNK_BYTES];
    let mut reader = resp.body_mut().as_reader();
    loop {
        check_cancel(cancel, "artifact download", downloaded)?;
        if last_data.elapsed() >= idle {
            return Err(UpdateError::Timeout(format!(
                "artifact download stalled: no data for {} ms at {downloaded} of {expected_size} bytes",
                last_data.elapsed().as_millis()
            )));
        }
        if let Some(deadline) = total_deadline {
            if Instant::now() >= deadline {
                return Err(UpdateError::Timeout(format!(
                    "artifact download exceeded the total timeout of {} ms at {downloaded} of {expected_size} bytes",
                    opts.total_timeout.map(|d| d.as_millis()).unwrap_or(0)
                )));
            }
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                last_data = Instant::now();
                let got = downloaded + n as u64;
                if got > expected_size || got > max_size {
                    return Err(UpdateError::SizeMismatch {
                        subject: url.clone(),
                        expected: expected_size,
                        got,
                    });
                }
                file.write_all(&buf[..n]).map_err(|e| UpdateError::io(dest, &e))?;
                hasher.update(&buf[..n]);
                downloaded = got;
            }
            Err(e) if is_read_timeout(&e) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(UpdateError::network(
                    &url,
                    format!("artifact download interrupted at {downloaded} bytes: {e}"),
                ))
            }
        }
    }
    file.flush().map_err(|e| UpdateError::io(dest, &e))?;
    file.sync_all().map_err(|e| UpdateError::io(dest, &e))?;
    if downloaded != expected_size {
        return Err(UpdateError::SizeMismatch {
            subject: url.clone(),
            expected: expected_size,
            got: downloaded,
        });
    }
    Ok((downloaded, hex_encode(&hasher.finalize())))
}

/// Download an artifact from a URL or local file path with the same size/checksum
/// guarantees. Returns `(bytes, sha256_hex)`.
pub fn download_source_to_file(
    source: &str,
    dest: &Path,
    expected_size: u64,
    max_size: u64,
    opts: &NetworkOptions,
    cancel: &CancelToken,
) -> UpdateResult<(u64, String)> {
    if is_url(source) {
        download_url_to_file(source, dest, expected_size, max_size, opts, cancel)
    } else {
        let path = Path::new(source);
        let bytes = read_file_bounded(path, max_size, "artifact bytes", cancel)?;
        if bytes.len() as u64 != expected_size {
            return Err(UpdateError::SizeMismatch {
                subject: source.to_string(),
                expected: expected_size,
                got: bytes.len() as u64,
            });
        }
        let digest = Sha256::digest(&bytes);
        let mut file = File::create(dest).map_err(|e| UpdateError::io(dest, &e))?;
        file.write_all(&bytes).map_err(|e| UpdateError::io(dest, &e))?;
        file.sync_all().map_err(|e| UpdateError::io(dest, &e))?;
        Ok((bytes.len() as u64, hex_encode(&digest)))
    }
}
