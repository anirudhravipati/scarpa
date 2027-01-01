//! Download manager tests against a local loopback HTTP fixture server (no external
//! network, tiny files): progress events, SHA-256 / ETag verification, cancel token and
//! cancel marker, Range resume, cleanup on every failure, installed manifest, active
//! selection, removal, disk usage, path confinement.

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use scarpa_speech::models::store::{format_unix_utc, InstalledManifest};
use scarpa_speech::models::{
    cancel_download, disk_usage, download, download_entry, download_entry_with_options,
    download_marker_path, list_installed, part_path_for, remove_installed, resolve_active_model,
    resolve_model, set_active, sha256_file, verify_installed, CancelToken, DownloadOptions,
    DownloadPhase, DownloadProgress, InstalledModel, ModelEntry,
};
use scarpa_speech::SpeechError;
use sha2::{Digest, Sha256};
use tempfile::tempdir;

// ---------------------------------------------------------------------------
// Local fixture HTTP server
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct ServerOpts {
    body: Vec<u8>,
    support_range: bool,
    etag: Option<String>,
    status_override: Option<u16>,
    /// Send response headers + Content-Length of the full body, write `prefix` bytes, then
    /// stall (holding the connection open) for the given duration or until the server stops.
    stall_after: Option<(usize, Duration)>,
    /// Send headers for the full body, then trickle `total` bytes in `chunk`-sized pieces
    /// every `interval` (slow but never idle) until done or the server stops.
    trickle: Option<(usize, usize, Duration)>,
    /// Accept the connection, read the request, then close it without sending any response
    /// (transport failure against a still-bound ephemeral port; no port-reuse race).
    close_without_response: bool,
}

impl ServerOpts {
    fn new(body: Vec<u8>) -> Self {
        ServerOpts {
            body,
            support_range: true,
            etag: None,
            status_override: None,
            stall_after: None,
            trickle: None,
            close_without_response: false,
        }
    }

    fn with_stall(mut self, prefix: usize, stall: Duration) -> Self {
        self.stall_after = Some((prefix, stall));
        self
    }

    fn with_trickle(mut self, total: usize, chunk: usize, interval: Duration) -> Self {
        self.trickle = Some((total, chunk, interval));
        self
    }

    fn with_close_without_response(mut self) -> Self {
        self.close_without_response = true;
        self
    }
}

struct TestServer {
    addr: SocketAddr,
    hits: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl TestServer {
    fn start(opts: ServerOpts) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback test server");
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let hits: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let hits_thread = hits.clone();
        let stop_thread = stop.clone();
        let join = thread::spawn(move || {
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        // Accepted sockets inherit non-blocking mode on Windows; blocking
                        // writes are required so large fixture bodies are fully sent.
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        handle_connection(&mut stream, &opts, &hits_thread, &stop_thread);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        TestServer {
            addr,
            hits,
            stop,
            join: Some(join),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }

    fn hits(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn handle_connection(
    stream: &mut TcpStream,
    opts: &ServerOpts,
    hits: &Arc<Mutex<Vec<String>>>,
    stop: &Arc<AtomicBool>,
) {
    let mut request = Vec::new();
    let mut buf = [0u8; 1024];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                request.extend_from_slice(&buf[..n]);
                if request.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
                if request.len() > 16 * 1024 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&request);
    let request_line = text.lines().next().unwrap_or("").trim().to_string();
    let mut range_start: Option<usize> = None;
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("range:") {
            let rest = rest.trim();
            if let Some(bytes) = rest.strip_prefix("bytes=") {
                if let Some(start) = bytes.strip_suffix('-') {
                    range_start = start.trim().parse::<usize>().ok();
                }
            }
        }
    }
    hits.lock().unwrap().push(format!(
        "{request_line} | range={:?}",
        range_start
    ));

    // Close immediately after reading the request without writing any response. The
    // listener stays bound to its ephemeral port for the whole test, so this exercises a
    // typed transport failure without the bind-then-drop port-reuse race.
    if opts.close_without_response {
        return;
    }

    let respond = |stream: &mut TcpStream, status: &str, headers: &str, body: &[u8]| {
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body);
        let _ = stream.flush();
    };

    if let Some(code) = opts.status_override {
        respond(stream, &format!("{code} Test"), "", b"");
        return;
    }
    let etag_header = match &opts.etag {
        Some(e) => format!("ETag: {e}\r\n"),
        None => String::new(),
    };
    let total = opts.body.len();

    // Stall: headers + full Content-Length, a prefix of the body, then nothing while the
    // connection stays open (stop-aware sleep so tests tear down quickly).
    if let Some((prefix, stall)) = opts.stall_after {
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\nAccept-Ranges: none\r\n{etag_header}\r\n"
        );
        let _ = stream.write_all(head.as_bytes());
        let n = prefix.min(total);
        let _ = stream.write_all(&opts.body[..n]);
        let _ = stream.flush();
        let start = Instant::now();
        while !stop.load(Ordering::SeqCst) && start.elapsed() < stall {
            thread::sleep(Duration::from_millis(10));
        }
        return;
    }
    // Trickle: headers + full Content-Length, then slow chunks that never go idle long.
    if let Some((trickle_total, chunk, interval)) = opts.trickle {
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\nAccept-Ranges: none\r\n{etag_header}\r\n"
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.flush();
        let send_total = trickle_total.min(total);
        let mut sent = 0usize;
        while sent < send_total && !stop.load(Ordering::SeqCst) {
            let n = chunk.max(1).min(send_total - sent);
            if stream.write_all(&opts.body[sent..sent + n]).is_err() {
                return;
            }
            let _ = stream.flush();
            sent += n;
            let chunk_start = Instant::now();
            while !stop.load(Ordering::SeqCst) && chunk_start.elapsed() < interval {
                thread::sleep(Duration::from_millis(5));
            }
        }
        // Keep the connection open (no more bytes, below Content-Length) until stop so the
        // client's total-budget timeout (not an EOF) is what ends the download.
        while !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(10));
        }
        return;
    }

    if let Some(start) = range_start {
        if opts.support_range {
            if start >= total {
                let headers = format!("Content-Range: bytes */{total}\r\n{etag_header}");
                respond(stream, "416 Range Not Satisfiable", &headers, b"");
                return;
            }
            let headers = format!(
                "Content-Range: bytes {start}-{}/{total}\r\nAccept-Ranges: bytes\r\n{etag_header}",
                total - 1
            );
            respond(stream, "206 Partial Content", &headers, &opts.body[start..]);
            return;
        }
        // support_range == false: ignore the Range header, answer 200 full body.
    }
    let headers = format!("Accept-Ranges: none\r\n{etag_header}");
    respond(stream, "200 OK", &headers, &opts.body);
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn fixture(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| ((i * 31 + 7 + seed as usize) % 251) as u8)
        .collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[allow(clippy::too_many_arguments)]
fn fake_entry(
    id: &str,
    filename: &str,
    url: &str,
    size_bytes: u64,
    sha256: Option<&str>,
    etag: Option<&str>,
) -> ModelEntry {
    ModelEntry {
        id: id.to_string(),
        name: format!("Test {id}"),
        engine: "transcribe.cpp".to_string(),
        filename: filename.to_string(),
        repo: "handy-computer/test-gguf".to_string(),
        revision: "0123456789abcdef0123456789abcdef01234567".to_string(),
        url: url.to_string(),
        sha256: sha256.map(|s| s.to_string()),
        etag: etag.map(|s| s.to_string()),
        size_bytes,
        quant: "Q8_0".to_string(),
        languages: vec!["en".to_string()],
        language_note: "English".to_string(),
        streaming: false,
        punctuation: true,
        itn: false,
        speed_note: "test".to_string(),
        licence: "MIT".to_string(),
        licence_url: "https://example.com/licence".to_string(),
        attribution: "test fixture".to_string(),
        recommended: false,
        recommended_for: String::new(),
        notes: "fixture".to_string(),
        verified: false,
        verified_at: "2027-01-01".to_string(),
    }
}

fn collect_progress(
    entry: &ModelEntry,
    dir: &Path,
    cancel: &CancelToken,
) -> (
    Result<InstalledModel, SpeechError>,
    Vec<DownloadProgress>,
) {
    let mut events: Vec<DownloadProgress> = Vec::new();
    let mut cb = |p: &DownloadProgress| events.push(p.clone());
    let result = download_entry(entry, dir, &mut cb, cancel);
    (result, events)
}

fn assert_no_leftovers(dir: &Path, filename: &str) {
    assert!(!dir.join(filename).exists(), "final file must not exist after failure");
    assert!(!part_path_for(dir, filename).exists(), ".part must be removed");
    assert!(
        !download_marker_path(dir, filename).exists(),
        "cancel marker must be removed"
    );
    let manifest = InstalledManifest::load(dir).unwrap();
    assert!(manifest.models.is_empty(), "manifest must have no entry after failure");
}

// ---------------------------------------------------------------------------
// Successful download
// ---------------------------------------------------------------------------

#[test]
fn download_fixture_verifies_sha_and_installs_with_progress() {
    let body = fixture(200_000, 1);
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let dir = tempdir().unwrap();
    let dir = dir.path().join("models");
    let entry = fake_entry(
        "fixture-model",
        "fixture-model-q8.gguf",
        &server.url("/fixture-model-q8.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let cancel = CancelToken::new();
    let (result, events) = collect_progress(&entry, &dir, &cancel);
    let installed = result.expect("download must succeed");
    assert_eq!(installed.id, "fixture-model");
    assert_eq!(installed.file, "fixture-model-q8.gguf");
    assert_eq!(installed.sha256, sha256_hex(&body));
    assert_eq!(installed.size_bytes, body.len() as u64);
    assert_eq!(installed.engine, "transcribe.cpp");
    assert_eq!(installed.source_url, entry.url);
    assert!(installed.installed_at.ends_with('Z') && installed.installed_at.len() == 20);

    // File contents, no .part, manifest recorded.
    let final_path = dir.join("fixture-model-q8.gguf");
    assert_eq!(std::fs::read(&final_path).unwrap(), body);
    assert!(!part_path_for(&dir, "fixture-model-q8.gguf").exists());
    assert!(dir.join("installed.json").is_file());
    let manifest = InstalledManifest::load(&dir).unwrap();
    assert!(manifest.active.is_none(), "download must not silently activate");
    assert_eq!(manifest.models.get("fixture-model"), Some(&installed));

    // Progress: started at 0, monotonic download events, final at total, verifying, all sane.
    assert_eq!(events.first().unwrap().phase, DownloadPhase::Started);
    assert_eq!(events.first().unwrap().downloaded_bytes, 0);
    assert_eq!(events.first().unwrap().total_bytes, body.len() as u64);
    let downloads: Vec<&DownloadProgress> = events
        .iter()
        .filter(|e| e.phase == DownloadPhase::Downloading)
        .collect();
    assert!(!downloads.is_empty());
    for w in downloads.windows(2) {
        assert!(w[1].downloaded_bytes > w[0].downloaded_bytes);
        assert!(w[1].percent >= w[0].percent);
    }
    let last = downloads.last().unwrap();
    assert_eq!(last.downloaded_bytes, body.len() as u64);
    assert!((last.percent - 100.0).abs() < 1e-9);
    assert!(events.iter().any(|e| e.phase == DownloadPhase::Verifying));
    for e in &events {
        assert!(e.percent >= 0.0 && e.percent <= 100.0);
        assert!(e.elapsed_ms <= 60_000);
        assert_eq!(e.id, "fixture-model");
    }
    assert_eq!(server.hits().len(), 1);

    // Library helpers: resolve, verify, active selection, list, disk usage.
    assert_eq!(resolve_model("fixture-model", &dir).unwrap(), final_path);
    let verified = verify_installed(&dir, "fixture-model").unwrap();
    assert_eq!(verified, installed);
    let listed = list_installed(&dir).unwrap();
    assert_eq!(listed, vec![installed.clone()]);
    let used = disk_usage(&dir).unwrap();
    assert!(used >= body.len() as u64);
    assert_eq!(used, body.len() as u64 + std::fs::metadata(dir.join("installed.json")).unwrap().len());
    assert!(resolve_active_model(&dir).unwrap().is_none());

    let active = set_active(&dir, "fixture-model").unwrap();
    assert_eq!(active.id, "fixture-model");
    let (active_id, active_path) = resolve_active_model(&dir).unwrap().unwrap();
    assert_eq!(active_id, "fixture-model");
    assert_eq!(active_path, final_path);
    assert_eq!(InstalledManifest::load(&dir).unwrap().active.as_deref(), Some("fixture-model"));

    // Second download is idempotent and does not touch the network.
    let hits_before = server.hits().len();
    let (again, events2) = collect_progress(&entry, &dir, &cancel);
    let again = again.expect("already-installed download returns the existing entry");
    assert_eq!(again, installed);
    assert_eq!(server.hits().len(), hits_before, "no network call for an installed model");
    assert!(events2.iter().all(|e| e.phase == DownloadPhase::Started));
    assert_eq!(events2[0].downloaded_bytes, body.len() as u64);

    // Remove: file + manifest entry gone, active cleared.
    let removed = remove_installed(&dir, "fixture-model").unwrap();
    assert_eq!(removed.id, "fixture-model");
    assert!(!final_path.exists());
    assert!(list_installed(&dir).unwrap().is_empty());
    assert!(resolve_active_model(&dir).unwrap().is_none());
    match resolve_model("fixture-model", &dir) {
        Err(SpeechError::Config(r)) => assert!(r.contains("not installed")),
        other => panic!("expected Config error, got {other:?}"),
    }
    match remove_installed(&dir, "fixture-model") {
        Err(SpeechError::Config(r)) => assert!(r.contains("not installed")),
        other => panic!("expected Config error, got {other:?}"),
    }
    // Install dir has only installed.json left (0 model bytes).
    assert_eq!(disk_usage(&dir).unwrap(), std::fs::metadata(dir.join("installed.json")).unwrap().len());
}

#[test]
fn download_by_catalog_id_rejects_unknown_id() {
    let dir = tempdir().unwrap();
    let cancel = CancelToken::new();
    let mut cb = |_: &DownloadProgress| {};
    match download("not-a-real-model", dir.path(), &mut cb, &cancel) {
        Err(SpeechError::Config(r)) => assert!(r.contains("unknown model id")),
        other => panic!("expected Config error, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Failures and cleanup
// ---------------------------------------------------------------------------

#[test]
fn sha256_mismatch_fails_typed_and_removes_partial() {
    let body = fixture(100_000, 2);
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let dir = tempdir().unwrap();
    let wrong = "f".repeat(64);
    let entry = fake_entry(
        "badhash",
        "badhash.gguf",
        &server.url("/badhash.gguf"),
        body.len() as u64,
        Some(&wrong),
        None,
    );
    let cancel = CancelToken::new();
    let (result, events) = collect_progress(&entry, dir.path(), &cancel);
    match result {
        Err(SpeechError::Http { url, reason }) => {
            assert_eq!(url, entry.url);
            assert!(reason.contains("sha256 mismatch"), "reason: {reason}");
            assert!(reason.contains(&wrong));
            assert!(reason.contains(&sha256_hex(&body)));
        }
        other => panic!("expected Http sha256 error, got {:?}", other.err()),
    }
    assert_no_leftovers(dir.path(), "badhash.gguf");
    assert_eq!(disk_usage(dir.path()).unwrap(), 0);
    assert!(events.iter().any(|e| e.phase == DownloadPhase::Verifying));
}

#[test]
fn server_size_disagreement_fails_typed_without_leftovers() {
    let body = fixture(50_000, 3);
    // (a) Catalog pins fewer bytes than the server sends: Content-Length mismatch.
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "small-pin",
        "small-pin.gguf",
        &server.url("/small-pin.gguf"),
        40_000,
        Some(&sha256_hex(&body[..40_000])),
        None,
    );
    let cancel = CancelToken::new();
    let (result, _) = collect_progress(&entry, dir.path(), &cancel);
    match result {
        Err(SpeechError::Http { reason, .. }) => assert!(reason.contains("server reports"), "{reason}"),
        other => panic!("expected Http error, got {other:?}"),
    }
    assert_no_leftovers(dir.path(), "small-pin.gguf");

    // (b) Catalog pins more bytes than the server sends: Content-Length disagreement.
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "big-pin",
        "big-pin.gguf",
        &server.url("/big-pin.gguf"),
        60_000,
        Some(&"a".repeat(64)),
        None,
    );
    let (result, _) = collect_progress(&entry, dir.path(), &cancel);
    match result {
        Err(SpeechError::Http { reason, .. }) => {
            assert!(reason.contains("server reports 50000 bytes"), "{reason}")
        }
        other => panic!("expected Http error, got {other:?}"),
    }
    assert_no_leftovers(dir.path(), "big-pin.gguf");

    // (c) A server that streams fewer bytes than its Content-Length promises (cut off
    // mid-body) is an incomplete download.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n",
            );
            let _ = stream.write_all(&[7u8; 300]);
            let _ = stream.flush();
        }
    });
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "truncated",
        "truncated.gguf",
        &format!("http://{addr}/truncated.gguf"),
        1000,
        Some(&"a".repeat(64)),
        None,
    );
    let (result, _) = collect_progress(&entry, dir.path(), &cancel);
    match result {
        Err(e) => {
            let text = e.reason();
            assert!(
                text.contains("incomplete download") || text.contains("interrupted"),
                "expected incomplete/interrupted reason, got {text}"
            );
        }
        Ok(other) => panic!("expected truncated download to fail, got {other:?}"),
    }
    assert_no_leftovers(dir.path(), "truncated.gguf");
    let _ = handle.join();
}

#[test]
fn http_error_status_is_typed_and_cleans_up() {
    let body = fixture(1000, 4);
    let mut opts = ServerOpts::new(body.clone());
    opts.status_override = Some(404);
    let server = TestServer::start(opts);
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "missing",
        "missing.gguf",
        &server.url("/missing.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let cancel = CancelToken::new();
    let (result, _) = collect_progress(&entry, dir.path(), &cancel);
    match result {
        Err(SpeechError::Http { reason, .. }) => assert!(reason.contains("HTTP 404"), "{reason}"),
        other => panic!("expected Http error, got {other:?}"),
    }
    assert_no_leftovers(dir.path(), "missing.gguf");
}

#[test]
fn server_closing_without_response_is_typed_http_error() {
    // An ephemeral-port fixture listener that accepts the request and closes the connection
    // without sending a response. The listener stays bound for the whole test, so there is
    // no bind-then-drop window where a parallel test's server could take the same port
    // (the previous fixed-port probe could hit another test's fixture and see its body).
    let server = TestServer::start(
        ServerOpts::new(fixture(1000, 29)).with_close_without_response(),
    );
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "unreachable",
        "unreachable.gguf",
        &server.url("/u.gguf"),
        1000,
        Some(&"a".repeat(64)),
        None,
    );
    let cancel = CancelToken::new();
    let (result, _) = collect_progress(&entry, dir.path(), &cancel);
    match result {
        Err(SpeechError::Http { url, reason }) => {
            assert_eq!(url, entry.url);
            assert!(reason.contains("request failed"), "{reason}");
        }
        other => panic!("expected Http error, got {other:?}"),
    }
    // The request reached the fixture (so the failure was the closed connection, not a
    // driver/config short-circuit) and no partial files remain.
    assert_eq!(server.hits().len(), 1, "request should have reached the fixture server");
    assert_no_leftovers(dir.path(), "unreachable.gguf");
}

#[test]
fn entry_without_hash_or_etag_is_refused_before_any_network_call() {
    let body = fixture(1000, 5);
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "unpinned",
        "unpinned.gguf",
        &server.url("/unpinned.gguf"),
        body.len() as u64,
        None,
        None,
    );
    let cancel = CancelToken::new();
    let (result, events) = collect_progress(&entry, dir.path(), &cancel);
    match result {
        Err(SpeechError::Config(r)) => assert!(r.contains("neither sha256 nor etag"), "{r}"),
        other => panic!("expected Config error, got {other:?}"),
    }
    assert!(events.is_empty());
    assert!(server.hits().is_empty());
    assert_no_leftovers(dir.path(), "unpinned.gguf");
}

#[test]
fn unsafe_filename_and_bad_url_entries_are_refused() {
    let body = fixture(1000, 6);
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let dir = tempdir().unwrap();
    let cancel = CancelToken::new();
    let mut cb = |_: &DownloadProgress| {};

    let traversal = fake_entry(
        "traversal",
        "../escape.gguf",
        &server.url("/escape.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    match download_entry(&traversal, dir.path(), &mut cb, &cancel) {
        Err(SpeechError::Config(r)) => assert!(r.contains("unsafe model filename"), "{r}"),
        other => panic!("expected Config error, got {other:?}"),
    }
    assert!(!dir.path().join("..").join("escape.gguf").exists());
    assert!(server.hits().is_empty());

    let bad_url = fake_entry(
        "badurl",
        "ok.gguf",
        "ftp://127.0.0.1/ok.gguf",
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    assert!(matches!(
        download_entry(&bad_url, dir.path(), &mut cb, &cancel),
        Err(SpeechError::Config(_))
    ));
    assert_no_leftovers(dir.path(), "ok.gguf");
}

#[test]
fn corrupt_installed_manifest_is_a_typed_error() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("installed.json"), b"{not valid json").unwrap();
    match InstalledManifest::load(dir.path()) {
        Err(SpeechError::Model { path, reason }) => {
            assert!(path.ends_with("installed.json"));
            assert!(reason.contains("corrupt"));
        }
        other => panic!("expected Model error, got {other:?}"),
    }
    let body = fixture(100, 7);
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let entry = fake_entry(
        "any",
        "any.gguf",
        &server.url("/any.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let cancel = CancelToken::new();
    let (result, _) = collect_progress(&entry, dir.path(), &cancel);
    assert!(matches!(result, Err(SpeechError::Model { .. })));
    assert!(server.hits().is_empty(), "corrupt manifest fails before any download");
    // Wrong schema is also typed.
    std::fs::write(
        dir.path().join("installed.json"),
        br#"{"schema":"scarpa.models/999","active":null,"models":{}}"#,
    )
    .unwrap();
    match InstalledManifest::load(dir.path()) {
        Err(SpeechError::Model { reason, .. }) => assert!(reason.contains("schema")),
        other => panic!("expected Model error, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Cancel
// ---------------------------------------------------------------------------

#[test]
fn cancel_via_token_removes_partial_file() {
    let body = fixture(500_000, 8);
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "cancelled",
        "cancelled.gguf",
        &server.url("/cancelled.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let cancel = CancelToken::new();
    let mut events = Vec::new();
    let mut cb = |p: &DownloadProgress| {
        events.push(p.clone());
        if p.phase == DownloadPhase::Downloading {
            cancel.cancel();
        }
    };
    let result = download_entry(&entry, dir.path(), &mut cb, &cancel);
    match result {
        Err(SpeechError::Cancelled(reason)) => assert!(reason.contains("cancelled"), "{reason}"),
        other => panic!("expected Cancelled, got {other:?}"),
    }
    assert_no_leftovers(dir.path(), "cancelled.gguf");
    assert!(events.iter().any(|e| e.phase == DownloadPhase::Downloading));
    assert!(cancel.is_cancelled());
    cancel.reset();
    assert!(!cancel.is_cancelled());
}

#[test]
fn cancel_via_marker_file_removes_partial_and_marker() {
    let body = fixture(500_000, 9);
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "markercancel",
        "markercancel.gguf",
        &server.url("/markercancel.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let marker = download_marker_path(dir.path(), "markercancel.gguf");
    let cancel = CancelToken::new();
    let mut wrote_marker = false;
    let mut cb = |p: &DownloadProgress| {
        if p.phase == DownloadPhase::Downloading && !wrote_marker {
            std::fs::write(&marker, b"cancel\n").unwrap();
            wrote_marker = true;
        }
    };
    let result = download_entry(&entry, dir.path(), &mut cb, &cancel);
    match result {
        Err(SpeechError::Cancelled(reason)) => assert!(reason.contains("marker"), "{reason}"),
        other => panic!("expected Cancelled, got {other:?}"),
    }
    assert!(wrote_marker);
    assert_no_leftovers(dir.path(), "markercancel.gguf");
}

#[test]
fn pre_cancelled_token_never_contacts_the_server() {
    let body = fixture(1000, 10);
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "precancel",
        "precancel.gguf",
        &server.url("/precancel.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let cancel = CancelToken::new();
    cancel.cancel();
    let (result, events) = collect_progress(&entry, dir.path(), &cancel);
    assert!(matches!(result, Err(SpeechError::Cancelled(_))));
    assert!(events.is_empty());
    assert!(server.hits().is_empty());
    assert_no_leftovers(dir.path(), "precancel.gguf");
}

#[test]
fn cancel_download_requires_a_part_file_and_writes_a_marker() {
    let dir = tempdir().unwrap();
    // No .part file for the catalog model: typed error.
    match cancel_download("moonshine-tiny", dir.path()) {
        Err(SpeechError::Config(r)) => assert!(r.contains("no download is in progress"), "{r}"),
        other => panic!("expected Config error, got {other:?}"),
    }
    assert!(matches!(cancel_download("no-such-model", dir.path()), Err(SpeechError::Config(_))));
    // Put a .part file in place: cancel writes the marker.
    let part = part_path_for(dir.path(), "moonshine-tiny-Q8_0.gguf");
    std::fs::write(&part, b"partial").unwrap();
    let marker = cancel_download("moonshine-tiny", dir.path()).unwrap();
    assert_eq!(marker, dir.path().join("moonshine-tiny-Q8_0.gguf.cancel"));
    assert!(marker.is_file());
    assert!(part.is_file(), "cancel only requests; the downloader removes the .part");
}

// ---------------------------------------------------------------------------
// Resume and ETag verification
// ---------------------------------------------------------------------------

#[test]
fn resume_appends_from_existing_part_with_range_request() {
    let body = fixture(200_000, 11);
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "resume",
        "resume.gguf",
        &server.url("/resume.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    // Simulate a leftover .part from a killed process: the first 70 000 bytes are complete.
    let part = part_path_for(dir.path(), "resume.gguf");
    std::fs::write(&part, &body[..70_000]).unwrap();

    let cancel = CancelToken::new();
    let (result, events) = collect_progress(&entry, dir.path(), &cancel);
    let installed = result.expect("resume must succeed");
    assert_eq!(installed.sha256, sha256_hex(&body));
    assert_eq!(std::fs::read(dir.path().join("resume.gguf")).unwrap(), body);
    assert!(!part.exists());
    let hits = server.hits();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].contains("range=Some(70000)"), "hits: {hits:?}");
    assert_eq!(events[0].phase, DownloadPhase::Started);
    assert_eq!(events[0].downloaded_bytes, 70_000);
    // The first progress event after the resume offset must include the appended bytes
    // (a single read may return less than the 64 KiB buffer depending on TCP framing).
    let first_download = events
        .iter()
        .find(|e| e.phase == DownloadPhase::Downloading)
        .unwrap();
    assert!(first_download.downloaded_bytes > 70_000);
    assert!(first_download.downloaded_bytes <= body.len() as u64);
}

#[test]
fn server_ignoring_range_restarts_from_zero() {
    let body = fixture(150_000, 12);
    let mut opts = ServerOpts::new(body.clone());
    opts.support_range = false;
    let server = TestServer::start(opts);
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "norange",
        "norange.gguf",
        &server.url("/norange.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let part = part_path_for(dir.path(), "norange.gguf");
    // Garbage partial content; the server ignores Range and returns 200 with the full body.
    std::fs::write(&part, vec![0xEEu8; 40_000]).unwrap();
    let cancel = CancelToken::new();
    let (result, events) = collect_progress(&entry, dir.path(), &cancel);
    let installed = result.expect("200 response must restart the download");
    assert_eq!(installed.sha256, sha256_hex(&body));
    assert_eq!(std::fs::read(dir.path().join("norange.gguf")).unwrap(), body);
    assert!(server.hits()[0].contains("range=Some(40000)"));
    let first_download = events
        .iter()
        .find(|e| e.phase == DownloadPhase::Downloading)
        .unwrap();
    // Restarted from zero (not from the 40,000-byte garbage part): progress starts small
    // and the final bytes/sha match the full server body.
    assert!(first_download.downloaded_bytes > 0);
    assert!(first_download.downloaded_bytes <= 64 * 1024);
    let last = events
        .iter()
        .filter(|e| e.phase == DownloadPhase::Downloading)
        .map(|e| e.downloaded_bytes)
        .max()
        .unwrap();
    assert_eq!(last, body.len() as u64, "restarted from zero and completed the full body");
}

#[test]
fn oversized_leftover_part_is_discarded_and_download_restarts() {
    let body = fixture(50_000, 13);
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "oversize",
        "oversize.gguf",
        &server.url("/oversize.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let part = part_path_for(dir.path(), "oversize.gguf");
    std::fs::write(&part, vec![1u8; 60_000]).unwrap();
    let cancel = CancelToken::new();
    let (result, events) = collect_progress(&entry, dir.path(), &cancel);
    assert!(result.is_ok());
    assert_eq!(events[0].downloaded_bytes, 0);
    assert!(server.hits()[0].contains("range=None"));
    assert_eq!(std::fs::read(dir.path().join("oversize.gguf")).unwrap(), body);
}

#[test]
fn etag_only_entry_is_verified_and_actual_sha_is_recorded() {
    let body = fixture(80_000, 14);
    let mut opts = ServerOpts::new(body.clone());
    opts.etag = Some(format!("\"{}\"", sha256_hex(&body)));
    let server = TestServer::start(opts);
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "etag-only",
        "etag-only.gguf",
        &server.url("/etag-only.gguf"),
        body.len() as u64,
        None,
        Some(&format!("\"{}\"", sha256_hex(&body))),
    );
    let cancel = CancelToken::new();
    let (result, _) = collect_progress(&entry, dir.path(), &cancel);
    let installed = result.expect("matching ETag must verify");
    assert_eq!(installed.sha256, sha256_hex(&body), "actual sha256 recorded even when pinned by ETag");
    assert_eq!(InstalledManifest::load(dir.path()).unwrap().models["etag-only"], installed);
}

#[test]
fn etag_mismatch_and_missing_etag_fail_typed_with_cleanup() {
    let body = fixture(60_000, 15);
    let mut opts = ServerOpts::new(body.clone());
    opts.etag = Some("\"server-etag-other\"".to_string());
    let server = TestServer::start(opts);
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "etag-bad",
        "etag-bad.gguf",
        &server.url("/etag-bad.gguf"),
        body.len() as u64,
        None,
        Some("\"pinned-etag\""),
    );
    let cancel = CancelToken::new();
    let (result, events) = collect_progress(&entry, dir.path(), &cancel);
    match result {
        Err(SpeechError::Http { reason, .. }) => assert!(reason.contains("ETag mismatch"), "{reason}"),
        other => panic!("expected Http error, got {other:?}"),
    }
    assert_no_leftovers(dir.path(), "etag-bad.gguf");
    assert!(!events.iter().any(|e| e.phase == DownloadPhase::Verifying));

    // Server without any ETag header: cannot verify -> typed error.
    let server2 = TestServer::start(ServerOpts::new(body.clone()));
    let dir2 = tempdir().unwrap();
    let entry2 = fake_entry(
        "etag-missing",
        "etag-missing.gguf",
        &server2.url("/etag-missing.gguf"),
        body.len() as u64,
        None,
        Some("\"pinned-etag\""),
    );
    let (result, _) = collect_progress(&entry2, dir2.path(), &cancel);
    match result {
        Err(SpeechError::Http { reason, .. }) => assert!(reason.contains("no ETag"), "{reason}"),
        other => panic!("expected Http error, got {other:?}"),
    }
    assert_no_leftovers(dir2.path(), "etag-missing.gguf");
}

// ---------------------------------------------------------------------------
// Manifest / helper details
// ---------------------------------------------------------------------------

#[test]
fn set_active_requires_installed_and_present_file() {
    let dir = tempdir().unwrap();
    assert!(matches!(set_active(dir.path(), "missing"), Err(SpeechError::Config(_))));
    // Install a fixture manually into the manifest, then delete the file: set_active fails.
    let body = fixture(1000, 16);
    let server = TestServer::start(ServerOpts::new(body.clone()));
    let entry = fake_entry(
        "gone",
        "gone.gguf",
        &server.url("/gone.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let cancel = CancelToken::new();
    let (result, _) = collect_progress(&entry, dir.path(), &cancel);
    result.unwrap();
    std::fs::remove_file(dir.path().join("gone.gguf")).unwrap();
    match set_active(dir.path(), "gone") {
        Err(SpeechError::Model { path, reason }) => {
            assert!(path.ends_with("gone.gguf"));
            assert!(reason.contains("missing"));
        }
        other => panic!("expected Model error, got {other:?}"),
    }
    match resolve_model("gone", dir.path()) {
        Err(SpeechError::Model { path, reason }) => {
            assert!(path.ends_with("gone.gguf"));
            assert!(reason.contains("missing"));
        }
        other => panic!("expected Model error, got {other:?}"),
    }
    match verify_installed(dir.path(), "gone") {
        Err(SpeechError::Model { reason, .. }) => assert!(reason.contains("missing")),
        other => panic!("expected Model error, got {other:?}"),
    }
    // Tamper with the recorded manifest: verify_installed detects the hash/size mismatch.
    let mut manifest = InstalledManifest::load(dir.path()).unwrap();
    manifest.models.get_mut("gone").unwrap().sha256 = "0".repeat(64);
    manifest.save(dir.path()).unwrap();
    std::fs::write(dir.path().join("gone.gguf"), &body).unwrap();
    match verify_installed(dir.path(), "gone") {
        Err(SpeechError::Model { reason, .. }) => assert!(reason.contains("sha256 mismatch"), "{reason}"),
        other => panic!("expected Model error, got {other:?}"),
    }
    // Tamper with size only.
    std::fs::write(dir.path().join("gone.gguf"), &body[..100]).unwrap();
    match verify_installed(dir.path(), "gone") {
        Err(SpeechError::Model { reason, .. }) => assert!(reason.contains("size mismatch"), "{reason}"),
        other => panic!("expected Model error, got {other:?}"),
    }
}

#[test]
fn sha256_file_matches_known_vector_and_missing_file_is_typed() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("abc.bin");
    // SHA-256("abc")
    std::fs::write(&path, b"abc").unwrap();
    let (hex, len) = sha256_file(&path).unwrap();
    assert_eq!(hex, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(len, 3);
    let missing = dir.path().join("nope.bin");
    match sha256_file(&missing) {
        Err(SpeechError::Io { path, .. }) => assert_eq!(path, missing.display().to_string()),
        other => panic!("expected Io error, got {other:?}"),
    }
}

#[test]
fn utc_timestamp_formatting_is_exact() {
    assert_eq!(format_unix_utc(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_unix_utc(1_000_000_000), "2001-09-09T01:46:40Z");
    assert_eq!(format_unix_utc(1_700_000_000), "2023-11-14T22:13:20Z");
    assert_eq!(format_unix_utc(1_735_689_600), "2025-01-01T00:00:00Z");
    // Leap day.
    assert_eq!(format_unix_utc(1_709_164_800), "2024-02-29T00:00:00Z");
}

// ---------------------------------------------------------------------------
// Review 008a P1-3: stalled/trickling servers time out typed; cancel is prompt during a
// stalled body; .part/.cancel cleanup always happens.
// ---------------------------------------------------------------------------

#[test]
fn stalled_body_times_out_typed_and_removes_partial() {
    let body = fixture(100_000, 21);
    let server = TestServer::start(ServerOpts::new(body.clone()).with_stall(1_000, Duration::from_secs(6)));
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "stalled",
        "stalled.gguf",
        &server.url("/stalled.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let options = DownloadOptions {
        idle_timeout: Duration::from_millis(250),
        poll_interval: Duration::from_millis(40),
        ..DownloadOptions::default()
    };
    let cancel = CancelToken::new();
    let mut events: Vec<DownloadProgress> = Vec::new();
    let mut cb = |p: &DownloadProgress| events.push(p.clone());
    let start = Instant::now();
    let result = download_entry_with_options(&entry, dir.path(), &options, &mut cb, &cancel);
    let elapsed = start.elapsed();
    match result {
        Err(SpeechError::Timeout(reason)) => {
            assert!(reason.contains("download stalled"), "{reason}");
            assert!(reason.contains("no data for"), "{reason}");
            assert!(reason.contains("1000 of 100000 bytes"), "{reason}");
        }
        other => panic!("expected Timeout error, got {other:?}"),
    }
    assert!(
        elapsed < Duration::from_secs(3),
        "stalled download took {elapsed:?} with a 250 ms idle timeout"
    );
    assert!(elapsed >= Duration::from_millis(220), "timed out too early: {elapsed:?}");
    assert_no_leftovers(dir.path(), "stalled.gguf");
    assert!(events.iter().any(|e| e.phase == DownloadPhase::Downloading));
    assert!(!events.iter().any(|e| e.phase == DownloadPhase::Verifying));
}

#[test]
fn cancel_token_stops_stalled_body_promptly() {
    let body = fixture(100_000, 22);
    let server = TestServer::start(ServerOpts::new(body.clone()).with_stall(1_000, Duration::from_secs(10)));
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "stallcancel",
        "stallcancel.gguf",
        &server.url("/stallcancel.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    // Idle timeout is deliberately long (30 s): only the cancel token can end this quickly.
    let options = DownloadOptions {
        idle_timeout: Duration::from_secs(30),
        poll_interval: Duration::from_millis(40),
        ..DownloadOptions::default()
    };
    let cancel = CancelToken::new();
    let cancel_thread = cancel.clone();
    let dir_path = dir.path().to_path_buf();
    let entry_thread = entry.clone();
    let handle = thread::spawn(move || {
        let mut cb = |_: &DownloadProgress| {};
        let start = Instant::now();
        let result = download_entry_with_options(&entry_thread, &dir_path, &options, &mut cb, &cancel_thread);
        (result, start.elapsed())
    });
    // Let the request reach the stalled body (headers + 1000 bytes arrive immediately).
    thread::sleep(Duration::from_millis(250));
    let cancel_at = Instant::now();
    cancel.cancel();
    let (result, total_elapsed) = handle.join().unwrap();
    let cancel_latency = cancel_at.elapsed();
    match result {
        Err(SpeechError::Cancelled(reason)) => {
            assert!(reason.contains("cancelled at"), "{reason}");
        }
        other => panic!("expected Cancelled error, got {other:?}"),
    }
    assert!(
        cancel_latency < Duration::from_secs(1),
        "cancel took {cancel_latency:?} during a stalled body (idle timeout was 30 s)"
    );
    assert!(total_elapsed < Duration::from_secs(3), "total {total_elapsed:?}");
    assert_no_leftovers(dir.path(), "stallcancel.gguf");
}

#[test]
fn cancel_marker_stops_stalled_body_promptly() {
    let body = fixture(100_000, 23);
    let server = TestServer::start(ServerOpts::new(body.clone()).with_stall(1_000, Duration::from_secs(10)));
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "stallmarker",
        "stallmarker.gguf",
        &server.url("/stallmarker.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let options = DownloadOptions {
        idle_timeout: Duration::from_secs(30),
        poll_interval: Duration::from_millis(40),
        ..DownloadOptions::default()
    };
    let marker = download_marker_path(dir.path(), "stallmarker.gguf");
    let cancel = CancelToken::new();
    let dir_path = dir.path().to_path_buf();
    let entry_thread = entry.clone();
    let handle = thread::spawn(move || {
        let mut cb = |_: &DownloadProgress| {};
        let start = Instant::now();
        let result = download_entry_with_options(&entry_thread, &dir_path, &options, &mut cb, &cancel);
        (result, start.elapsed())
    });
    thread::sleep(Duration::from_millis(250));
    std::fs::write(&marker, b"cancel\n").unwrap();
    let marker_at = Instant::now();
    let (result, total_elapsed) = handle.join().unwrap();
    let marker_latency = marker_at.elapsed();
    match result {
        Err(SpeechError::Cancelled(reason)) => {
            assert!(reason.contains("marker file"), "{reason}");
        }
        other => panic!("expected Cancelled error, got {other:?}"),
    }
    assert!(
        marker_latency < Duration::from_secs(1),
        "marker cancel took {marker_latency:?} during a stalled body"
    );
    assert!(total_elapsed < Duration::from_secs(3), "total {total_elapsed:?}");
    assert_no_leftovers(dir.path(), "stallmarker.gguf");
}

#[test]
fn trickling_body_hits_total_budget_typed_timeout() {
    let body = fixture(100_000, 24);
    let server = TestServer::start(ServerOpts::new(body.clone()).with_trickle(
        3_000,
        40,
        Duration::from_millis(40),
    ));
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "trickle",
        "trickle.gguf",
        &server.url("/trickle.gguf"),
        body.len() as u64,
        Some(&sha256_hex(&body)),
        None,
    );
    let options = DownloadOptions {
        idle_timeout: Duration::from_secs(2),
        poll_interval: Duration::from_millis(30),
        max_total_duration: Some(Duration::from_millis(250)),
        ..DownloadOptions::default()
    };
    let cancel = CancelToken::new();
    let mut events: Vec<DownloadProgress> = Vec::new();
    let mut cb = |p: &DownloadProgress| events.push(p.clone());
    let start = Instant::now();
    let result = download_entry_with_options(&entry, dir.path(), &options, &mut cb, &cancel);
    let elapsed = start.elapsed();
    match result {
        Err(SpeechError::Timeout(reason)) => {
            assert!(reason.contains("total body budget"), "{reason}");
            assert!(reason.contains("250 ms"), "{reason}");
        }
        other => panic!("expected Timeout error, got {other:?}"),
    }
    assert!(elapsed < Duration::from_secs(2), "trickle timeout took {elapsed:?}");
    assert!(elapsed >= Duration::from_millis(200), "timed out too early: {elapsed:?}");
    assert_no_leftovers(dir.path(), "trickle.gguf");
    last_downloaded(&events);
}

fn last_downloaded(events: &[DownloadProgress]) -> u64 {
    events
        .iter()
        .filter(|e| e.phase == DownloadPhase::Downloading)
        .map(|e| e.downloaded_bytes)
        .max()
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Review 008a P2-S3: ETag-only entries are re-verified; manifest save is atomic; remove
// leaves a consistent manifest.
// ---------------------------------------------------------------------------

#[test]
fn etag_only_entry_is_reverified_and_repairs_a_tampered_file() {
    let body = fixture(80_000, 25);
    let etag = format!("\"{}\"", sha256_hex(&body));
    let mut opts = ServerOpts::new(body.clone());
    opts.etag = Some(etag.clone());
    let server = TestServer::start(opts);
    let dir = tempdir().unwrap();
    let entry = fake_entry(
        "etag-recheck",
        "etag-recheck.gguf",
        &server.url("/etag-recheck.gguf"),
        body.len() as u64,
        None,
        Some(&etag),
    );
    let cancel = CancelToken::new();
    let (first, _) = collect_progress(&entry, dir.path(), &cancel);
    let first = first.expect("first ETag-only download");
    assert_eq!(server.hits().len(), 1);
    // Second call must NOT take the already-installed shortcut for an ETag-only entry: it
    // re-downloads, re-checks the ETag/byte count and recomputes the recorded SHA-256.
    let (second, events) = collect_progress(&entry, dir.path(), &cancel);
    let second = second.expect("second ETag-only download");
    assert_eq!(server.hits().len(), 2, "ETag-only entries must be re-verified");
    assert_eq!(second.sha256, first.sha256);
    assert_eq!(second.sha256, sha256_hex(&body));
    assert!(events.iter().any(|e| e.phase == DownloadPhase::Downloading));
    assert!(events.iter().any(|e| e.phase == DownloadPhase::Verifying));

    // Tamper with the installed file (same size, different bytes): the next call repairs it.
    let final_path = dir.path().join("etag-recheck.gguf");
    std::fs::write(&final_path, vec![0u8; body.len()]).unwrap();
    let (third, _) = collect_progress(&entry, dir.path(), &cancel);
    let third = third.expect("third ETag-only download repairs the file");
    assert_eq!(server.hits().len(), 3);
    assert_eq!(std::fs::read(&final_path).unwrap(), body);
    assert_eq!(third.sha256, sha256_hex(&body));
    assert_eq!(
        InstalledManifest::load(dir.path()).unwrap().models["etag-recheck"].sha256,
        third.sha256
    );
}

fn manifest_tmp_files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("installed.json") && name.ends_with(".tmp") {
            out.push(name);
        }
    }
    out
}

#[test]
fn manifest_saves_replace_atomically_without_leaving_temp_siblings() {
    let dir = tempdir().unwrap();
    let mut manifest = InstalledManifest::default();
    for i in 0..5 {
        manifest.active = Some(format!("model-{i}"));
        manifest.save(dir.path()).unwrap();
        let loaded = InstalledManifest::load(dir.path()).unwrap();
        assert_eq!(loaded.active.as_deref(), Some(format!("model-{i}").as_str()));
        assert!(
            manifest_tmp_files(dir.path()).is_empty(),
            "temp manifest siblings left behind: {:?}",
            manifest_tmp_files(dir.path())
        );
        // Only the manifest itself exists in the directory.
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["installed.json".to_string()]);
    }

    // Failure path: a directory sits at installed.json, so the atomic rename fails. The
    // temp sibling is removed and the typed error names installed.json.
    let blocked = tempdir().unwrap();
    std::fs::create_dir(blocked.path().join("installed.json")).unwrap();
    let err = InstalledManifest::default().save(blocked.path()).unwrap_err();
    match err {
        SpeechError::Io { path, .. } => assert!(path.ends_with("installed.json"), "{path}"),
        other => panic!("expected Io error, got {other:?}"),
    }
    assert!(manifest_tmp_files(blocked.path()).is_empty());
    let names: Vec<String> = std::fs::read_dir(blocked.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names, vec!["installed.json".to_string()]);
}

#[test]
fn remove_failure_leaves_manifest_consistent_and_file_as_orphan() {
    let dir = tempdir().unwrap();
    // Manifest entry whose `file` is actually a directory: deleting it as a file fails after
    // the manifest was already saved without the entry.
    let orphan_dir = dir.path().join("orphan-model.gguf");
    std::fs::create_dir(&orphan_dir).unwrap();
    std::fs::write(orphan_dir.join("inside.bin"), b"x").unwrap();
    let mut manifest = InstalledManifest::default();
    manifest.active = Some("orphan".to_string());
    manifest.models.insert(
        "orphan".to_string(),
        InstalledModel {
            id: "orphan".to_string(),
            file: "orphan-model.gguf".to_string(),
            sha256: "a".repeat(64),
            size_bytes: 1,
            installed_at: "2027-01-01T00:00:00Z".to_string(),
            engine: "transcribe.cpp".to_string(),
            name: "Orphan".to_string(),
            source_url: "https://example.com/orphan.gguf".to_string(),
        },
    );
    manifest.save(dir.path()).unwrap();
    let err = remove_installed(dir.path(), "orphan").unwrap_err();
    match err {
        SpeechError::Io { path, reason } => {
            assert!(path.ends_with("orphan-model.gguf"), "{path}");
            assert!(reason.contains("orphan"), "{reason}");
        }
        other => panic!("expected Io error, got {other:?}"),
    }
    // Manifest no longer references the undeletable file, and active was cleared.
    let after = InstalledManifest::load(dir.path()).unwrap();
    assert!(after.models.get("orphan").is_none());
    assert!(after.active.is_none());
    assert!(orphan_dir.is_dir(), "undeletable path stays on disk as an orphan");
    assert!(!manifest_tmp_files(dir.path()).iter().any(|n| n.contains("installed.json")));
}

#[test]
fn manifest_load_tolerates_one_leading_utf8_bom_only() {
    let dir = tempdir().unwrap();
    let mut manifest = InstalledManifest::default();
    manifest.active = Some("model-a".to_string());
    manifest.models.insert(
        "model-a".to_string(),
        InstalledModel {
            id: "model-a".to_string(),
            file: "model-a.gguf".to_string(),
            sha256: "a".repeat(64),
            size_bytes: 7,
            installed_at: "2027-01-01T00:00:00Z".to_string(),
            engine: "transcribe.cpp".to_string(),
            name: "Model A".to_string(),
            source_url: "https://example.com/model-a.gguf".to_string(),
        },
    );
    let json = serde_json::to_string_pretty(&manifest).unwrap();
    let bom: [u8; 3] = [0xEF, 0xBB, 0xBF];
    let path = dir.path().join("installed.json");

    // Exactly one leading UTF-8 BOM is tolerated (Windows editors often add one).
    let mut bytes = bom.to_vec();
    bytes.extend_from_slice(json.as_bytes());
    fs::write(&path, &bytes).unwrap();
    let loaded = InstalledManifest::load(dir.path()).expect("single leading BOM must be accepted");
    assert_eq!(loaded.active.as_deref(), Some("model-a"));
    assert_eq!(loaded.models.get("model-a").unwrap().size_bytes, 7);

    // Saving rewrites the manifest without a BOM (canonical form).
    loaded.save(dir.path()).unwrap();
    let saved = fs::read(&path).unwrap();
    assert_eq!(saved.first(), Some(&b'{'));
    assert!(!saved.starts_with(&bom));
    assert_eq!(InstalledManifest::load(dir.path()).unwrap(), loaded);

    // Strictness kept: double BOM is corrupt, BOM + wrong schema is unsupported schema,
    // BOM + trailing garbage is corrupt, BOM-only file is corrupt.
    let mut double_bom = bom.to_vec();
    double_bom.extend_from_slice(&bom);
    double_bom.extend_from_slice(json.as_bytes());
    fs::write(&path, &double_bom).unwrap();
    match InstalledManifest::load(dir.path()) {
        Err(SpeechError::Model { path: p, reason }) => {
            assert!(p.ends_with("installed.json"));
            assert!(reason.contains("corrupt"), "{reason}");
        }
        other => panic!("double BOM must be corrupt, got {other:?}"),
    }
    let mut bad_schema = bom.to_vec();
    bad_schema.extend_from_slice(br#"{"schema":"scarpa.models/99","active":null,"models":{}}"#);
    fs::write(&path, &bad_schema).unwrap();
    match InstalledManifest::load(dir.path()) {
        Err(SpeechError::Model { reason, .. }) => assert!(reason.contains("unsupported manifest schema"), "{reason}"),
        other => panic!("wrong schema must fail typed, got {other:?}"),
    }
    let mut trailing = bom.to_vec();
    trailing.extend_from_slice(json.as_bytes());
    trailing.extend_from_slice(b"trailing");
    fs::write(&path, &trailing).unwrap();
    assert!(matches!(
        InstalledManifest::load(dir.path()),
        Err(SpeechError::Model { reason, .. }) if reason.contains("corrupt")
    ));
    fs::write(&path, &bom).unwrap();
    assert!(matches!(
        InstalledManifest::load(dir.path()),
        Err(SpeechError::Model { reason, .. }) if reason.contains("corrupt")
    ));
}
