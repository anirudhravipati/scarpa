//! Independent contract tests for `scarpa-update` (written without reading/editing
//! product code in the same change; self-contained helpers, no shared test module).
//!
//! Covers: manifest schema/signature adversarial cases, SemVer ordering/refusals,
//! safe archive extraction (zip/tar.gz), bounded download/redirect/timeout/cancel
//! behaviour, staged apply/rollback lifecycle with fake processes, CLI exit codes /
//! `--json` shapes, status-never-network, and keygen/sign roundtrips.

use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use base64::Engine as _;
use ed25519_dalek::SigningKey;
use sha2::{Digest, Sha256};

use scarpa_update::apply::{
    apply_update, install_update, rollback_update, status_update, swap_in_new, ApplyOptions,
    InstallOptions, RollbackOptions, StatusOptions,
};
use scarpa_update::archive::{
    archive_kind_for_target, copy_payload_tree, extract_archive, extract_archive_with_limits,
    safe_relative_path, validate_payload_layout, ArchiveKind, ExtractLimits,
};
use scarpa_update::error::UpdateError;
use scarpa_update::manifest::{
    host_target, parse_manifest, MANIFEST_SCHEMA, MAX_ARTIFACT_BYTES, MAX_MANIFEST_BYTES,
};
use scarpa_update::net::{
    fetch_source_bytes, fetch_url_bytes, validate_url, CancelToken, NetworkOptions, MAX_REDIRECTS,
};
use scarpa_update::semver::{compare_versions, SemVer};
use scarpa_update::sign::{
    generate_keypair, hex_encode, parse_public_key, read_key_file, resolve_verifying_key,
    sign_bytes, sign_file, verify_signature, write_key_file, KEY_SCHEMA,
};
use scarpa_update::stage::{
    check_update, download_update, find_staged_dir, list_staged, read_staged_meta, verify_staged,
    CheckOptions, DownloadOptions, STAGED_SCHEMA,
};
use scarpa_update::state::{
    boot_ok_path, clear_boot_ok, layout_for_target, load_state, read_boot_ok, save_state,
    staged_root, state_path, write_boot_ok, Layout, Pending, PendingBoot, State,
};

// ---------------------------------------------------------------------------
// Basic helpers
// ---------------------------------------------------------------------------

struct TestKey {
    signing: SigningKey,
    pub_hex: String,
}

impl TestKey {
    fn new() -> Self {
        let (signing, verifying) = generate_keypair().expect("keygen");
        TestKey {
            signing,
            pub_hex: hex_encode(verifying.as_bytes()),
        }
    }
    fn sign(&self, bytes: &[u8]) -> String {
        sign_bytes(bytes, &self.signing)
    }
    fn pub_b64(&self) -> String {
        let bytes: Vec<u8> = (0..32)
            .map(|i| u8::from_str_radix(&self.pub_hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect();
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex_encode(&Sha256::digest(bytes))
}

fn host() -> String {
    host_target()
        .expect("independent updater tests require a supported host target")
        .to_string()
}

fn fast_net() -> NetworkOptions {
    NetworkOptions {
        connect_timeout: Duration::from_secs(2),
        response_timeout: Duration::from_secs(2),
        idle_timeout: Duration::from_millis(400),
        poll_interval: Duration::from_millis(10),
        total_timeout: Some(Duration::from_secs(5)),
    }
}

fn manifest_json(version: &str, channel: &str, targets: &[(&str, &str, &[u8])]) -> String {
    let mut map = serde_json::Map::new();
    for (id, url, bytes) in targets {
        map.insert(
            id.to_string(),
            serde_json::json!({
                "url": url,
                "sha256": sha256_hex(bytes),
                "size": bytes.len() as u64,
            }),
        );
    }
    let value = serde_json::json!({
        "schema": MANIFEST_SCHEMA,
        "version": version,
        "channel": channel,
        "published_at": "2027-01-01T00:00:00Z",
        "notes_url": format!("https://example.test/scarpa/releases/tag/v{version}"),
        "targets": map,
    });
    serde_json::to_string_pretty(&value).unwrap()
}

fn write_signed_bytes(dir: &Path, name: &str, bytes: &[u8], key: &TestKey) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    let sig_path = PathBuf::from(format!("{}.sig", path.display()));
    fs::write(&sig_path, format!("{}\n", key.sign(bytes))).unwrap();
    path
}

fn write_signed_text(dir: &Path, name: &str, text: &str, key: &TestKey) -> PathBuf {
    write_signed_bytes(dir, name, text.as_bytes(), key)
}

fn check_opts(
    manifest: String,
    current: &str,
    target: &str,
    channel: &str,
    key: &TestKey,
) -> CheckOptions {
    CheckOptions {
        manifest: Some(manifest),
        signature: None,
        current: Some(current.to_string()),
        target: Some(target.to_string()),
        channel: channel.to_string(),
        public_key: Some(key.pub_hex.clone()),
        network: fast_net(),
        cancel: CancelToken::new(),
    }
}

// ---------------------------------------------------------------------------
// Archive builders (self-contained raw tar writer + zip writer)
// ---------------------------------------------------------------------------

fn make_zip_files(files: &[(&str, &[u8])]) -> Vec<u8> {
    let items: Vec<ZipItem> = files.iter().map(|(n, b)| ZipItem::File(n, b)).collect();
    make_zip(&items)
}

enum ZipItem<'a> {
    File(&'a str, &'a [u8]),
    Dir(&'a str),
    Symlink(&'a str, &'a str),
}

fn make_zip(items: &[ZipItem]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o755);
        for item in items {
            match item {
                ZipItem::File(name, data) => {
                    writer.start_file(*name, opts).unwrap();
                    writer.write_all(data).unwrap();
                }
                ZipItem::Dir(name) => {
                    writer.add_directory(name.trim_end_matches('/'), opts).unwrap();
                }
                ZipItem::Symlink(name, target) => {
                    writer.add_symlink(*name, *target, opts).unwrap();
                }
            }
        }
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

struct TarEntry {
    name: Vec<u8>,
    typeflag: u8,
    data: Vec<u8>,
    link: Vec<u8>,
}

fn tar_file(name: &str, data: &[u8]) -> TarEntry {
    TarEntry {
        name: name.as_bytes().to_vec(),
        typeflag: b'0',
        data: data.to_vec(),
        link: Vec::new(),
    }
}

fn tar_dir(name: &str) -> TarEntry {
    TarEntry {
        name: name.as_bytes().to_vec(),
        typeflag: b'5',
        data: Vec::new(),
        link: Vec::new(),
    }
}

fn tar_link(name: &str, target: &str, hard: bool) -> TarEntry {
    TarEntry {
        name: name.as_bytes().to_vec(),
        typeflag: if hard { b'1' } else { b'2' },
        data: Vec::new(),
        link: target.as_bytes().to_vec(),
    }
}

fn tar_special(name: &str, typeflag: u8) -> TarEntry {
    TarEntry {
        name: name.as_bytes().to_vec(),
        typeflag,
        data: Vec::new(),
        link: Vec::new(),
    }
}

fn tar_raw_name(name: &[u8], data: &[u8]) -> TarEntry {
    TarEntry {
        name: name.to_vec(),
        typeflag: b'0',
        data: data.to_vec(),
        link: Vec::new(),
    }
}

fn tar_octal(field: &mut [u8], value: u64) {
    let digits = field.len() - 1;
    let s = format!("{value:0digits$o}");
    field[..digits].copy_from_slice(&s.as_bytes()[..digits]);
    field[digits] = 0;
}

fn raw_tar_header(name: &[u8], typeflag: u8, size: u64, link: &[u8]) -> [u8; 512] {
    let mut h = [0u8; 512];
    let n = name.len().min(100);
    h[..n].copy_from_slice(&name[..n]);
    tar_octal(&mut h[100..108], 0o755);
    tar_octal(&mut h[108..116], 0);
    tar_octal(&mut h[116..124], 0);
    tar_octal(&mut h[124..136], size);
    tar_octal(&mut h[136..148], 0);
    for b in &mut h[148..156] {
        *b = b' ';
    }
    h[156] = typeflag;
    let l = link.len().min(100);
    h[157..157 + l].copy_from_slice(&link[..l]);
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    let sum: u32 = h.iter().map(|b| *b as u32).sum();
    let chk = format!("{sum:06o}\0 ");
    h[148..156].copy_from_slice(chk.as_bytes());
    h
}

fn make_tar_gz_entries(entries: &[TarEntry]) -> Vec<u8> {
    let mut tar_bytes: Vec<u8> = Vec::new();
    for e in entries {
        let header = raw_tar_header(&e.name, e.typeflag, e.data.len() as u64, &e.link);
        tar_bytes.extend_from_slice(&header);
        if !e.data.is_empty() {
            tar_bytes.extend_from_slice(&e.data);
            let rem = e.data.len() % 512;
            if rem != 0 {
                tar_bytes.extend(std::iter::repeat(0u8).take(512 - rem));
            }
        }
    }
    tar_bytes.extend(std::iter::repeat(0u8).take(1024));
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&tar_bytes).unwrap();
    encoder.finish().unwrap()
}

fn make_host_artifact(target: &str) -> Vec<u8> {
    match target {
        "windows-x64" => make_zip_files(&[
            ("new-marker.txt", b"new payload marker"),
            ("scarpa-ui.exe", b"fake new ui binary"),
            ("scarpa-core.exe", b"fake new core binary"),
        ]),
        "linux-x64" | "linux-arm64" => make_tar_gz_entries(&[
            tar_file("new-marker.txt", b"new payload marker"),
            tar_file("scarpa-ui", b"fake new ui binary"),
            tar_file("scarpa-core", b"fake new core binary"),
        ]),
        "macos-arm64" => make_tar_gz_entries(&[
            tar_dir("Scarpa.app/"),
            tar_dir("Scarpa.app/Contents/"),
            tar_dir("Scarpa.app/Contents/MacOS/"),
            tar_file(
                "Scarpa.app/Contents/MacOS/new-marker.txt",
                b"new payload marker",
            ),
            tar_file(
                "Scarpa.app/Contents/MacOS/scarpa-ui",
                b"fake new ui binary",
            ),
        ]),
        other => panic!("unknown target {other}"),
    }
}

fn target_artifact_bytes(target: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    match target {
        "windows-x64" => make_zip_files(files),
        "linux-x64" | "linux-arm64" => {
            let entries: Vec<TarEntry> = files.iter().map(|(n, b)| tar_file(n, b)).collect();
            make_tar_gz_entries(&entries)
        }
        // macOS artifacts must carry the app bundle root that payload validation requires
        // (`Scarpa.app/`); wrap flat payload files inside `Scarpa.app/Contents/MacOS/`.
        "macos-arm64" => {
            let mut entries = vec![
                tar_dir("Scarpa.app/"),
                tar_dir("Scarpa.app/Contents/"),
                tar_dir("Scarpa.app/Contents/MacOS/"),
            ];
            for (name, bytes) in files {
                entries.push(tar_file(
                    &format!("Scarpa.app/Contents/MacOS/{name}"),
                    bytes,
                ));
            }
            make_tar_gz_entries(&entries)
        }
        other => panic!("unknown target {other}"),
    }
}

/// Path of a staged payload file for `target` (flat on Windows/Linux, inside the
/// `Scarpa.app/Contents/MacOS/` bundle on macOS).
fn staged_payload_path(staged_dir: &Path, target: &str, file: &str) -> PathBuf {
    let payload = staged_dir.join("payload");
    if target == "macos-arm64" {
        payload
            .join("Scarpa.app")
            .join("Contents")
            .join("MacOS")
            .join(file)
    } else {
        payload.join(file)
    }
}

// ---------------------------------------------------------------------------
// Loopback HTTP fixture with redirects/stalls/trickle/hit counting
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct HttpRoute {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    delay_headers_ms: u64,
    stall_body: Option<(usize, u64)>,
    trickle: Option<(usize, u64)>,
    declared_len: Option<usize>,
}

impl HttpRoute {
    fn ok(body: Vec<u8>) -> Self {
        HttpRoute {
            status: 200,
            headers: Vec::new(),
            body,
            delay_headers_ms: 0,
            stall_body: None,
            trickle: None,
            declared_len: None,
        }
    }
}

struct HttpFixture {
    addr: String,
    routes: Arc<Mutex<HashMap<String, HttpRoute>>>,
    hits: Arc<Mutex<HashMap<String, usize>>>,
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}

impl HttpFixture {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().unwrap().to_string();
        listener.set_nonblocking(true).unwrap();
        let routes: Arc<Mutex<HashMap<String, HttpRoute>>> = Arc::new(Mutex::new(HashMap::new()));
        let hits: Arc<Mutex<HashMap<String, usize>>> = Arc::new(Mutex::new(HashMap::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let routes_t = Arc::clone(&routes);
        let hits_t = Arc::clone(&hits);
        let stop_t = Arc::clone(&stop);
        let join = thread::spawn(move || {
            while !stop_t.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let routes = Arc::clone(&routes_t);
                        let hits = Arc::clone(&hits_t);
                        let stop = Arc::clone(&stop_t);
                        thread::spawn(move || {
                            let _ = serve_conn(stream, routes, hits, stop);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        HttpFixture {
            addr,
            routes,
            hits,
            stop,
            join: Some(join),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }

    fn route(&self, path: &str, route: HttpRoute) {
        self.routes
            .lock()
            .unwrap()
            .insert(path.to_string(), route);
    }

    fn route_bytes(&self, path: &str, body: Vec<u8>) {
        self.route(path, HttpRoute::ok(body));
    }

    fn route_redirect(&self, path: &str, location: &str) {
        self.route(
            path,
            HttpRoute {
                status: 302,
                headers: vec![("Location".to_string(), location.to_string())],
                body: b"redirect".to_vec(),
                delay_headers_ms: 0,
                stall_body: None,
                trickle: None,
                declared_len: None,
            },
        );
    }

    fn hits(&self, path: &str) -> usize {
        *self.hits.lock().unwrap().get(path).unwrap_or(&0)
    }

    fn total_hits(&self) -> usize {
        self.hits.lock().unwrap().values().sum()
    }
}

impl Drop for HttpFixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn interruptible_sleep(stop: &AtomicBool, ms: u64) {
    let mut left = ms;
    while left > 0 {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let step = left.min(10);
        thread::sleep(Duration::from_millis(step));
        left -= step;
    }
}

fn serve_conn(
    mut stream: TcpStream,
    routes: Arc<Mutex<HashMap<String, HttpRoute>>>,
    hits: Arc<Mutex<HashMap<String, usize>>>,
    stop: Arc<AtomicBool>,
) -> std::io::Result<()> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 32 * 1024 {
            break;
        }
    }
    let head_end = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|p| p + 4)
        .unwrap_or(buf.len());
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut content_len = 0usize;
    for line in head.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    while buf.len() < head_end + content_len {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let first = head.lines().next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let _method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/").to_string();
    let route = match routes.lock().unwrap().get(&path).cloned() {
        Some(r) => r,
        None => HttpRoute {
            status: 404,
            headers: Vec::new(),
            body: b"not found".to_vec(),
            delay_headers_ms: 0,
            stall_body: None,
            trickle: None,
            declared_len: None,
        },
    };
    *hits.lock().unwrap().entry(path).or_insert(0) += 1;
    if route.delay_headers_ms > 0 {
        interruptible_sleep(&stop, route.delay_headers_ms);
    }
    if stop.load(Ordering::SeqCst) {
        return Ok(());
    }
    let reason = match route.status {
        200 => "OK",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Status",
    };
    let len = route.declared_len.unwrap_or(route.body.len());
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        route.status, reason, len
    );
    for (k, v) in &route.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.flush()?;
    if let Some((chunk, interval_ms)) = route.trickle {
        let mut off = 0usize;
        while off < route.body.len() {
            if stop.load(Ordering::SeqCst) {
                return Ok(());
            }
            let end = (off + chunk.max(1)).min(route.body.len());
            if stream.write_all(&route.body[off..end]).is_err() {
                return Ok(());
            }
            let _ = stream.flush();
            off = end;
            interruptible_sleep(&stop, interval_ms);
        }
    } else if let Some((n, sleep_ms)) = route.stall_body {
        let n = n.min(route.body.len());
        if stream.write_all(&route.body[..n]).is_err() {
            return Ok(());
        }
        let _ = stream.flush();
        interruptible_sleep(&stop, sleep_ms);
        let _ = stream.write_all(&route.body[n..]);
        let _ = stream.flush();
    } else {
        let _ = stream.write_all(&route.body);
        let _ = stream.flush();
    }
    let _ = stream.shutdown(std::net::Shutdown::Write);
    Ok(())
}

// ---------------------------------------------------------------------------
// Fake UI scripts / install seed / staging helpers
// ---------------------------------------------------------------------------

fn escape_sh_single(s: &str) -> String {
    s.replace('\'', "'\\''")
}

fn write_script(dir: &Path, name: &str, windows_body: &str, unix_body: &str) -> PathBuf {
    let _ = (windows_body, unix_body);
    #[cfg(windows)]
    {
        let path = dir.join(format!("{name}.cmd"));
        let body = format!(
            "@echo off\r\n{}\r\nexit /b 0\r\n",
            windows_body.replace('\n', "\r\n")
        );
        fs::write(&path, body).unwrap();
        path
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(format!("{name}.sh"));
        let body = format!("#!/bin/sh\n{unix_body}\n");
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
}

fn fake_ui_boot_ok(dir: &Path, data_dir: &Path, version: &str) -> PathBuf {
    let marker = data_dir.join("boot-ok.json");
    let json = format!(
        "{{\"schema\":\"scarpa.update.boot-ok/1\",\"version\":\"{version}\",\"at\":\"2027-01-01T00:00:00Z\"}}"
    );
    let ms = marker.display().to_string();
    let win = format!("> \"{}\" echo {}", ms, json);
    let unix = format!(
        "cat > '{}' <<'EOF'\n{}\nEOF",
        escape_sh_single(&ms),
        json
    );
    write_script(dir, &format!("fake-ui-ok-{version}"), &win, &unix)
}

fn fake_ui_wrong_version_marker(dir: &Path, data_dir: &Path, version: &str) -> PathBuf {
    let marker = data_dir.join("boot-ok.json");
    let json = format!(
        "{{\"schema\":\"scarpa.update.boot-ok/1\",\"version\":\"{version}\",\"at\":\"2027-01-01T00:00:00Z\"}}"
    );
    let ms = marker.display().to_string();
    let win = format!("> \"{}\" echo {}", ms, json);
    let unix = format!(
        "cat > '{}' <<'EOF'\n{}\nEOF",
        escape_sh_single(&ms),
        json
    );
    write_script(
        dir,
        &format!("fake-ui-wrong-{version}"),
        &win,
        &unix,
    )
}

fn fake_ui_exit_logged(dir: &Path, log: &Path, exit_code: i32) -> PathBuf {
    let log_s = log.display().to_string();
    let win = format!(
        ">> \"{}\" echo launched\nexit /b {}",
        log_s, exit_code
    );
    let unix = format!("echo launched >> '{}'\nexit {}", escape_sh_single(&log_s), exit_code);
    write_script(dir, "fake-ui-exit-logged", &win, &unix)
}

fn fake_ui_sleep(dir: &Path, secs: u32) -> PathBuf {
    let win = format!(
        "\"%SystemRoot%\\System32\\ping.exe\" -n {} 127.0.0.1 >nul",
        secs + 1
    );
    let unix = format!("exec sleep {secs}");
    write_script(dir, &format!("fake-ui-sleep-{secs}"), &win, &unix)
}

fn spawn_script(script: &Path) -> Child {
    let ext = script
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let mut cmd = if cfg!(windows) && (ext == "cmd" || ext == "bat") {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(script);
        c
    } else if !cfg!(windows) && ext == "sh" {
        let mut c = Command::new("/bin/sh");
        c.arg(script);
        c
    } else {
        Command::new(script)
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn().expect("spawn fake script")
}

fn kill_child(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn seed_install(data_dir: &Path, install_dir: &Path, target: &str, version: &str) {
    let layout = layout_for_target(target).unwrap();
    let current = layout.current_dir(install_dir);
    fs::create_dir_all(&current).unwrap();
    match layout {
        Layout::FlatBin => {
            fs::write(current.join("old-marker.txt"), format!("old {version}")).unwrap();
        }
        Layout::MacApp => {
            let macos = current.join("Contents").join("MacOS");
            fs::create_dir_all(&macos).unwrap();
            fs::write(macos.join("old-marker.txt"), format!("old {version}")).unwrap();
        }
    }
    let mut state = State::default();
    state.install_dir = Some(install_dir.display().to_string());
    state.current = Some(version.to_string());
    save_state(data_dir, &state).unwrap();
}

fn current_marker_path(layout: Layout, install_root: &Path) -> PathBuf {
    match layout {
        Layout::FlatBin => layout.current_dir(install_root).join("new-marker.txt"),
        Layout::MacApp => layout
            .current_dir(install_root)
            .join("Contents")
            .join("MacOS")
            .join("new-marker.txt"),
    }
}

fn old_marker_path(layout: Layout, install_root: &Path) -> PathBuf {
    match layout {
        Layout::FlatBin => layout.current_dir(install_root).join("old-marker.txt"),
        Layout::MacApp => layout
            .current_dir(install_root)
            .join("Contents")
            .join("MacOS")
            .join("old-marker.txt"),
    }
}

fn previous_marker_path(layout: Layout, install_root: &Path) -> PathBuf {
    match layout {
        Layout::FlatBin => layout.previous_dir(install_root).join("new-marker.txt"),
        Layout::MacApp => layout
            .previous_dir(install_root)
            .join("Contents")
            .join("MacOS")
            .join("new-marker.txt"),
    }
}

fn previous_old_marker_path(layout: Layout, install_root: &Path) -> PathBuf {
    match layout {
        Layout::FlatBin => layout.previous_dir(install_root).join("old-marker.txt"),
        Layout::MacApp => layout
            .previous_dir(install_root)
            .join("Contents")
            .join("MacOS")
            .join("old-marker.txt"),
    }
}

fn stage_update(
    fixture: &HttpFixture,
    key: &TestKey,
    dir: &Path,
    data_dir: &Path,
    version: &str,
    target: &str,
    channel: &str,
) -> Result<scarpa_update::DownloadReport, UpdateError> {
    let artifact = make_host_artifact(target);
    let ext = if target == "windows-x64" { "zip" } else { "tar.gz" };
    let path = format!("/artifacts/scarpa-{version}-{target}.{ext}");
    fixture.route_bytes(&path, artifact.clone());
    let text = manifest_json(
        version,
        channel,
        &[(target, &fixture.url(&path), &artifact)],
    );
    let manifest_path = write_signed_text(
        dir,
        &format!("manifest-{version}-{target}-{channel}.json"),
        &text,
        key,
    );
    download_update(&DownloadOptions {
        manifest: Some(manifest_path.display().to_string()),
        signature: None,
        target: Some(target.to_string()),
        channel: channel.to_string(),
        current: None,
        install_dir: None,
        data_dir: Some(data_dir.to_path_buf()),
        public_key: Some(key.pub_hex.clone()),
        network: fast_net(),
        cancel: CancelToken::new(),
    })
}

fn install_options(
    data_dir: &Path,
    install_dir: &Path,
    key: &TestKey,
    relaunch: bool,
    wait: bool,
    ui_bin: Option<PathBuf>,
) -> InstallOptions {
    InstallOptions {
        install_dir: Some(install_dir.to_path_buf()),
        data_dir: Some(data_dir.to_path_buf()),
        relaunch,
        version: None,
        wait,
        ui_pid: None,
        ui_names: Vec::new(),
        ui_exit_timeout: Duration::from_millis(150),
        health_timeout: Duration::from_millis(1200),
        ui_bin,
        public_key: Some(key.pub_hex.clone()),
        cancel: CancelToken::new(),
        worker_exe: None,
    }
}

fn apply_options(data_dir: &Path, install_dir: &Path, key: &TestKey) -> ApplyOptions {
    ApplyOptions {
        install_dir: Some(install_dir.to_path_buf()),
        data_dir: Some(data_dir.to_path_buf()),
        ui_exit_timeout: Duration::from_millis(150),
        health_timeout: Duration::from_millis(1200),
        public_key: Some(key.pub_hex.clone()),
        ..ApplyOptions::default()
    }
}

fn no_staging_leftovers(data_dir: &Path) {
    let root = staged_root(data_dir);
    if let Ok(entries) = fs::read_dir(&root) {
        for e in entries {
            let name = e.unwrap().file_name().to_string_lossy().to_string();
            assert!(
                !name.starts_with('.'),
                "leftover hidden staging entry {name} in {}",
                root.display()
            );
        }
    }
}

// ---------------------------------------------------------------------------
// SemVer
// ---------------------------------------------------------------------------

#[test]
fn semver_precedence_chain_prerelease_and_build_metadata() {
    let ordered = [
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0-alpha.beta",
        "1.0.0-beta",
        "1.0.0-beta.2",
        "1.0.0-beta.11",
        "1.0.0-rc.1",
        "1.0.0",
    ];
    for i in 0..ordered.len() {
        for j in 0..ordered.len() {
            let got = compare_versions(ordered[i], ordered[j]).unwrap();
            let expected = i.cmp(&j);
            assert_eq!(got, expected, "{} vs {}", ordered[i], ordered[j]);
        }
    }
    // Numeric identifiers compare numerically; numeric < alphanumeric.
    assert_eq!(
        compare_versions("1.0.0-2", "1.0.0-11").unwrap(),
        std::cmp::Ordering::Less
    );
    assert_eq!(
        compare_versions("1.0.0-999", "1.0.0-alpha").unwrap(),
        std::cmp::Ordering::Less
    );
    // Shorter prerelease list sorts before longer with equal prefix.
    assert_eq!(
        compare_versions("2.0.0-rc", "2.0.0-rc.1").unwrap(),
        std::cmp::Ordering::Less
    );
    // Text identifiers are ASCII byte-ordered: uppercase before lowercase.
    assert_eq!(
        compare_versions("1.0.0-Alpha", "1.0.0-alpha").unwrap(),
        std::cmp::Ordering::Less
    );
    // Build metadata is ignored for precedence.
    assert_eq!(
        compare_versions("1.0.0+build.1", "1.0.0+build.2").unwrap(),
        std::cmp::Ordering::Equal
    );
    assert_eq!(
        compare_versions("1.0.0-rc.1+exp.sha.5114f85", "1.0.0-rc.1").unwrap(),
        std::cmp::Ordering::Equal
    );
    // Core tuple ordering.
    assert_eq!(
        compare_versions("0.10.0", "0.2.99").unwrap(),
        std::cmp::Ordering::Greater
    );
    assert_eq!(
        compare_versions("2.0.0-rc.1", "1.9.9").unwrap(),
        std::cmp::Ordering::Greater
    );
    // Display round-trip preserves precedence and textual form.
    for v in ordered {
        let parsed = SemVer::parse(v).unwrap();
        assert_eq!(parsed.to_string(), v);
        let reparsed = SemVer::parse(&parsed.to_string()).unwrap();
        assert_eq!(parsed, reparsed);
    }
    let with_build = SemVer::parse("1.2.3-beta.4+build.5").unwrap();
    assert_eq!(with_build.to_string(), "1.2.3-beta.4+build.5");
    assert!(with_build.build.is_some());
}

#[test]
fn semver_rejects_malformed_versions() {
    let invalid = [
        "",
        "v0.1.0",
        "1",
        "1.2",
        "1.2.3.4",
        "01.2.3",
        "1.02.3",
        "1.2.03",
        "1.2.3-",
        "1.2.3+",
        "1.2.3-01",
        "1.2.3-alpha.01",
        "1.2.3-a..b",
        "1.2.3+a..b",
        "1.2.3+b+c",
        "1.2.3-alpha_1",
        "1.2.3-alpha 1",
        "1.2.3-é",
        "99999999999999999999999999999.0.0",
        "1.2.3-99999999999999999999999999999",
        "1.2.3-abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopq",
    ];
    for bad in invalid {
        let err = SemVer::parse(bad).expect_err(&format!("expected refusal for {bad:?}"));
        assert_eq!(err.kind(), "version", "{bad:?} -> {err:?}");
        assert!(compare_versions(bad, "1.0.0").is_err());
    }
    // Over-length input (>128 chars) rejected.
    let long = format!("1.0.0-{}", "a".repeat(130));
    assert!(SemVer::parse(&long).is_err());
    // Valid edge shapes.
    for ok in [
        "0.0.0",
        "1.0.0-0",
        "1.0.0-0A",
        "1.0.0-alpha-1",
        "1.0.0+001",
        "1.0.0-x.7.z.92",
    ] {
        SemVer::parse(ok).unwrap_or_else(|e| panic!("expected valid {ok:?}: {e:?}"));
    }
}

// ---------------------------------------------------------------------------
// Signature / key files
// ---------------------------------------------------------------------------

#[test]
fn signature_adversarial_wrong_key_tamper_and_malformed_inputs() {
    let key = TestKey::new();
    let other = TestKey::new();
    let msg = b"scarpa.update/1 exact manifest bytes";

    // Hex and base64 public keys verify the same signature; optional 0x prefix and
    // surrounding whitespace are accepted, uppercase hex is accepted as a key encoding.
    let sig = key.sign(msg);
    assert_eq!(sig.len(), 128);
    assert!(sig.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
    verify_signature(msg, &sig, Some(&key.pub_hex), "m").unwrap();
    verify_signature(msg, &format!("  {sig}\n"), Some(&key.pub_hex), "m").unwrap();
    verify_signature(msg, &sig, Some(&key.pub_b64()), "m").unwrap();
    verify_signature(msg, &sig, Some(&key.pub_hex.to_uppercase()), "m").unwrap();
    verify_signature(msg, &sig, Some(&format!("0x{}", key.pub_hex)), "m").unwrap();

    // Wrong key / another keypair is refused typed.
    for e in [
        verify_signature(msg, &sig, Some(&other.pub_hex), "m").unwrap_err(),
        verify_signature(msg, &other.sign(msg), Some(&key.pub_hex), "m").unwrap_err(),
    ] {
        assert!(matches!(e, UpdateError::Signature { .. }), "{e:?}");
    }

    // Any single-byte tamper of the message or signature is refused.
    for pos in 0..msg.len() {
        let mut changed = msg.to_vec();
        changed[pos] ^= 0x01;
        let e = verify_signature(&changed, &sig, Some(&key.pub_hex), "m").unwrap_err();
        assert!(matches!(e, UpdateError::Signature { .. }), "pos {pos}: {e:?}");
    }
    let mut sig_bytes = sig.clone().into_bytes();
    for pos in [0usize, 31, 63, 64, 95, 127] {
        let orig = sig_bytes[pos];
        sig_bytes[pos] = if orig == b'0' { b'1' } else { b'0' };
        let changed = String::from_utf8(sig_bytes.clone()).unwrap();
        let e = verify_signature(msg, &changed, Some(&key.pub_hex), "m").unwrap_err();
        assert!(matches!(e, UpdateError::Signature { .. }), "sig pos {pos}: {e:?}");
        sig_bytes[pos] = orig;
    }

    // Malformed signatures: uppercase hex, too short, too long, non-hex, empty.
    let malformed_sigs = [
        sig.to_uppercase(),
        sig[..126].to_string(),
        format!("{sig}00"),
        "zz".repeat(64),
        String::new(),
        format!("{sig} "), // trimmed is fine, so append a non-hex char instead
    ];
    for bad in &malformed_sigs[..5] {
        let e = verify_signature(msg, bad, Some(&key.pub_hex), "m").unwrap_err();
        assert!(matches!(e, UpdateError::Signature { .. }), "{bad:?}: {e:?}");
    }

    // Malformed public keys (wrong length / invalid encoding).
    let bad_keys = [
        String::new(),
        "abcd".to_string(),
        "00".repeat(31),
        "00".repeat(33),
        "zz".repeat(32),
        "not-base64***".to_string(),
        base64::engine::general_purpose::STANDARD.encode([0u8; 31]),
        base64::engine::general_purpose::STANDARD.encode([0u8; 33]),
    ];
    for bad in &bad_keys {
        let e = verify_signature(msg, &sig, Some(bad), "m").unwrap_err();
        assert!(matches!(e, UpdateError::Signature { .. }), "key {bad:?}: {e:?}");
        assert!(parse_public_key(bad, "m").is_err(), "key {bad:?} parsed");
    }
    // A syntactically valid 32-byte key that is not the signer's key still fails
    // Ed25519 verification with a typed Signature error.
    let other_32 = "ff".repeat(32);
    let e = verify_signature(msg, &sig, Some(&other_32), "m").unwrap_err();
    assert!(matches!(e, UpdateError::Signature { .. }), "{e:?}");
    // Explicit key resolution accepts a syntactically valid 32-byte key or fails
    // with a typed Signature error (never panics).
    if let Err(e) = resolve_verifying_key(Some(&other_32), "m") {
        assert!(matches!(e, UpdateError::Signature { .. }), "{e:?}");
    }
}

#[test]
fn key_file_roundtrip_and_tamper_detection() {
    let dir = tempfile::tempdir().unwrap();
    let key_path = dir.path().join("nested").join("update-key.json");
    let (pub_hex, _vk) = write_key_file(&key_path, false).unwrap();
    assert_eq!(pub_hex.len(), 64);
    let text = fs::read_to_string(&key_path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["schema"], KEY_SCHEMA);
    assert_eq!(v["algorithm"], "ed25519");
    assert_eq!(v["public_key"], pub_hex);
    assert_eq!(v["private_key"].as_str().unwrap().len(), 64);

    let sk = read_key_file(&key_path).unwrap();
    let sig = sign_bytes(b"payload", &sk);
    verify_signature(b"payload", &sig, Some(&pub_hex), "m").unwrap();

    // Overwrite refused unless forced; --force replaces the key.
    let err = write_key_file(&key_path, false).unwrap_err();
    assert!(matches!(err, UpdateError::Io { .. }), "{err:?}");
    fs::write(&key_path, &text).unwrap();
    let (pub2, _) = write_key_file(&key_path, true).unwrap();
    assert_ne!(pub_hex, pub2);

    // Re-read after force works.
    let sk2 = read_key_file(&key_path).unwrap();
    verify_signature(
        b"payload",
        &sign_bytes(b"payload", &sk2),
        Some(&pub2),
        "m",
    )
    .unwrap();

    // Mismatched public_key/private_key detected.
    let mut bad = v.clone();
    bad["public_key"] = serde_json::Value::String("11".repeat(32));
    let bad_path = dir.path().join("mismatch.json");
    fs::write(&bad_path, serde_json::to_vec(&bad).unwrap()).unwrap();
    let err = read_key_file(&bad_path).unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");

    // Wrong schema/algorithm/malformed/oversized/non-UTF8 key files are typed failures.
    let mutations: Vec<(&str, Vec<u8>)> = vec![
        ("schema.json", serde_json::to_vec(&{
            let mut b = v.clone();
            b["schema"] = "scarpa.update.key/9".into();
            b
        }).unwrap()),
        ("alg.json", serde_json::to_vec(&{
            let mut b = v.clone();
            b["algorithm"] = "rsa".into();
            b
        }).unwrap()),
        ("short_priv.json", serde_json::to_vec(&{
            let mut b = v.clone();
            b["private_key"] = "00".repeat(31).into();
            b
        }).unwrap()),
        ("garbage.json", b"not json".to_vec()),
        ("nonutf8.json", vec![0xff, 0xfe, 0x00]),
        ("huge.json", vec![b' '; 4097]),
    ];
    for (name, bytes) in mutations {
        let p = dir.path().join(name);
        fs::write(&p, bytes).unwrap();
        let err = read_key_file(&p).unwrap_err();
        assert!(
            matches!(
                err,
                UpdateError::Signature { .. } | UpdateError::Limit { .. }
            ),
            "{name}: {err:?}"
        );
    }

    // sign_file writes lowercase hex + newline by default and to --out.
    let input = dir.path().join("manifest.json");
    fs::write(&input, b"hello manifest").unwrap();
    let key_path = dir.path().join("signkey.json");
    write_key_file(&key_path, true).unwrap();
    let (out_default, sig_hex, pub_hex) = sign_file(&input, &key_path, None).unwrap();
    assert_eq!(out_default, PathBuf::from(format!("{}.sig", input.display())));
    let sig_text = fs::read_to_string(&out_default).unwrap();
    assert_eq!(sig_text, format!("{sig_hex}\n"));
    assert_eq!(sig_hex.len(), 128);
    verify_signature(b"hello manifest", &sig_text, Some(&pub_hex), "m").unwrap();
    let custom = dir.path().join("custom.sig");
    let (out2, sig2, _) = sign_file(&input, &key_path, Some(&custom)).unwrap();
    assert_eq!(out2, custom);
    assert_eq!(fs::read_to_string(&out2).unwrap(), format!("{sig2}\n"));
    // Missing input / missing key are typed Io errors.
    assert!(matches!(
        sign_file(&dir.path().join("missing.json"), &key_path, None).unwrap_err(),
        UpdateError::Io { .. }
    ));
    assert!(matches!(
        sign_file(&input, &dir.path().join("missing-key.json"), None).unwrap_err(),
        UpdateError::Io { .. }
    ));
}

// ---------------------------------------------------------------------------
// Manifest schema / validation / signature-before-parse
// ---------------------------------------------------------------------------

#[test]
fn manifest_schema_validation_mutations_and_caps() {
    let artifact = b"artifact-bytes";
    let base = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", "https://example.test/a.zip", artifact)],
    );
    let valid: serde_json::Value = serde_json::from_str(&base).unwrap();
    parse_manifest(base.as_bytes(), "m").unwrap();

    // Every mutation must fail typed (Manifest or Limit), never panic.
    let mut mutations: Vec<String> = Vec::new();
    let mut push = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut x = valid.clone();
        f(&mut x);
        mutations.push(serde_json::to_string(&x).unwrap());
    };
    push(&|x| x["schema"] = "scarpa.update/2".into());
    push(&|x| x["schema"] = 1.into());
    push(&|x| x["version"] = "v0.2.0".into());
    push(&|x| x["version"] = "0.2.0-01".into());
    push(&|x| x["channel"] = "".into());
    push(&|x| x["channel"] = "  ".into());
    push(&|x| x["channel"] = "a b".into());
    push(&|x| x["channel"] = "x".repeat(33).into());
    push(&|x| x["published_at"] = "2027-01-01".into());
    push(&|x| x["published_at"] = "2027-01-01 00:00:00Z".into());
    push(&|x| x["published_at"] = 12.into());
    push(&|x| x["notes_url"] = "ftp://example.test/notes".into());
    push(&|x| x["notes_url"] = "  ".into());
    push(&|x| x["targets"] = serde_json::json!({}));
    push(&|x| x["targets"] = serde_json::json!([]));
    push(&|x| {
        x["targets"] = serde_json::json!({
            "windows x64": {"url": "https://e.test/a", "sha256": "a".repeat(64), "size": 1}
        })
    });
    push(&|x| {
        x["targets"]["windows-x64"]["url"] = "ftp://e.test/a".into();
    });
    push(&|x| {
        x["targets"]["windows-x64"]["url"] = "file:///tmp/a".into();
    });
    push(&|x| {
        x["targets"]["windows-x64"]["sha256"] = "a".repeat(63).into();
    });
    push(&|x| {
        x["targets"]["windows-x64"]["sha256"] = "g".repeat(64).into();
    });
    push(&|x| {
        x["targets"]["windows-x64"]["size"] = 0.into();
    });
    push(&|x| {
        x["targets"]["windows-x64"]["size"] = (MAX_ARTIFACT_BYTES + 1).into();
    });
    push(&|x| {
        x["targets"]["windows-x64"]
            .as_object_mut()
            .unwrap()
            .remove("size");
    });
    for (i, text) in mutations.iter().enumerate() {
        let err = parse_manifest(text.as_bytes(), "subject")
            .expect_err(&format!("mutation {i} unexpectedly parsed: {text}"));
        assert!(
            matches!(err, UpdateError::Manifest { .. } | UpdateError::Limit { .. }),
            "mutation {i}: {err:?}"
        );
    }

    // Structural/garbage bytes and caps.
    assert!(matches!(
        parse_manifest(b"not json", "m").unwrap_err(),
        UpdateError::Manifest { .. }
    ));
    assert!(matches!(
        parse_manifest(&[0xff, 0xfe, 0x00], "m").unwrap_err(),
        UpdateError::Manifest { .. }
    ));
    assert!(matches!(
        parse_manifest(&vec![b' '; (MAX_MANIFEST_BYTES + 1) as usize], "m").unwrap_err(),
        UpdateError::Limit { .. }
    ));
    // Missing fields fail.
    for text in [
        r#"{"schema":"scarpa.update/1"}"#,
        r#"{"schema":"scarpa.update/1","version":"0.2.0","channel":"stable","published_at":"2027-01-01T00:00:00Z","notes_url":"https://e.test","targets":{}}"#,
        r#"[]"#,
        r#"null"#,
    ] {
        assert!(
            matches!(
                parse_manifest(text.as_bytes(), "m").unwrap_err(),
                UpdateError::Manifest { .. }
            ),
            "{text}"
        );
    }
    // Unknown extra top-level field is tolerated by the reader.
    let mut extra = valid.clone();
    extra["future_field"] = serde_json::json!({"x": 1});
    parse_manifest(serde_json::to_string(&extra).unwrap().as_bytes(), "m").unwrap();
}

#[test]
fn manifest_published_at_rejects_out_of_range_rfc3339_values() {
    // Manifest validation promises RFC 3339 `published_at`; fields whose numeric
    // ranges cannot form a real instant must be refused, not just shape-checked.
    let artifact = b"artifact-bytes";
    let base = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", "https://example.test/a.zip", artifact)],
    );
    let v: serde_json::Value = serde_json::from_str(&base).unwrap();
    for bad in [
        "2027-13-40T99:00:00Z",
        "2027-02-30T00:00:00Z",
        "2027-01-01T25:61:61Z",
        "2027-01-01T00:00:00+25:99",
    ] {
        let mut x = v.clone();
        x["published_at"] = bad.into();
        let res = parse_manifest(serde_json::to_string(&x).unwrap().as_bytes(), "m");
        assert!(res.is_err(), "published_at {bad:?} was accepted");
    }
}

#[test]
fn manifest_signature_verified_before_parse_and_field_tamper() {
    let key = TestKey::new();
    let other = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let target = host();
    let artifact = b"payload";
    let base = manifest_json(
        "0.2.0",
        "stable",
        &[(&target, "https://example.test/a.zip", artifact)],
    );
    let v: serde_json::Value = serde_json::from_str(&base).unwrap();

    // Tampering any signed field without re-signing must fail Signature (not parse).
    let mut field_texts: Vec<String> = Vec::new();
    let mut push_field = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut x = v.clone();
        f(&mut x);
        field_texts.push(serde_json::to_string(&x).unwrap());
    };
    push_field(&|x| x["version"] = "9.9.9".into());
    push_field(&|x| x["channel"] = "beta".into());
    push_field(&|x| x["published_at"] = "2030-01-01T00:00:00Z".into());
    push_field(&|x| x["notes_url"] = "https://evil.test/x".into());
    push_field(&|x| {
        x["targets"][&target]["url"] = "https://evil.test/a.zip".into();
    });
    push_field(&|x| {
        x["targets"][&target]["sha256"] = "00".repeat(32).into();
    });
    push_field(&|x| {
        x["targets"][&target]["size"] = 99.into();
    });
    push_field(&|x| x["schema"] = "scarpa.update/2".into());
    for (i, text) in field_texts.iter().enumerate() {
        let manifest_path = write_signed_text(
            dir.path(),
            &format!("field-{i}.json"),
            &base,
            &key,
        );
        // Replace bytes after signing with the mutated bytes.
        fs::write(&manifest_path, text).unwrap();
        let err = check_update(&check_opts(
            manifest_path.display().to_string(),
            "0.1.0",
            &target,
            "stable",
            &key,
        ))
        .unwrap_err();
        assert!(matches!(err, UpdateError::Signature { .. }), "mutation {i}: {err:?}");
    }

    // Re-signing a mutated manifest with the trusted key passes the signature, and
    // then the semantic validation decides (e.g. channel mismatch is Manifest, bad
    // version is Manifest, a valid newer version is available).
    let mut channel_mut = v.clone();
    channel_mut["channel"] = "beta".into();
    let p = write_signed_text(
        dir.path(),
        "resigned-channel.json",
        &serde_json::to_string(&channel_mut).unwrap(),
        &key,
    );
    let err = check_update(&check_opts(
        p.display().to_string(),
        "0.1.0",
        &target,
        "stable",
        &key,
    ))
    .unwrap_err();
    assert!(matches!(err, UpdateError::Manifest { .. }), "{err:?}");

    // Trusted signature over garbage manifest bytes -> Manifest error (signature passed).
    let p = write_signed_bytes(dir.path(), "garbage.json", b"not json", &key);
    let err = check_update(&check_opts(
        p.display().to_string(),
        "0.1.0",
        &target,
        "stable",
        &key,
    ))
    .unwrap_err();
    assert!(matches!(err, UpdateError::Manifest { .. }), "{err:?}");

    // Untrusted signature over garbage -> Signature error before parse.
    let p = write_signed_bytes(dir.path(), "garbage-bad-sig.json", b"not json", &key);
    fs::write(
        PathBuf::from(format!("{}.sig", p.display())),
        format!("{}\n", other.sign(b"different")),
    )
    .unwrap();
    let err = check_update(&check_opts(
        p.display().to_string(),
        "0.1.0",
        &target,
        "stable",
        &key,
    ))
    .unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");

    // Missing signature file -> Io; oversized signature file -> Limit.
    let p = write_signed_text(dir.path(), "nosig.json", &base, &key);
    fs::remove_file(PathBuf::from(format!("{}.sig", p.display()))).unwrap();
    let err = check_update(&check_opts(
        p.display().to_string(),
        "0.1.0",
        &target,
        "stable",
        &key,
    ))
    .unwrap_err();
    assert!(matches!(err, UpdateError::Io { .. }), "{err:?}");

    let p = write_signed_text(dir.path(), "bigsig.json", &base, &key);
    fs::write(PathBuf::from(format!("{}.sig", p.display())), vec![b'a'; 4097]).unwrap();
    let err = check_update(&check_opts(
        p.display().to_string(),
        "0.1.0",
        &target,
        "stable",
        &key,
    ))
    .unwrap_err();
    assert!(matches!(err, UpdateError::Limit { .. }), "{err:?}");

    // Large local manifest file -> Limit before signature work.
    let big = dir.path().join("huge-manifest.json");
    fs::write(&big, vec![b' '; (MAX_MANIFEST_BYTES + 1) as usize]).unwrap();
    fs::write(
        PathBuf::from(format!("{}.sig", big.display())),
        format!("{}\n", key.sign(b"x")),
    )
    .unwrap();
    let err = check_update(&check_opts(
        big.display().to_string(),
        "0.1.0",
        &target,
        "stable",
        &key,
    ))
    .unwrap_err();
    assert!(matches!(err, UpdateError::Limit { .. }), "{err:?}");

    // Base64 public key and base64-encoded key with no padding both verify.
    let p = write_signed_text(dir.path(), "ok.json", &base, &key);
    let mut o = check_opts(p.display().to_string(), "0.1.0", &target, "stable", &key);
    o.public_key = Some(key.pub_b64());
    assert_eq!(check_update(&o).unwrap().status, "available");
    let no_pad = key.pub_b64().trim_end_matches('=').to_string();
    o.public_key = Some(no_pad);
    assert_eq!(check_update(&o).unwrap().status, "available");
}

#[test]
fn check_semver_outcomes_downgrade_channel_and_prerelease_ordering() {
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let artifact = b"artifact";
    let target = host();

    let stable_020 = write_signed_text(
        dir.path(),
        "stable-020.json",
        &manifest_json(
            "0.2.0",
            "stable",
            &[(&target, "https://example.test/a.zip", artifact)],
        ),
        &key,
    );
    // available / up_to_date / equal with build metadata in current
    let r = check_update(&check_opts(
        stable_020.display().to_string(),
        "0.1.0",
        &target,
        "stable",
        &key,
    ))
    .unwrap();
    assert_eq!(r.status, "available");
    assert_eq!(r.current_version, "0.1.0");
    assert_eq!(r.manifest_version, "0.2.0");
    assert_eq!(r.version, "0.2.0");
    assert_eq!(r.channel, "stable");
    assert_eq!(r.target, target);
    assert_eq!(r.size, artifact.len() as u64);
    assert_eq!(r.sha256, sha256_hex(artifact));
    let r = check_update(&check_opts(
        stable_020.display().to_string(),
        "0.2.0",
        &target,
        "stable",
        &key,
    ))
    .unwrap();
    assert_eq!(r.status, "up_to_date");
    let r = check_update(&check_opts(
        stable_020.display().to_string(),
        "0.2.0+local.1",
        &target,
        "stable",
        &key,
    ))
    .unwrap();
    assert_eq!(r.status, "up_to_date");

    // Downgrade is refused typed with the manifest context.
    for current in ["0.2.1", "0.3.0", "1.0.0"] {
        let err = check_update(&check_opts(
            stable_020.display().to_string(),
            current,
            &target,
            "stable",
            &key,
        ))
        .unwrap_err();
        assert_eq!(err.kind(), "version", "{current}: {err:?}");
        assert!(err.reason().contains("downgrade"), "{}", err.reason());
        assert_eq!(err.context("check"), stable_020.display().to_string());
        assert_eq!(err.exit_code(), 1);
    }
    // Prerelease current is lower than the final release.
    let r = check_update(&check_opts(
        stable_020.display().to_string(),
        "0.2.0-rc.1",
        &target,
        "stable",
        &key,
    ))
    .unwrap();
    assert_eq!(r.status, "available");

    // Pre-release manifest for beta channel is available; stable channel rejects it.
    let beta_manifest = write_signed_text(
        dir.path(),
        "beta.json",
        &manifest_json(
            "0.2.0-beta.1",
            "beta",
            &[(&target, "https://example.test/b.zip", artifact)],
        ),
        &key,
    );
    let r = check_update(&check_opts(
        beta_manifest.display().to_string(),
        "0.1.0",
        &target,
        "beta",
        &key,
    ))
    .unwrap();
    assert_eq!(r.status, "available");
    assert_eq!(r.channel, "beta");
    // Channel mismatch in both directions.
    for (manifest_path, requested) in [
        (beta_manifest.display().to_string(), "stable"),
        (stable_020.display().to_string(), "beta"),
    ] {
        let err = check_update(&check_opts(manifest_path, "0.1.0", &target, requested, &key))
            .unwrap_err();
        assert!(matches!(err, UpdateError::Manifest { .. }), "{err:?}");
    }

    // Numeric pre-release ordering drives upgrade/downgrade decisions.
    let beta2 = write_signed_text(
        dir.path(),
        "beta2.json",
        &manifest_json(
            "0.2.0-beta.2",
            "beta",
            &[(&target, "https://example.test/b.zip", artifact)],
        ),
        &key,
    );
    let err = check_update(&check_opts(
        beta2.display().to_string(),
        "0.2.0-beta.11",
        &target,
        "beta",
        &key,
    ))
    .unwrap_err();
    assert_eq!(err.kind(), "version", "{err:?}");
    let r = check_update(&check_opts(
        beta2.display().to_string(),
        "0.2.0-beta.1",
        &target,
        "beta",
        &key,
    ))
    .unwrap();
    assert_eq!(r.status, "available");
    let alpha = write_signed_text(
        dir.path(),
        "alpha.json",
        &manifest_json(
            "0.2.0-alpha",
            "alpha",
            &[(&target, "https://example.test/a.zip", artifact)],
        ),
        &key,
    );
    let err = check_update(&check_opts(
        alpha.display().to_string(),
        "0.2.0-alpha.1",
        &target,
        "alpha",
        &key,
    ))
    .unwrap_err();
    assert_eq!(err.kind(), "version", "{err:?}");

    // Missing host target entry: the manifest lists another supported target only.
    let other_target = if target == "windows-x64" {
        "macos-arm64"
    } else {
        "windows-x64"
    };
    let other_only = write_signed_text(
        dir.path(),
        "other-target-only.json",
        &manifest_json(
            "0.2.0",
            "stable",
            &[(other_target, "https://example.test/other.bin", artifact)],
        ),
        &key,
    );
    let err = check_update(&check_opts(
        other_only.display().to_string(),
        "0.1.0",
        &target,
        "stable",
        &key,
    ))
    .unwrap_err();
    assert!(matches!(err, UpdateError::Manifest { .. }), "{err:?}");
    // Unsupported explicit target, garbage current.
    let err = check_update(&check_opts(
        stable_020.display().to_string(),
        "0.1.0",
        "windows-arm64",
        "stable",
        &key,
    ))
    .unwrap_err();
    assert!(matches!(err, UpdateError::Unsupported(_)), "{err:?}");
    let err = check_update(&check_opts(
        stable_020.display().to_string(),
        "garbage",
        &target,
        "stable",
        &key,
    ))
    .unwrap_err();
    assert_eq!(err.kind(), "version", "{err:?}");
    assert_eq!(err.context("check"), stable_020.display().to_string());
}

#[test]
fn stable_channel_refuses_prerelease_manifest_versions() {
    // docs/paper-loop/versioning.md: "only the beta update channel accepts them.
    // Stable channel refuses pre-release versions."
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let artifact = b"artifact";
    let target = host();
    let manifest = write_signed_text(
        dir.path(),
        "stable-prerelease.json",
        &manifest_json(
            "0.2.0-beta.1",
            "stable",
            &[(&target, "https://example.test/a.zip", artifact)],
        ),
        &key,
    );
    let result = check_update(&check_opts(
        manifest.display().to_string(),
        "0.1.0",
        &target,
        "stable",
        &key,
    ));
    assert!(
        result.is_err(),
        "stable channel accepted a pre-release manifest version: {result:?}"
    );
    let err = result.unwrap_err();
    assert!(
        matches!(err, UpdateError::Manifest { .. } | UpdateError::VersionAt { .. }),
        "{err:?}"
    );
}

// ---------------------------------------------------------------------------
// Download / staging
// ---------------------------------------------------------------------------

#[test]
fn download_stages_valid_artifact_verifies_and_replaces_atomically() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let other = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let target = host();
    let artifact = make_host_artifact(&target);
    let ext = if target == "windows-x64" { "zip" } else { "tar.gz" };
    let art_path = format!("/scarpa-0.2.0-{target}.{ext}");
    fixture.route_bytes(&art_path, artifact.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[(&target, &fixture.url(&art_path), &artifact)],
    );
    let manifest_path = write_signed_text(dir.path(), "manifest.json", &text, &key);
    let opts = DownloadOptions {
        manifest: Some(manifest_path.display().to_string()),
        signature: None,
        target: Some(target.clone()),
        channel: "stable".to_string(),
        current: Some("0.1.0".to_string()),
        install_dir: None,
        data_dir: Some(data.clone()),
        public_key: Some(key.pub_hex.clone()),
        network: fast_net(),
        cancel: CancelToken::new(),
    };
    let report = download_update(&opts).unwrap();
    assert_eq!(report.status, "staged");
    assert_eq!(report.version, "0.2.0");
    assert_eq!(report.target, target);
    assert_eq!(report.channel, "stable");
    assert_eq!(report.sha256, sha256_hex(&artifact));
    assert_eq!(report.size, artifact.len() as u64);
    assert_eq!(report.url, fixture.url(&art_path));
    assert_eq!(report.manifest_source, manifest_path.display().to_string());
    let staged = PathBuf::from(&report.staged_dir);
    assert_eq!(staged, staged_root(&data).join("0.2.0"));
    assert_eq!(PathBuf::from(&report.payload_dir), staged.join("payload"));

    // Stored files: staged.json, exact signed manifest + sig, no artifact archive,
    // payload extracted with content intact.
    assert!(staged.join("staged.json").is_file());
    assert_eq!(
        fs::read(staged.join("manifest.json")).unwrap(),
        text.as_bytes()
    );
    assert_eq!(
        fs::read_to_string(staged.join("manifest.json.sig")).unwrap(),
        format!("{}\n", key.sign(text.as_bytes()))
    );
    assert!(!staged.join("artifact").exists());
    let layout_entry = staged_payload_path(&staged, &target, "new-marker.txt");
    assert_eq!(fs::read(&layout_entry).unwrap(), b"new payload marker");
    let meta: serde_json::Value =
        serde_json::from_slice(&fs::read(staged.join("staged.json")).unwrap()).unwrap();
    assert_eq!(meta["schema"], STAGED_SCHEMA);
    assert_eq!(meta["version"], "0.2.0");
    assert_eq!(meta["manifest_version"], "0.2.0");
    assert_eq!(meta["target"], target.as_str());
    assert_eq!(meta["payload_dir"], "payload");
    assert_eq!(meta["sha256"], sha256_hex(&artifact));
    assert_eq!(meta["size"], artifact.len() as u64);
    assert!(meta["staged_at"].as_str().unwrap().ends_with('Z'));

    // Re-verification against the stored signed manifest succeeds with the right key
    // and fails with another key; list_staged reports validity.
    verify_staged(&staged, Some(&key.pub_hex)).unwrap();
    let err = verify_staged(&staged, Some(&other.pub_hex)).unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
    let listed = list_staged(&data, Some(&key.pub_hex)).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].valid, "{:?}", listed[0].problem);
    assert_eq!(listed[0].version, "0.2.0");
    assert_eq!(listed[0].size, Some(artifact.len() as u64));
    no_staging_leftovers(&data);

    // Same-version re-download replaces the staged dir atomically with new bytes.
    let artifact2 = target_artifact_bytes(
        &target,
        &[
            ("new-marker.txt", b"replacement marker"),
            ("second.txt", b"second file"),
        ],
    );
    let art2_path = format!("/scarpa-0.2.0-{target}-v2.{ext}");
    fixture.route_bytes(&art2_path, artifact2.clone());
    let text2 = manifest_json(
        "0.2.0",
        "stable",
        &[(&target, &fixture.url(&art2_path), &artifact2)],
    );
    let manifest2 = write_signed_text(dir.path(), "manifest2.json", &text2, &key);
    let mut opts2 = opts.clone();
    opts2.manifest = Some(manifest2.display().to_string());
    let report2 = download_update(&opts2).unwrap();
    assert_eq!(report2.sha256, sha256_hex(&artifact2));
    let replacement_marker = staged_payload_path(&staged, &target, "new-marker.txt");
    let replacement_second = staged_payload_path(&staged, &target, "second.txt");
    assert_eq!(fs::read(&replacement_marker).unwrap(), b"replacement marker");
    assert!(replacement_second.is_file());
    assert_eq!(
        fs::read(staged.join("manifest.json")).unwrap(),
        text2.as_bytes()
    );
    verify_staged(&staged, Some(&key.pub_hex)).unwrap();
    no_staging_leftovers(&data);

    // Channel mismatch and downgrade refusals leave staging unchanged.
    let beta_text = manifest_json(
        "0.2.0",
        "beta",
        &[(&target, &fixture.url(&art2_path), &artifact2)],
    );
    let beta_path = write_signed_text(dir.path(), "manifest-beta.json", &beta_text, &key);
    let mut bad_channel = opts2.clone();
    bad_channel.manifest = Some(beta_path.display().to_string());
    let err = download_update(&bad_channel).unwrap_err();
    assert!(matches!(err, UpdateError::Manifest { .. }), "{err:?}");
    let mut downgrade = opts2.clone();
    downgrade.current = Some("0.3.0".to_string());
    let err = download_update(&downgrade).unwrap_err();
    assert_eq!(err.kind(), "version", "{err:?}");
    assert!(err.reason().contains("downgrade"), "{}", err.reason());
    assert_eq!(fs::read(&replacement_marker).unwrap(), b"replacement marker");
    no_staging_leftovers(&data);
}

#[test]
fn download_checksum_size_corrupt_and_malicious_archives_leave_no_partials() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");

    // Pre-stage a known-good v0.2.0 payload so we can prove failures preserve it.
    let seed = stage_update(&fixture, &key, dir.path(), &data, "0.2.0", "windows-x64", "stable")
        .expect("seed staging");
    let staged = PathBuf::from(seed.staged_dir);
    let manifest_before = fs::read(staged.join("manifest.json")).unwrap();

    // Helper staging a signed manifest for an explicit target (the route must already
    // be registered by the caller).
    let stage_manifest = |version: &str,
                          target: &str,
                          manifest_bytes: &[u8],
                          key: &TestKey| {
        let manifest_path = write_signed_bytes(
            dir.path(),
            &format!("custom-{version}-{target}.json"),
            manifest_bytes,
            key,
        );
        let opts = DownloadOptions {
            manifest: Some(manifest_path.display().to_string()),
            signature: None,
            target: Some(target.to_string()),
            channel: "stable".to_string(),
            current: None,
            install_dir: None,
            data_dir: Some(data.clone()),
            public_key: Some(key.pub_hex.clone()),
            network: fast_net(),
            cancel: CancelToken::new(),
        };
        download_update(&opts)
    };

    // Wrong sha256 (same size).
    let target = "windows-x64";
    let good = make_zip_files(&[("new-marker.txt", b"ok")]);
    let bad_bytes = make_zip_files(&[("new-marker.txt", b"no")]);
    let mut v: serde_json::Value = serde_json::from_str(&manifest_json(
        "0.2.0",
        "stable",
        &[(target, "https://placeholder.test/a.zip", &good)],
    ))
    .unwrap();
    v["targets"][target]["url"] = fixture.url("/wrong-sha.zip").into();
    // Keep size matching bad_bytes, sha256 of good bytes.
    v["targets"][target]["size"] = bad_bytes.len().into();
    assert_eq!(good.len(), bad_bytes.len());
    fixture.route_bytes("/wrong-sha.zip", bad_bytes.clone());
    let manifest_path = write_signed_text(
        dir.path(),
        "manifest-wrong-sha.json",
        &serde_json::to_string(&v).unwrap(),
        &key,
    );
    let opts_base = DownloadOptions {
        manifest: Some(manifest_path.display().to_string()),
        signature: None,
        target: Some(target.to_string()),
        channel: "stable".to_string(),
        current: None,
        install_dir: None,
        data_dir: Some(data.clone()),
        public_key: Some(key.pub_hex.clone()),
        network: fast_net(),
        cancel: CancelToken::new(),
    };
    let err = download_update(&opts_base).unwrap_err();
    assert!(matches!(err, UpdateError::Checksum { .. }), "{err:?}");
    assert_eq!(
        fs::read(staged.join("manifest.json")).unwrap(),
        manifest_before,
        "failed checksum must leave the previous staged state intact"
    );
    no_staging_leftovers(&data);

    // Wrong size (manifest size larger than served bytes).
    let mut v: serde_json::Value = serde_json::from_str(&manifest_json(
        "0.2.0",
        "stable",
        &[(target, "https://placeholder.test/a.zip", &good)],
    ))
    .unwrap();
    v["targets"][target]["url"] = fixture.url("/wrong-size.zip").into();
    v["targets"][target]["size"] = (good.len() as u64 + 5).into();
    fixture.route_bytes("/wrong-size.zip", good.clone());
    let manifest_path = write_signed_text(
        dir.path(),
        "manifest-wrong-size.json",
        &serde_json::to_string(&v).unwrap(),
        &key,
    );
    let mut opts = opts_base.clone();
    opts.manifest = Some(manifest_path.display().to_string());
    let err = download_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::SizeMismatch { .. }), "{err:?}");
    // Content-Length header disagreeing with expected size -> SizeMismatch early.
    let mut v2 = v.clone();
    v2["targets"][target]["url"] = fixture.url("/bad-cl.zip").into();
    v2["targets"][target]["size"] = good.len().into();
    fixture.route(
        "/bad-cl.zip",
        HttpRoute {
            declared_len: Some(good.len() + 1),
            ..HttpRoute::ok(good.clone())
        },
    );
    let manifest_path = write_signed_text(
        dir.path(),
        "manifest-bad-cl.json",
        &serde_json::to_string(&v2).unwrap(),
        &key,
    );
    opts.manifest = Some(manifest_path.display().to_string());
    let err = download_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::SizeMismatch { .. }), "{err:?}");
    assert_eq!(fs::read(staged.join("manifest.json")).unwrap(), manifest_before);
    no_staging_leftovers(&data);

    // Corrupt archive (valid size/sha) -> typed Archive error, no staged partial.
    let corrupt = b"this is not an archive at all".to_vec();
    let text = manifest_json(
        "0.2.1",
        "stable",
        &[("windows-x64", &fixture.url("/corrupt.zip"), &corrupt)],
    );
    fixture.route_bytes("/corrupt.zip", corrupt);
    let err = stage_manifest("0.2.1", "windows-x64", text.as_bytes(), &key).unwrap_err();
    assert!(
        matches!(err, UpdateError::Archive { .. } | UpdateError::Staged(_)),
        "{err:?}"
    );
    assert!(!staged_root(&data).join("0.2.1").exists());
    no_staging_leftovers(&data);

    // Malicious zip traversal: no staging dir created, no outside write.
    let traversal_zip = make_zip_files(&[("../evil.txt", b"escape")]);
    let text = manifest_json(
        "0.2.2",
        "stable",
        &[(
            "windows-x64",
            &fixture.url("/traversal.zip"),
            &traversal_zip,
        )],
    );
    fixture.route_bytes("/traversal.zip", traversal_zip);
    let err = stage_manifest("0.2.2", "windows-x64", text.as_bytes(), &key).unwrap_err();
    assert!(matches!(err, UpdateError::Archive { .. }), "{err:?}");
    assert!(!staged_root(&data).join("0.2.2").exists());
    assert!(!data.join("evil.txt").exists());
    assert!(!dir.path().join("evil.txt").exists());
    no_staging_leftovers(&data);

    // Malicious tar.gz symlink for linux-x64 target.
    let symlink_tar = make_tar_gz_entries(&[
        tar_file("new-marker.txt", b"x"),
        tar_link("link", "/etc/passwd", false),
    ]);
    let text = manifest_json(
        "0.2.3",
        "stable",
        &[("linux-x64", &fixture.url("/symlink.tar.gz"), &symlink_tar)],
    );
    fixture.route_bytes("/symlink.tar.gz", symlink_tar);
    let err = stage_manifest("0.2.3", "linux-x64", text.as_bytes(), &key).unwrap_err();
    assert!(matches!(err, UpdateError::Archive { .. }), "{err:?}");
    assert!(!staged_root(&data).join("0.2.3").exists());
    no_staging_leftovers(&data);

    // macOS payload missing Scarpa.app -> typed Staged refusal.
    let flat_tar = make_tar_gz_entries(&[tar_file("scarpa-ui", b"x")]);
    let text = manifest_json(
        "0.2.4",
        "stable",
        &[("macos-arm64", &fixture.url("/flat-mac.tar.gz"), &flat_tar)],
    );
    fixture.route_bytes("/flat-mac.tar.gz", flat_tar);
    let err = stage_manifest("0.2.4", "macos-arm64", text.as_bytes(), &key).unwrap_err();
    assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");
    assert!(!staged_root(&data).join("0.2.4").exists());

    // Zip with only directory entries -> payload has no regular files.
    let dirs_only = make_zip(&[ZipItem::Dir("empty/")]);
    let text = manifest_json(
        "0.2.5",
        "stable",
        &[("windows-x64", &fixture.url("/dirs-only.zip"), &dirs_only)],
    );
    fixture.route_bytes("/dirs-only.zip", dirs_only);
    let err = stage_manifest("0.2.5", "windows-x64", text.as_bytes(), &key).unwrap_err();
    assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");
    assert!(!staged_root(&data).join("0.2.5").exists());

    // Signature failure must be detected before the artifact URL is fetched.
    let guard_art = make_zip_files(&[("new-marker.txt", b"never fetched")]);
    let text = manifest_json(
        "0.2.6",
        "stable",
        &[("windows-x64", &fixture.url("/never.zip"), &guard_art)],
    );
    fixture.route_bytes("/never.zip", guard_art.clone());
    let p = write_signed_text(dir.path(), "bad-sig.json", &text, &key);
    fs::write(
        PathBuf::from(format!("{}.sig", p.display())),
        format!("{}\n", "00".repeat(64)),
    )
    .unwrap();
    let mut bad_sig_opts = opts_base.clone();
    bad_sig_opts.manifest = Some(p.display().to_string());
    let err = download_update(&bad_sig_opts).unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
    assert_eq!(fixture.hits("/never.zip"), 0, "artifact fetched before signature check");
    assert_eq!(fs::read(staged.join("manifest.json")).unwrap(), manifest_before);
    // The seed staging still verifies.
    verify_staged(&staged, Some(&key.pub_hex)).unwrap();
}

// ---------------------------------------------------------------------------
// Archive safety
// ---------------------------------------------------------------------------

#[test]
fn safe_relative_path_rules_and_normalization() {
    let limits = ExtractLimits::default();
    let ok = |raw: &str| safe_relative_path(raw, &limits, "a").unwrap();
    let err = |raw: &str| safe_relative_path(raw, &limits, "a").unwrap_err();

    assert_eq!(ok("a/b.txt"), Some(PathBuf::from("a").join("b.txt")));
    assert_eq!(ok("a\\b.txt"), Some(PathBuf::from("a").join("b.txt")));
    assert_eq!(ok("a//./b.txt"), Some(PathBuf::from("a").join("b.txt")));
    assert_eq!(ok("dir/"), Some(PathBuf::from("dir")));
    assert_eq!(ok("./"), None);
    assert_eq!(ok("."), None);

    for bad in [
        "",
        "/abs",
        "\\abs",
        "C:/x",
        "C:x",
        "c:",
        "//server/share/x",
        "a/../b",
        "a\\..\\b",
        "..",
        "../",
        "a/./../b",
        "a/b:c",
        "a/CON",
        "CON.txt",
        "NUL",
        "aux.log",
        "COM1",
        "LPT9.txt",
        "a/b.",
        "a/b ",
        "a/\u{0}b",
    ] {
        let e = err(bad);
        assert!(matches!(e, UpdateError::Archive { .. }), "{bad:?} -> {e:?}");
    }
    // Depth and length caps.
    let deep = (0..(limits.max_path_components + 1))
        .map(|i| format!("d{i}"))
        .collect::<Vec<_>>()
        .join("/");
    assert!(matches!(
        err(&deep),
        UpdateError::Archive { .. }
    ));
    let too_long = "a".repeat(limits.max_path_chars + 1);
    assert!(matches!(err(&too_long), UpdateError::Archive { .. }));
    // Custom limits are honoured.
    let small = ExtractLimits {
        max_path_components: 2,
        max_path_chars: 10,
        ..ExtractLimits::default()
    };
    assert!(safe_relative_path("a/b", &small, "a").unwrap().is_some());
    assert!(matches!(
        safe_relative_path("a/b/c", &small, "a").unwrap_err(),
        UpdateError::Archive { .. }
    ));
    assert!(matches!(
        safe_relative_path("abcdefghijk", &small, "a").unwrap_err(),
        UpdateError::Archive { .. }
    ));
}

#[test]
fn archive_extraction_refuses_traversal_links_specials_duplicates_and_limits() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("out");
    fs::create_dir_all(&dest).unwrap();
    let archive = dir.path().join("archive.bin");

    let assert_refused = |kind: ArchiveKind,
                          bytes: &[u8],
                          limits: &ExtractLimits,
                          what: &str| {
        let path = dir.path().join(format!("{what}.bin"));
        fs::write(&path, bytes).unwrap();
        let out = dir.path().join(format!("out-{what}"));
        fs::create_dir_all(&out).unwrap();
        let err = extract_archive_with_limits(kind, &path, &out, limits)
            .expect_err(&format!("{what} unexpectedly extracted"));
        assert!(
            matches!(err, UpdateError::Archive { .. } | UpdateError::Limit { .. }),
            "{what}: {err:?}"
        );
    };
    let default_limits = ExtractLimits::default();

    // Zip: traversal (both separators), absolute, drive, symlink, duplicate
    // normalized paths, reserved names, encrypted-like special mode.
    let zip_cases: Vec<(&str, Vec<u8>)> = vec![
        ("zip-dotdot-slash", make_zip_files(&[("../evil.txt", b"x")])),
        (
            "zip-dotdot-backslash",
            make_zip_files(&[("..\\evil.txt", b"x")]),
        ),
        ("zip-abs", make_zip_files(&[("/etc/evil", b"x")])),
        ("zip-drive", make_zip_files(&[("C:/evil.txt", b"x")])),
        ("zip-drive-rel", make_zip_files(&[("C:evil.txt", b"x")])),
        (
            "zip-symlink",
            make_zip(&[ZipItem::Symlink("link", "../outside")]),
        ),
        (
            "zip-colon",
            make_zip_files(&[("file.txt:stream", b"x")]),
        ),
        ("zip-reserved", make_zip_files(&[("NUL.txt", b"x")])),
        (
            "zip-nested-dotdot",
            make_zip_files(&[("a/b/../../../evil.txt", b"x")]),
        ),
    ];
    for (name, bytes) in zip_cases {
        assert_refused(ArchiveKind::Zip, &bytes, &default_limits, name);
    }

    // Duplicate normalized entries in zip (a//b and a/b normalize identically).
    let mut zip_dup = Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut zip_dup);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        w.start_file("a//b.txt", opts).unwrap();
        w.write_all(b"one").unwrap();
        w.start_file("a/b.txt", opts).unwrap();
        w.write_all(b"two").unwrap();
        w.finish().unwrap();
    }
    assert_refused(
        ArchiveKind::Zip,
        &zip_dup.into_inner(),
        &default_limits,
        "zip-duplicate-normalized",
    );

    // Tar.gz: traversal, absolute, drive, symlink, hardlink, fifo/char special,
    // duplicates, non-UTF8 path.
    let tar_cases: Vec<(&str, Vec<u8>)> = vec![
        (
            "tar-dotdot",
            make_tar_gz_entries(&[tar_file("../evil.txt", b"x")]),
        ),
        (
            "tar-dotdot-backslash",
            make_tar_gz_entries(&[tar_file("a\\..\\evil.txt", b"x")]),
        ),
        (
            "tar-abs",
            make_tar_gz_entries(&[tar_file("/etc/evil", b"x")]),
        ),
        (
            "tar-drive",
            make_tar_gz_entries(&[tar_file("C:/evil.txt", b"x")]),
        ),
        (
            "tar-symlink",
            make_tar_gz_entries(&[tar_link("link", "../outside", false)]),
        ),
        (
            "tar-hardlink",
            make_tar_gz_entries(&[
                tar_file("real.txt", b"x"),
                tar_link("hard", "real.txt", true),
            ]),
        ),
        (
            "tar-fifo",
            make_tar_gz_entries(&[tar_special("pipe", b'6')]),
        ),
        (
            "tar-char",
            make_tar_gz_entries(&[tar_special("cdev", b'3')]),
        ),
        (
            "tar-duplicate",
            make_tar_gz_entries(&[tar_file("dup.txt", b"1"), tar_file("dup.txt", b"2")]),
        ),
        (
            "tar-duplicate-normalized",
            make_tar_gz_entries(&[
                tar_file("a//b.txt", b"1"),
                tar_file("./a/b.txt", b"2"),
            ]),
        ),
        (
            "tar-nonutf8",
            make_tar_gz_entries(&[tar_raw_name(b"bad-\xff.txt", b"x")]),
        ),
        (
            "tar-dir-file-collision",
            make_tar_gz_entries(&[tar_dir("d/"), tar_file("d", b"x")]),
        ),
    ];
    for (name, bytes) in tar_cases {
        assert_refused(ArchiveKind::TarGz, &bytes, &default_limits, name);
    }

    // Corrupt / truncated archives are typed Archive errors.
    let good_zip = make_zip_files(&[("a.txt", b"hello world")]);
    let truncated_zip = good_zip[..good_zip.len() / 2].to_vec();
    assert_refused(ArchiveKind::Zip, &truncated_zip, &default_limits, "zip-truncated");
    assert_refused(ArchiveKind::Zip, b"garbage", &default_limits, "zip-garbage");
    let good_tar = make_tar_gz_entries(&[tar_file("a.txt", b"hello world")]);
    assert_refused(
        ArchiveKind::TarGz,
        &good_tar[..good_tar.len() / 2],
        &default_limits,
        "tar-truncated-gz",
    );
    assert_refused(
        ArchiveKind::TarGz,
        b"not gzip at all",
        &default_limits,
        "tar-garbage",
    );

    // Limits: entry count, per-file size, total size.
    let small_entries = ExtractLimits {
        max_entries: 2,
        ..ExtractLimits::default()
    };
    let three_zip = make_zip_files(&[("a", b"1"), ("b", b"2"), ("c", b"3")]);
    assert_refused(ArchiveKind::Zip, &three_zip, &small_entries, "zip-entries-cap");
    let three_tar = make_tar_gz_entries(&[
        tar_file("a", b"1"),
        tar_file("b", b"2"),
        tar_file("c", b"3"),
    ]);
    assert_refused(ArchiveKind::TarGz, &three_tar, &small_entries, "tar-entries-cap");

    let small_file = ExtractLimits {
        max_file_bytes: 4,
        ..ExtractLimits::default()
    };
    let big_zip = make_zip_files(&[("a", b"12345")]);
    assert_refused(ArchiveKind::Zip, &big_zip, &small_file, "zip-file-cap");
    let big_tar = make_tar_gz_entries(&[tar_file("a", b"12345")]);
    assert_refused(ArchiveKind::TarGz, &big_tar, &small_file, "tar-file-cap");

    let small_total = ExtractLimits {
        max_total_bytes: 6,
        ..ExtractLimits::default()
    };
    let total_zip = make_zip_files(&[("a", b"1234"), ("b", b"5678")]);
    assert_refused(ArchiveKind::Zip, &total_zip, &small_total, "zip-total-cap");
    let total_tar = make_tar_gz_entries(&[tar_file("a", b"1234"), tar_file("b", b"5678")]);
    assert_refused(ArchiveKind::TarGz, &total_tar, &small_total, "tar-total-cap");

    // Ensure no file escaped above the extraction root.
    assert!(!dir.path().join("evil.txt").exists());
    assert!(!dir.path().join("outside").exists());

    // Valid archives extract with exact bytes and report counts.
    let out_zip = dir.path().join("valid-zip");
    fs::create_dir_all(&out_zip).unwrap();
    let good_zip = make_zip_files(&[("nested/a.txt", b"hello"), ("b.bin", &[0u8, 1, 2])]);
    fs::write(&archive, &good_zip).unwrap();
    let rep = extract_archive(ArchiveKind::Zip, &archive, &out_zip).unwrap();
    assert_eq!(rep.files, 2);
    assert_eq!(rep.bytes, 8);
    assert_eq!(fs::read(out_zip.join("nested").join("a.txt")).unwrap(), b"hello");
    assert_eq!(fs::read(out_zip.join("b.bin")).unwrap(), vec![0u8, 1, 2]);

    let out_tar = dir.path().join("valid-tar");
    fs::create_dir_all(&out_tar).unwrap();
    let good_tar = make_tar_gz_entries(&[
        tar_dir("d/"),
        tar_file("d/a.txt", b"tar-bytes"),
        tar_file("top.txt", b"top"),
    ]);
    fs::write(&archive, &good_tar).unwrap();
    let rep = extract_archive(ArchiveKind::TarGz, &archive, &out_tar).unwrap();
    assert_eq!(rep.files, 2);
    assert_eq!(rep.dirs, 1);
    assert_eq!(rep.bytes, 12);
    assert_eq!(fs::read(out_tar.join("d").join("a.txt")).unwrap(), b"tar-bytes");
}

#[test]
fn target_artifact_builders_match_payload_layout_for_every_target() {
    // Guards the cross-host artifact builders: Windows zip and Linux (x64/arm64)
    // tar.gz are flat, while macOS tar.gz must wrap files in Scarpa.app/Contents/MacOS/.
    for target in ["windows-x64", "linux-x64", "linux-arm64", "macos-arm64"] {
        let bytes = target_artifact_bytes(
            target,
            &[
                ("new-marker.txt", b"new payload marker"),
                ("second.txt", b"second file"),
            ],
        );
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join(format!("artifact-{target}"));
        fs::write(&archive, &bytes).unwrap();
        let staged = dir.path().join("staged");
        let payload = staged.join("payload");
        fs::create_dir_all(&payload).unwrap();
        let kind = archive_kind_for_target(target).unwrap();
        extract_archive(kind, &archive, &payload).unwrap();
        validate_payload_layout(target, &payload).unwrap();
        let marker = staged_payload_path(&staged, target, "new-marker.txt");
        assert_eq!(fs::read(&marker).unwrap(), b"new payload marker", "{target}");
        assert!(
            staged_payload_path(&staged, target, "second.txt").is_file(),
            "{target}"
        );
        if target == "macos-arm64" {
            assert_eq!(
                marker,
                payload
                    .join("Scarpa.app")
                    .join("Contents")
                    .join("MacOS")
                    .join("new-marker.txt")
            );
        } else {
            assert_eq!(marker, payload.join("new-marker.txt"));
        }
    }
}

#[test]
fn payload_layout_and_copy_tree_rules() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    let err = validate_payload_layout("windows-x64", &empty).unwrap_err();
    assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");

    // macOS requires a plain Scarpa.app directory.
    let mac_missing = dir.path().join("mac-missing");
    fs::create_dir_all(&mac_missing).unwrap();
    fs::write(mac_missing.join("file.txt"), b"x").unwrap();
    let err = validate_payload_layout("macos-arm64", &mac_missing).unwrap_err();
    assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");
    let mac_file = dir.path().join("mac-file");
    fs::create_dir_all(&mac_file).unwrap();
    fs::write(mac_file.join("Scarpa.app"), b"not a dir").unwrap();
    let err = validate_payload_layout("macos-arm64", &mac_file).unwrap_err();
    assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");
    let mac_ok = dir.path().join("mac-ok");
    fs::create_dir_all(mac_ok.join("Scarpa.app").join("Contents")).unwrap();
    fs::write(
        mac_ok.join("Scarpa.app").join("Contents").join("bin"),
        b"x",
    )
    .unwrap();
    validate_payload_layout("macos-arm64", &mac_ok).unwrap();
    validate_payload_layout("linux-x64", &mac_ok).unwrap();

    // Payload path itself non-directory.
    let file_path = dir.path().join("plain-file");
    fs::write(&file_path, b"x").unwrap();
    assert!(validate_payload_layout("windows-x64", &file_path).is_err());

    // copy_payload_tree copies nested trees, refuses existing destination and file source.
    let src = dir.path().join("src");
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::write(src.join("a.txt"), b"alpha").unwrap();
    fs::write(src.join("sub").join("b.bin"), b"beta").unwrap();
    let dst = dir.path().join("dst");
    let rep = copy_payload_tree(&src, &dst).unwrap();
    assert_eq!(rep.files, 2);
    assert_eq!(rep.bytes, 9);
    assert_eq!(fs::read(dst.join("sub").join("b.bin")).unwrap(), b"beta");
    assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"alpha");
    let err = copy_payload_tree(&src, &dst).unwrap_err();
    assert!(matches!(err, UpdateError::Io { .. }), "{err:?}");
    let err = copy_payload_tree(&file_path, &dir.path().join("dst2")).unwrap_err();
    assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");
}

// ---------------------------------------------------------------------------
// Network policy / redirects / timeouts / cancel
// ---------------------------------------------------------------------------

#[test]
fn url_validation_and_redirect_policy() {
    // Pure URL policy.
    for ok in [
        "https://example.test/a.json",
        "HTTPS://Example.test/a",
        "http://127.0.0.1:8080/a",
        "http://localhost/a",
        "http://[::1]:9000/a",
        "HTTP://LOCALHOST/a",
        "https://example.test/",
    ] {
        validate_url(ok).unwrap_or_else(|e| panic!("expected allowed {ok}: {e:?}"));
    }
    for bad in [
        "http://example.test/a",
        "http://127.0.0.2/a",
        "http://localhost.evil.test/a",
        "http://127.0.0.1.evil.test/a",
        "http://[::2]:80/a",
        "https://user@example.test/a",
        "ftp://example.test/a",
        "file:///etc/passwd",
        "https:///nohost",
        "https://",
        "https://example.test/a b",
        "https://example.test/a\nb",
    ] {
        let e = validate_url(bad).expect_err(&format!("expected refused {bad:?}"));
        assert!(matches!(e, UpdateError::Network { .. }), "{bad:?}: {e:?}");
    }

    let fixture = HttpFixture::new();
    // Five redirects are followed; six are refused.
    fixture.route_redirect("/r0", "/r1");
    fixture.route_redirect("/r1", "/r2");
    fixture.route_redirect("/r2", "/r3");
    fixture.route_redirect("/r3", "/r4");
    fixture.route_redirect("/r4", "/final");
    fixture.route_bytes("/final", b"reached".to_vec());
    let net = fast_net();
    let cancel = CancelToken::new();
    let bytes = fetch_url_bytes(&fixture.url("/r0"), 1024, "body", &net, &cancel).unwrap();
    assert_eq!(bytes, b"reached");
    assert_eq!(MAX_REDIRECTS, 5);

    fixture.route_redirect("/s0", "/s1");
    fixture.route_redirect("/s1", "/s2");
    fixture.route_redirect("/s2", "/s3");
    fixture.route_redirect("/s3", "/s4");
    fixture.route_redirect("/s4", "/r0"); // now 6 hops from /s0 to /final (s0..s4 + r0)
    let err = fetch_url_bytes(&fixture.url("/s0"), 1024, "body", &net, &cancel).unwrap_err();
    assert!(matches!(err, UpdateError::Network { .. }), "{err:?}");
    assert!(err.reason().contains("too many redirects"), "{}", err.reason());

    // Relative redirects: "next" relative to directory, absolute path, then another
    // relative segment.
    fixture.route_redirect("/rel/start", "next");
    fixture.route_redirect("/rel/next", "/abs/target");
    fixture.route_redirect("/abs/target", "final2");
    fixture.route_bytes("/abs/final2", b"relative-ok".to_vec());
    let bytes = fetch_url_bytes(&fixture.url("/rel/start"), 1024, "body", &net, &cancel).unwrap();
    assert_eq!(bytes, b"relative-ok");

    // Redirect without Location is a typed Network error.
    fixture.route(
        "/noloc",
        HttpRoute {
            status: 302,
            headers: Vec::new(),
            body: b"".to_vec(),
            delay_headers_ms: 0,
            stall_body: None,
            trickle: None,
            declared_len: None,
        },
    );
    let err = fetch_url_bytes(&fixture.url("/noloc"), 1024, "body", &net, &cancel).unwrap_err();
    assert!(matches!(err, UpdateError::Network { .. }), "{err:?}");

    // Redirect to non-HTTPS non-loopback host is refused without contacting it.
    fixture.route_redirect("/to-http", "http://example.test/payload");
    let err = fetch_url_bytes(&fixture.url("/to-http"), 1024, "body", &net, &cancel).unwrap_err();
    assert!(matches!(err, UpdateError::Network { .. }), "{err:?}");
    assert!(err.reason().contains("refusing redirect"), "{}", err.reason());

    // Redirect to ftp:// is refused.
    fixture.route_redirect("/to-ftp", "ftp://example.test/payload");
    let err = fetch_url_bytes(&fixture.url("/to-ftp"), 1024, "body", &net, &cancel).unwrap_err();
    assert!(matches!(err, UpdateError::Network { .. }), "{err:?}");

    // Start URL that is non-loopback HTTP is refused before any connection.
    let err = fetch_url_bytes("http://example.test/x", 1024, "body", &net, &cancel).unwrap_err();
    assert!(matches!(err, UpdateError::Network { .. }), "{err:?}");

    // HTTP 404 and 500 are typed Network errors, not panics.
    fixture.route(
        "/err404",
        HttpRoute {
            status: 404,
            ..HttpRoute::ok(b"missing".to_vec())
        },
    );
    fixture.route(
        "/err500",
        HttpRoute {
            status: 500,
            ..HttpRoute::ok(b"boom".to_vec())
        },
    );
    for p in ["/err404", "/err500"] {
        let err = fetch_url_bytes(&fixture.url(p), 1024, "body", &net, &cancel).unwrap_err();
        assert!(matches!(err, UpdateError::Network { .. }), "{p}: {err:?}");
    }

    // Bounded body: content-length over cap is a typed Limit refusal.
    let big = vec![b'a'; 2048];
    fixture.route_bytes("/big", big.clone());
    let err = fetch_url_bytes(&fixture.url("/big"), 1024, "manifest bytes", &net, &cancel)
        .unwrap_err();
    assert!(matches!(err, UpdateError::Limit { .. }), "{err:?}");

    // Pre-cancelled token refuses without contacting the fixture.
    let pre = CancelToken::new();
    pre.cancel();
    let before = fixture.total_hits();
    let err = fetch_url_bytes(&fixture.url("/final"), 1024, "body", &net, &pre).unwrap_err();
    assert!(matches!(err, UpdateError::Cancelled(_)), "{err:?}");
    assert_eq!(fixture.total_hits(), before);
}

#[test]
fn redirect_protocol_relative_location_resolves_with_scheme_separator() {
    // RFC 3986 network-path reference: `Location: //host/path` on an HTTP fixture
    // must resolve to `http://host/path` (with the `//`), not `http:host/path`.
    let fixture = HttpFixture::new();
    let target = fixture.addr.clone();
    fixture.route_redirect("/start", &format!("//{target}/final"));
    fixture.route_bytes("/final", b"protocol-relative-ok".to_vec());
    let net = fast_net();
    let cancel = CancelToken::new();
    let res = fetch_url_bytes(&fixture.url("/start"), 1024, "body", &net, &cancel);
    match res {
        Ok(bytes) => assert_eq!(bytes, b"protocol-relative-ok"),
        Err(e) => panic!("protocol-relative redirect failed: {e:?}"),
    }
}

#[test]
fn request_timeouts_cancel_mid_download_and_cleanup() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let target = "windows-x64";

    // A valid artifact payload for retry/manifest references.
    let artifact = make_zip_files(&[("new-marker.txt", b"ok")]);
    let art_path = "/slow-artifact.zip";
    let manifest_text = manifest_json(
        "0.2.0",
        "stable",
        &[(target, &fixture.url(art_path), &artifact)],
    );
    let manifest_path = write_signed_text(dir.path(), "m.json", &manifest_text, &key);

    let dl_opts = |net: NetworkOptions, cancel: CancelToken| DownloadOptions {
        manifest: Some(manifest_path.display().to_string()),
        signature: None,
        target: Some(target.to_string()),
        channel: "stable".to_string(),
        current: None,
        install_dir: None,
        data_dir: Some(data.clone()),
        public_key: Some(key.pub_hex.clone()),
        network: net,
        cancel,
    };

    // Stalled response headers -> Timeout within the response-timeout budget.
    fixture.route(
        "/slow-manifest.json",
        HttpRoute {
            delay_headers_ms: 800,
            ..HttpRoute::ok(manifest_text.clone().into_bytes())
        },
    );
    fixture.route_bytes("/slow-manifest.json.sig", {
        let sig = key.sign(manifest_text.as_bytes());
        format!("{sig}\n").into_bytes()
    });
    let mut net = fast_net();
    net.response_timeout = Duration::from_millis(150);
    net.poll_interval = Duration::from_millis(10);
    let started = std::time::Instant::now();
    let err = fetch_source_bytes(
        &fixture.url("/slow-manifest.json"),
        MAX_MANIFEST_BYTES,
        "manifest bytes",
        &net,
        &CancelToken::new(),
    )
    .unwrap_err();
    assert!(matches!(err, UpdateError::Timeout(_)), "{err:?}");
    assert!(started.elapsed() < Duration::from_secs(2), "response timeout not bounded");

    // Stalled artifact body -> idle Timeout, cleanup leaves no partial files.
    fixture.route(
        art_path,
        HttpRoute {
            stall_body: Some((10, 900)),
            ..HttpRoute::ok(artifact.clone())
        },
    );
    let mut net = fast_net();
    net.idle_timeout = Duration::from_millis(120);
    net.poll_interval = Duration::from_millis(10);
    let artificially_short_manifest = write_signed_text(
        dir.path(),
        "m-short.json",
        &manifest_json(
            "0.2.1",
            "stable",
            &[(target, &fixture.url(art_path), &artifact)],
        ),
        &key,
    );
    let mut opts = dl_opts(net.clone(), CancelToken::new());
    opts.manifest = Some(artificially_short_manifest.display().to_string());
    let err = download_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Timeout(_)), "{err:?}");
    assert!(!staged_root(&data).join("0.2.1").exists());
    no_staging_leftovers(&data);

    // Trickled body with a total timeout shorter than idle -> Timeout.
    fixture.route(
        art_path,
        HttpRoute {
            trickle: Some((8, 40)),
            ..HttpRoute::ok(artifact.clone())
        },
    );
    let mut net = fast_net();
    net.idle_timeout = Duration::from_secs(2);
    net.total_timeout = Some(Duration::from_millis(160));
    net.poll_interval = Duration::from_millis(10);
    let mut opts = dl_opts(net, CancelToken::new());
    opts.manifest = Some(artificially_short_manifest.display().to_string());
    let started = std::time::Instant::now();
    let err = download_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Timeout(_)), "{err:?}");
    assert!(started.elapsed() < Duration::from_secs(2), "total timeout not bounded");
    assert!(!staged_root(&data).join("0.2.1").exists());
    no_staging_leftovers(&data);

    // Cancel mid-stream -> Cancelled, temp staging removed, no partial versions.
    // Incompressible payload so the archive is genuinely large enough to stream.
    let mut lcg: u64 = 0x9e3779b97f4a7c15;
    let mut noise = vec![0u8; 48 * 1024];
    for b in noise.iter_mut() {
        lcg ^= lcg << 13;
        lcg ^= lcg >> 7;
        lcg ^= lcg << 17;
        *b = (lcg >> 24) as u8;
    }
    let slow_artifact = make_zip_files(&[("new-marker.txt", noise.as_slice())]);
    let cancel_manifest = write_signed_text(
        dir.path(),
        "m-cancel.json",
        &manifest_json(
            "0.2.2",
            "stable",
            &[(target, &fixture.url(art_path), &slow_artifact)],
        ),
        &key,
    );
    fixture.route(
        art_path,
        HttpRoute {
            trickle: Some((512, 15)),
            ..HttpRoute::ok(slow_artifact)
        },
    );
    let cancel = CancelToken::new();
    let cancel_thread = cancel.clone();
    let net = fast_net();
    let data_clone = data.clone();
    let manifest_str = cancel_manifest.display().to_string();
    let key_hex = key.pub_hex.clone();
    let handle = thread::spawn(move || {
        let opts = DownloadOptions {
            manifest: Some(manifest_str),
            signature: None,
            target: Some(target.to_string()),
            channel: "stable".to_string(),
            current: None,
            install_dir: None,
            data_dir: Some(data_clone),
            public_key: Some(key_hex),
            network: net,
            cancel,
        };
        download_update(&opts)
    });
    thread::sleep(Duration::from_millis(140));
    cancel_thread.cancel();
    let res = handle.join().unwrap();
    let err = res.expect_err("cancelled download must fail");
    assert!(matches!(err, UpdateError::Cancelled(_)), "{err:?}");
    assert!(!staged_root(&data).join("0.2.2").exists());
    no_staging_leftovers(&data);

    // Stalled manifest body on check -> Timeout.
    fixture.route(
        "/stall-manifest.json",
        HttpRoute {
            stall_body: Some((4, 900)),
            ..HttpRoute::ok(manifest_text.clone().into_bytes())
        },
    );
    fixture.route_bytes("/stall-manifest.json.sig", {
        let sig = key.sign(manifest_text.as_bytes());
        format!("{sig}\n").into_bytes()
    });
    let mut net = fast_net();
    net.idle_timeout = Duration::from_millis(120);
    net.poll_interval = Duration::from_millis(10);
    let err = check_update(&CheckOptions {
        manifest: Some(fixture.url("/stall-manifest.json")),
        signature: None,
        current: Some("0.1.0".to_string()),
        target: Some(target.to_string()),
        channel: "stable".to_string(),
        public_key: Some(key.pub_hex.clone()),
        network: net,
        cancel: CancelToken::new(),
    })
    .unwrap_err();
    assert!(matches!(err, UpdateError::Timeout(_)), "{err:?}");
}

// ---------------------------------------------------------------------------
// Lifecycle: install / apply / health / rollback
// ---------------------------------------------------------------------------

#[test]
fn lifecycle_pending_swap_idempotent_resume_and_boot_ok() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    let layout = layout_for_target(&target).unwrap();
    seed_install(&data, &install, &target, "0.1.0");

    // User data that apply/rollback must never touch.
    let user_files = [
        (install.join("settings.json"), b"{\"user\":true}".to_vec()),
        (install.join("my-plan.scarpa"), b"PLANBYTES".to_vec()),
        (install.join("models").join("m.bin"), b"MODEL".to_vec()),
        (
            install.join(".scarpa-agent").join("proposals.json"),
            b"{\"proposals\":[]}".to_vec(),
        ),
        (
            install.join(".scarpa-bridge").join("audit.jsonl"),
            b"{}\n".to_vec(),
        ),
    ];
    for (p, bytes) in &user_files {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    // Stage 0.1.0 (not newer than current), 0.2.0 and 0.3.0.
    stage_update(&fixture, &key, dir.path(), &data, "0.1.0", &target, "stable").unwrap();
    stage_update(&fixture, &key, dir.path(), &data, "0.2.0", &target, "stable").unwrap();
    stage_update(&fixture, &key, dir.path(), &data, "0.3.0", &target, "stable").unwrap();
    let staged_root_dir = staged_root(&data);

    // Install of a version not newer than state current is refused, no pending.
    let mut not_newer = install_options(&data, &install, &key, false, true, None);
    not_newer.version = Some("0.1.0".to_string());
    let err = install_update(&not_newer).unwrap_err();
    assert!(matches!(err, UpdateError::Version(_)), "{err:?}");
    assert!(err.reason().contains("not newer"), "{}", err.reason());
    assert!(load_state(&data).unwrap().pending.is_none());
    assert!(old_marker_path(layout, &install).is_file());

    // Invalid version selecting traversal is not accepted as a staged version id
    // (path confinement); checked separately in the confinement test.

    // Install 0.2.0 without relaunch: swap happens, pending_boot remains honest.
    let mut inst = install_options(&data, &install, &key, false, true, None);
    inst.version = Some("0.2.0".to_string());
    let report = install_update(&inst).unwrap();
    assert_eq!(report.status, "applied_pending_boot");
    assert!(!report.pending);
    assert_eq!(report.applied, Some(true));
    assert_eq!(report.boot_confirmed, Some(false));
    assert_eq!(report.version, "0.2.0");
    assert_eq!(report.current.as_deref(), Some("0.2.0"));
    assert_eq!(report.previous.as_deref(), Some("0.1.0"));
    assert_eq!(report.worker_pid, None);

    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.2.0"));
    assert_eq!(state.previous.as_deref(), Some("0.1.0"));
    assert!(state.pending.is_none());
    let pb = state.pending_boot.clone().expect("pending_boot written");
    assert_eq!(pb.version, "0.2.0");
    assert_eq!(pb.target, target);
    assert_eq!(pb.previous_version.as_deref(), Some("0.1.0"));
    assert!(!pb.relaunch);
    assert_eq!(state.install_dir.as_deref(), Some(install.display().to_string().as_str()));
    assert!(state.rollback_reason.is_none());
    assert!(state.last_apply_error.is_none());
    // Payload swapped: current has new marker, previous has old marker, no temp siblings.
    assert_eq!(
        fs::read(current_marker_path(layout, &install)).unwrap(),
        b"new payload marker"
    );
    assert!(!old_marker_path(layout, &install).exists());
    assert!(previous_old_marker_path(layout, &install).is_file());
    assert_eq!(
        fs::read(previous_old_marker_path(layout, &install)).unwrap(),
        b"old 0.1.0"
    );
    assert!(!layout.next_dir(&install).exists());
    assert!(!layout.rollback_tmp_dir(&install).exists());
    // Staging for the applied version is cleaned; other staged versions stay.
    assert!(!staged_root_dir.join("0.2.0").exists());
    assert!(staged_root_dir.join("0.3.0").join("staged.json").is_file());
    // User data untouched.
    for (p, bytes) in &user_files {
        assert_eq!(&fs::read(p).unwrap(), bytes, "user file modified: {}", p.display());
    }

    // Idempotent pending_boot: apply without relaunch is a success no-op; install of
    // another version is refused while awaiting first-launch confirmation.
    let no_op = apply_update(&apply_options(&data, &install, &key)).unwrap();
    assert_eq!(no_op.status, "pending_boot");
    assert!(!no_op.applied);
    assert!(!no_op.boot_confirmed);
    assert_eq!(no_op.version.as_deref(), Some("0.2.0"));
    let mut blocked = install_options(&data, &install, &key, false, true, None);
    blocked.version = Some("0.3.0".to_string());
    let err = install_update(&blocked).unwrap_err();
    assert!(matches!(err, UpdateError::Config(_)), "{err:?}");
    assert!(err.reason().contains("awaiting first-launch confirmation"), "{}", err.reason());
    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.2.0"));
    assert!(state.pending.is_none());
    assert_eq!(state.pending_boot.as_ref().unwrap().version, "0.2.0");
    assert!(staged_root_dir.join("0.3.0").exists());

    // Resume health with a fake new UI that writes the matching boot-ok marker.
    let ui_ok = fake_ui_boot_ok(&scripts, &data, "0.2.0");
    let mut resume = apply_options(&data, &install, &key);
    resume.relaunch = Some(true);
    resume.ui_bin = Some(ui_ok);
    let done = apply_update(&resume).unwrap();
    assert_eq!(done.status, "applied");
    assert!(done.applied);
    assert!(done.boot_confirmed);
    assert_eq!(done.current.as_deref(), Some("0.2.0"));
    assert_eq!(done.previous.as_deref(), Some("0.1.0"));
    assert!(done.pending_boot.is_none());
    let state = load_state(&data).unwrap();
    assert!(state.pending_boot.is_none());
    assert!(state.pending.is_none());
    assert_eq!(state.current.as_deref(), Some("0.2.0"));
    assert_eq!(state.previous.as_deref(), Some("0.1.0"));
    assert_eq!(read_boot_ok(&data).unwrap().unwrap().version, "0.2.0");

    // Subsequent apply is a success no-op (nothing_pending); payload untouched.
    let again = apply_update(&apply_options(&data, &install, &key)).unwrap();
    assert_eq!(again.status, "nothing_pending");
    assert!(!again.applied);
    assert!(again.version.is_none());
    assert_eq!(again.current.as_deref(), Some("0.2.0"));
    assert_eq!(
        fs::read(current_marker_path(layout, &install)).unwrap(),
        b"new payload marker"
    );

    // Status reports honest payload presence and no pending work.
    let status = status_update(&StatusOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        public_key: Some(key.pub_hex.clone()),
    })
    .unwrap();
    assert_eq!(status.schema, "scarpa.update.status/1");
    assert!(status.state_present);
    assert_eq!(status.current.as_deref(), Some("0.2.0"));
    assert_eq!(status.previous.as_deref(), Some("0.1.0"));
    assert!(status.pending.is_none());
    assert!(status.pending_boot.is_none());
    assert_eq!(status.current_payload_present, Some(true));
    assert_eq!(status.previous_payload_present, Some(true));
    assert_eq!(status.boot_ok.as_ref().unwrap().version, "0.2.0");
    let staged_list = list_staged(&data, Some(&key.pub_hex)).unwrap();
    // 0.1.0 was refused (not newer) and stays staged; 0.2.0 was applied and cleaned;
    // 0.3.0 remains staged. Both remaining entries verify.
    assert_eq!(staged_list.len(), 2);
    let versions: Vec<&str> = staged_list.iter().map(|s| s.version.as_str()).collect();
    assert!(versions.contains(&"0.1.0"), "{versions:?}");
    assert!(versions.contains(&"0.3.0"), "{versions:?}");
    assert!(staged_list.iter().all(|s| s.valid), "{staged_list:?}");
    for (p, bytes) in &user_files {
        assert_eq!(&fs::read(p).unwrap(), bytes);
    }
}

#[test]
fn lifecycle_health_failure_rolls_back_records_reason_and_relaunches_previous() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    let layout = layout_for_target(&target).unwrap();
    seed_install(&data, &install, &target, "0.1.0");
    stage_update(&fixture, &key, dir.path(), &data, "0.2.0", &target, "stable").unwrap();
    let launch_log = dir.path().join("launches.log");
    // Script logs each invocation and exits without writing boot-ok.
    let ui_fail = fake_ui_exit_logged(&scripts, &launch_log, 3);

    let mut opts = install_options(&data, &install, &key, true, true, Some(ui_fail));
    opts.health_timeout = Duration::from_millis(1500);
    let err = install_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Health(_)), "{err:?}");
    assert!(err.reason().contains("rolled back to 0.1.0"), "{}", err.reason());
    assert!(err.reason().contains("exited before boot-ok"), "{}", err.reason());

    // Payload restored to old, failed new payload discarded, no swap leftovers.
    assert_eq!(
        fs::read(old_marker_path(layout, &install)).unwrap(),
        b"old 0.1.0"
    );
    assert!(!current_marker_path(layout, &install).exists());
    assert!(!layout.previous_dir(&install).exists());
    assert!(!layout.next_dir(&install).exists());
    assert!(!layout.rollback_tmp_dir(&install).exists());
    assert!(!staged_root(&data).join("0.2.0").exists());

    // State records rollback honestly; boot marker was cleared/absent.
    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.1.0"));
    assert!(state.previous.is_none());
    assert!(state.pending.is_none());
    assert!(state.pending_boot.is_none());
    assert!(state.rollback_reason.as_deref().unwrap().contains("exited before boot-ok"));
    let rb = state.last_rollback.clone().expect("last_rollback recorded");
    assert_eq!(rb.from_version, "0.2.0");
    assert_eq!(rb.to_version.as_deref(), Some("0.1.0"));
    assert!(rb.reason.contains("exited before boot-ok"));
    assert!(rb.at.ends_with('Z'));
    assert!(state.last_apply_error.is_none());
    assert!(read_boot_ok(&data).unwrap().is_none());
    // Previous UI relaunch attempted (script logs every invocation: new + previous).
    // Spawn is asynchronous, so poll briefly for the relaunched script's log line.
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    let mut launches = String::new();
    while std::time::Instant::now() < deadline {
        launches = fs::read_to_string(&launch_log).unwrap_or_default();
        if launches.lines().count() >= 2 {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    assert!(
        launches.lines().count() >= 2,
        "expected new and previous UI spawns, got log: {launches:?}"
    );

    // Wrong-version boot-ok marker must not confirm; timeout/early exit rolls back.
    stage_update(&fixture, &key, dir.path(), &data, "0.2.0", &target, "stable").unwrap();
    let wrong = fake_ui_wrong_version_marker(&scripts, &data, "9.9.9");
    let mut opts = install_options(&data, &install, &key, true, true, Some(wrong));
    opts.health_timeout = Duration::from_millis(1200);
    let err = install_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Health(_)), "{err:?}");
    assert_eq!(load_state(&data).unwrap().current.as_deref(), Some("0.1.0"));
    assert!(old_marker_path(layout, &install).is_file());
    assert!(!layout.previous_dir(&install).exists());

    // Timeout without any marker rolls back within the bounded health timeout.
    stage_update(&fixture, &key, dir.path(), &data, "0.2.0", &target, "stable").unwrap();
    let sleeper = fake_ui_sleep(&scripts, 1);
    let mut opts = install_options(&data, &install, &key, true, true, Some(sleeper));
    opts.health_timeout = Duration::from_millis(180);
    let started = std::time::Instant::now();
    let err = install_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Health(_)), "{err:?}");
    assert!(err.reason().contains("no boot-ok marker"), "{}", err.reason());
    assert!(started.elapsed() < Duration::from_secs(4), "health timeout not bounded");
    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.1.0"));
    assert!(state.last_rollback.is_some());
    assert!(old_marker_path(layout, &install).is_file());
    assert!(!layout.previous_dir(&install).exists());
    assert!(!staged_root(&data).join("0.2.0").exists());
}

#[test]
fn lifecycle_ui_running_abort_cancel_rollback_and_path_confinement() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    let layout = layout_for_target(&target).unwrap();
    seed_install(&data, &install, &target, "0.1.0");

    // --- Path-confinement: staged.json payload_dir must stay "payload".
    let staged = stage_update(&fixture, &key, dir.path(), &data, "0.2.0", &target, "stable")
        .unwrap()
        .staged_dir;
    let staged_path = PathBuf::from(&staged);
    {
        let meta_path = staged_path.join("staged.json");
        let mut meta: serde_json::Value =
            serde_json::from_slice(&fs::read(&meta_path).unwrap()).unwrap();
        meta["payload_dir"] = "../outside".into();
        fs::write(&meta_path, serde_json::to_vec(&meta).unwrap()).unwrap();
        let err = read_staged_meta(&staged_path).unwrap_err();
        assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");
        let err = verify_staged(&staged_path, Some(&key.pub_hex)).unwrap_err();
        assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");
    }

    // Restage a clean 0.2.0 (the previous copy had its staged.json tampered above).
    stage_update(&fixture, &key, dir.path(), &data, "0.2.0", &target, "stable").unwrap();

    // --- UI-running abort: pending cleared, error recorded, payload untouched, staging cleaned.
    let running = spawn_script(&fake_ui_sleep(&scripts, 3));
    let running_pid = running.id();
    let mut inst = install_options(&data, &install, &key, true, true, None);
    inst.ui_pid = Some(running_pid);
    inst.version = Some("0.2.0".to_string());
    let err = install_update(&inst).unwrap_err();
    assert!(matches!(err, UpdateError::Process(_)), "{err:?}");
    assert!(err.reason().contains("still running"), "{}", err.reason());
    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.1.0"));
    assert!(state.pending.is_none());
    assert!(state.last_apply_error.as_deref().unwrap().contains("still running"));
    assert!(state.rollback_reason.is_none());
    assert!(old_marker_path(layout, &install).is_file());
    assert!(!current_marker_path(layout, &install).exists());
    assert!(!staged_root(&data).join("0.2.0").exists());
    // The process guard must not kill the running UI.
    let mut running = running;
    assert!(running.try_wait().unwrap().is_none(), "UI guard killed the running process");
    kill_child(running);

    // --- Cancellation before swap cleans staging and leaves payload untouched.
    stage_update(&fixture, &key, dir.path(), &data, "0.2.0", &target, "stable").unwrap();
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut inst = install_options(&data, &install, &key, false, true, None);
    inst.version = Some("0.2.0".to_string());
    inst.cancel = cancel;
    let err = install_update(&inst).unwrap_err();
    assert!(matches!(err, UpdateError::Cancelled(_)), "{err:?}");
    let state = load_state(&data).unwrap();
    assert!(state.pending.is_none());
    assert!(state.last_apply_error.as_deref().unwrap().contains("cancelled"));
    assert!(old_marker_path(layout, &install).is_file());
    assert!(!current_marker_path(layout, &install).exists());
    assert!(!staged_root(&data).join("0.2.0").exists());

    // --- Successful install without relaunch, then rollback refusals and swaps.
    stage_update(&fixture, &key, dir.path(), &data, "0.2.0", &target, "stable").unwrap();
    let mut inst = install_options(&data, &install, &key, false, true, None);
    inst.version = Some("0.2.0".to_string());
    install_update(&inst).unwrap();
    assert_eq!(
        fs::read(current_marker_path(layout, &install)).unwrap(),
        b"new payload marker"
    );
    assert_eq!(load_state(&data).unwrap().current.as_deref(), Some("0.2.0"));

    // Rollback while UI process is running is refused; state/payload unchanged.
    let running = spawn_script(&fake_ui_sleep(&scripts, 3));
    let pid = running.id();
    let rb_opts = RollbackOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        ui_pid: Some(pid),
        ui_names: Vec::new(),
    };
    let err = rollback_update(&rb_opts).unwrap_err();
    assert!(matches!(err, UpdateError::Process(_)), "{err:?}");
    assert_eq!(load_state(&data).unwrap().current.as_deref(), Some("0.2.0"));
    assert_eq!(
        fs::read(current_marker_path(layout, &install)).unwrap(),
        b"new payload marker"
    );
    kill_child(running);

    // Dead pid is treated as not running: rollback succeeds, clears pending_boot,
    // symmetrically swaps payloads and updates state honestly.
    let rb_opts = RollbackOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        ui_pid: Some(u32::MAX),
        ui_names: vec!["definitely-not-a-running-ui".to_string()],
    };
    let report = rollback_update(&rb_opts).unwrap();
    assert_eq!(report.status, "rolled_back");
    assert!(report.rolled_back);
    assert_eq!(report.current.as_deref(), Some("0.1.0"));
    assert_eq!(report.previous.as_deref(), Some("0.2.0"));
    let state = load_state(&data).unwrap();
    assert!(state.pending.is_none());
    assert!(state.pending_boot.is_none());
    assert_eq!(state.current.as_deref(), Some("0.1.0"));
    assert_eq!(state.previous.as_deref(), Some("0.2.0"));
    let rb = state.last_rollback.as_ref().unwrap();
    assert_eq!(rb.from_version, "0.2.0");
    assert_eq!(rb.to_version.as_deref(), Some("0.1.0"));
    assert_eq!(rb.reason, "manual rollback");
    assert!(state.rollback_reason.as_deref().unwrap().contains("manual rollback"));
    assert!(state.last_apply_error.is_none());
    assert!(old_marker_path(layout, &install).is_file());
    assert_eq!(
        fs::read(previous_marker_path(layout, &install)).unwrap(),
        b"new payload marker"
    );
    // Second rollback reverses it (symmetric).
    let report2 = rollback_update(&RollbackOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        ui_pid: Some(u32::MAX),
        ui_names: Vec::new(),
    })
    .unwrap();
    assert_eq!(report2.current.as_deref(), Some("0.2.0"));
    assert_eq!(report2.previous.as_deref(), Some("0.1.0"));
    assert_eq!(
        fs::read(current_marker_path(layout, &install)).unwrap(),
        b"new payload marker"
    );

    // Rollback with no previous payload refuses typed.
    let empty_data = dir.path().join("empty-updates");
    let empty_install = dir.path().join("empty-install");
    fs::create_dir_all(&empty_install).unwrap();
    let err = rollback_update(&RollbackOptions {
        install_dir: Some(empty_install),
        data_dir: Some(empty_data),
        ui_pid: Some(u32::MAX),
        ui_names: Vec::new(),
    })
    .unwrap_err();
    assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");

    // --- Staged version != manifest version is refused by verify_staged.
    fs::create_dir_all(&data).unwrap();
    let staged2 = stage_update(&fixture, &key, dir.path(), &data, "0.3.0", &target, "stable")
        .unwrap()
        .staged_dir;
    let staged2_path = PathBuf::from(&staged2);
    {
        let meta_path = staged2_path.join("staged.json");
        let mut meta: serde_json::Value =
            serde_json::from_slice(&fs::read(&meta_path).unwrap()).unwrap();
        meta["version"] = "9.9.9".into();
        fs::write(&meta_path, serde_json::to_vec(&meta).unwrap()).unwrap();
        let err = verify_staged(&staged2_path, Some(&key.pub_hex)).unwrap_err();
        assert!(matches!(err, UpdateError::VersionAt { .. }), "{err:?}");
        // Tampered stored signed manifest copy -> Signature error.
    }
    let staged3 = stage_update(&fixture, &key, dir.path(), &data, "0.4.0", &target, "stable")
        .unwrap()
        .staged_dir;
    let staged3_path = PathBuf::from(&staged3);
    {
        let m = staged3_path.join("manifest.json");
        let mut bytes = fs::read(&m).unwrap();
        bytes.push(b' ');
        fs::write(&m, bytes).unwrap();
        let err = verify_staged(&staged3_path, Some(&key.pub_hex)).unwrap_err();
        assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
    }

    // --- Apply pending version != staged version (staged dir named 0.5.0 carries
    // signed manifest/staged.json for 0.4.0): refused, pending cleared, staging cleaned.
    let valid_staged = stage_update(&fixture, &key, dir.path(), &data, "0.4.0", &target, "stable")
        .unwrap()
        .staged_dir;
    let valid_src = PathBuf::from(&valid_staged);
    let forged_dir = staged_root(&data).join("0.5.0");
    copy_payload_tree(&valid_src, &forged_dir).unwrap();
    let mut state = load_state(&data).unwrap();
    state.current = Some("0.1.0".to_string());
    state.pending = Some(Pending {
        version: "0.5.0".to_string(),
        target: target.clone(),
        from_version: Some("0.1.0".to_string()),
        install_dir: install.display().to_string(),
        relaunch: false,
        created_at: "2027-01-01T00:00:00Z".to_string(),
    });
    save_state(&data, &state).unwrap();
    assert_eq!(
        fs::read(current_marker_path(layout, &install)).unwrap(),
        b"new payload marker"
    );
    let err = apply_update(&apply_options(&data, &install, &key)).unwrap_err();
    assert!(matches!(err, UpdateError::Version(_)), "{err:?}");
    assert!(err.reason().contains("staged payload version 0.4.0 != pending version 0.5.0"), "{}", err.reason());
    let state = load_state(&data).unwrap();
    assert!(state.pending.is_none());
    assert_eq!(state.current.as_deref(), Some("0.1.0"));
    assert!(state.last_apply_error.as_deref().unwrap().contains("staged payload version"));
    assert!(!forged_dir.exists());
    assert_eq!(
        fs::read(current_marker_path(layout, &install)).unwrap(),
        b"new payload marker"
    );

    // --- Apply pending target != host is refused before swap and cleans staging.
    let staged_other = stage_update(&fixture, &key, dir.path(), &data, "0.6.0", &target, "stable")
        .unwrap()
        .staged_dir;
    let other_target = ["windows-x64", "linux-x64", "macos-arm64", "linux-arm64"]
        .into_iter()
        .find(|t| *t != target.as_str())
        .expect("a supported target other than the host");
    let mut state = load_state(&data).unwrap();
    state.current = Some("0.1.0".to_string());
    state.pending = Some(Pending {
        version: "0.6.0".to_string(),
        target: other_target.to_string(),
        from_version: Some("0.1.0".to_string()),
        install_dir: install.display().to_string(),
        relaunch: false,
        created_at: "2027-01-01T00:00:00Z".to_string(),
    });
    save_state(&data, &state).unwrap();
    let err = apply_update(&apply_options(&data, &install, &key)).unwrap_err();
    assert!(matches!(err, UpdateError::Unsupported(_)), "{err:?}");
    let state = load_state(&data).unwrap();
    assert!(state.pending.is_none());
    assert!(state.last_apply_error.as_deref().unwrap().contains("does not match this host target"));
    assert!(!Path::new(&staged_other).exists());

    // --- install refuses a staged target that does not match this host.
    let other_staged = stage_update(&fixture, &key, dir.path(), &data, "0.7.0", other_target, "stable")
        .unwrap();
    let mut inst = install_options(&data, &install, &key, false, true, None);
    inst.version = Some("0.7.0".to_string());
    let err = install_update(&inst).unwrap_err();
    assert!(matches!(err, UpdateError::Unsupported(_)), "{err:?}");
    let state = load_state(&data).unwrap();
    assert!(state.pending.is_none());
    assert!(other_staged.staged_dir.len() > 0);

    // --- swap_in_new refuses a non-directory at a swap path and leaves it intact.
    let raw_root = dir.path().join("raw-install");
    fs::create_dir_all(&raw_root).unwrap();
    fs::write(raw_root.join("bin"), b"i am a file not a dir").unwrap();
    let payload = dir.path().join("raw-payload");
    fs::create_dir_all(&payload).unwrap();
    fs::write(payload.join("new-marker.txt"), b"new").unwrap();
    let err = swap_in_new(Layout::FlatBin, &raw_root, &payload).unwrap_err();
    assert!(matches!(err, UpdateError::Io { .. }), "{err:?}");
    assert_eq!(
        fs::read(raw_root.join("bin")).unwrap(),
        b"i am a file not a dir"
    );
    assert!(!raw_root.join("bin.next").exists());
    // Previous path non-directory also refused before mutating current.
    let raw_root2 = dir.path().join("raw-install2");
    fs::create_dir_all(raw_root2.join("bin")).unwrap();
    fs::write(raw_root2.join("bin").join("keep.txt"), b"keep").unwrap();
    fs::write(raw_root2.join("bin.previous"), b"not a dir").unwrap();
    let err = swap_in_new(Layout::FlatBin, &raw_root2, &payload).unwrap_err();
    assert!(matches!(err, UpdateError::Io { .. }), "{err:?}");
    assert_eq!(fs::read(raw_root2.join("bin").join("keep.txt")).unwrap(), b"keep");
    assert!(!raw_root2.join("bin.next").exists());

    // --- apply on a state whose pending is set but staging is missing: typed error,
    // pending cleared, payload untouched.
    let missing_data = dir.path().join("missing-data");
    let missing_install = dir.path().join("missing-install");
    seed_install(&missing_data, &missing_install, &target, "0.1.0");
    let mut state = load_state(&missing_data).unwrap();
    state.pending = Some(Pending {
        version: "0.2.0".to_string(),
        target: target.clone(),
        from_version: Some("0.1.0".to_string()),
        install_dir: missing_install.display().to_string(),
        relaunch: false,
        created_at: "2027-01-01T00:00:00Z".to_string(),
    });
    save_state(&missing_data, &state).unwrap();
    let err = apply_update(&ApplyOptions {
        install_dir: Some(missing_install.clone()),
        data_dir: Some(missing_data.clone()),
        public_key: Some(key.pub_hex.clone()),
        ..ApplyOptions::default()
    })
    .unwrap_err();
    assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");
    let state = load_state(&missing_data).unwrap();
    assert!(state.pending.is_none());
    assert_eq!(state.current.as_deref(), Some("0.1.0"));
    assert!(state.last_apply_error.is_some());
    assert!(old_marker_path(layout, &missing_install).is_file());
}

#[test]
fn staged_version_selection_is_path_confined() {
    // `find_staged_dir` must not accept a `--version` value that escapes
    // `<data-dir>/staged/`; path-confined operations are a contract safety rule.
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let target = host();
    let escaped = stage_update(&fixture, &key, dir.path(), &data, "0.2.0", &target, "stable")
        .unwrap()
        .staged_dir;
    let staged_src = PathBuf::from(&escaped);
    // Move the valid staged update outside the staged root to `data/evil`.
    let outside = data.join("evil");
    fs::rename(&staged_src, &outside).unwrap();
    for bad in ["../evil", "..\\evil", outside.display().to_string().as_str()] {
        let res = find_staged_dir(&data, Some(bad));
        assert!(
            res.is_err(),
            "version {bad:?} escaped the staged root: {:?}",
            res.ok()
        );
    }
}

// ---------------------------------------------------------------------------
// CLI: exit codes, JSON shapes, keygen/sign roundtrip, status never network
// ---------------------------------------------------------------------------

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-update")
}

fn run_cli(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(bin());
    cmd.args(args);
    cmd.env_remove("SCARPA_UPDATE_PUBKEY");
    cmd.env_remove("SCARPA_UPDATE_MANIFEST");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.stdin(Stdio::null()).output().expect("run scarpa-update")
}

fn stdout_json(out: &Output) -> serde_json::Value {
    let text = String::from_utf8_lossy(&out.stdout);
    let trimmed = text.trim();
    assert_eq!(trimmed.lines().count(), 1, "expected one JSON line, got {text:?}");
    serde_json::from_str(trimmed).unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {text:?}"))
}

#[test]
fn cli_usage_exit_codes_and_version_help() {
    let out = run_cli(&[], &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("scarpa-update for usage:"));
    assert!(out.stdout.is_empty());

    let usage_cases: Vec<Vec<&str>> = vec![
        vec!["bogus"],
        vec!["check", "--bogus"],
        vec!["check", "--manifest"],
        vec!["check", "--json=1"],
        vec!["check", "--connect-timeout-ms", "0"],
        vec!["check", "--idle-timeout-ms", "abc"],
        vec!["check", "--total-timeout-ms", "0"],
        vec!["download", "--target"],
        vec!["download", "--json=true"],
        vec!["install", "--unknown"],
        vec!["install", "--relaunch=1"],
        vec!["apply", "--bogus"],
        vec!["apply", "--relaunch=yes"],
        vec!["rollback", "--bad"],
        vec!["status", "--bad"],
        vec!["status", "--json=1"],
        vec!["status", "--data-dir", ""],
        vec!["keygen"],
        vec!["keygen", "--out-key"],
        vec!["keygen", "--out-key="],
        vec!["install", "--install-dir="],
        vec!["status", "--data-dir="],
        vec!["sign"],
        vec!["sign", "file.json"],
        vec!["sign", "--key", "k.json"],
        vec!["sign", "a", "b", "--key", "k.json"],
        vec!["sign", "file.json", "--bogus"],
    ];
    for args in &usage_cases {
        let out = run_cli(args, &[]);
        assert_eq!(out.status.code(), Some(2), "args {args:?}, stderr: {}", String::from_utf8_lossy(&out.stderr));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.starts_with("scarpa-update for usage:"), "args {args:?}: {err}");
        assert!(out.stdout.is_empty(), "args {args:?} wrote stdout");
    }

    // --version / -V format and single-source root VERSION agreement.
    let expected = scarpa_update::version_line();
    for flag in ["--version", "-V"] {
        let out = run_cli(&[flag], &[]);
        assert_eq!(out.status.code(), Some(0));
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(text.trim(), expected);
        let parts: Vec<&str> = text.trim().split(' ').collect();
        assert_eq!(parts.len(), 3, "version line shape: {text:?}");
        assert_eq!(parts[0], "scarpa-update");
        assert!(parts[2].starts_with('(') && parts[2].ends_with(')'));
        // version equals root VERSION file when present in the repo checkout.
        let root_version = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("VERSION");
        if let Ok(v) = fs::read_to_string(&root_version) {
            assert_eq!(parts[1], v.trim(), "binary version != repo VERSION");
        }
    }
    assert!(!scarpa_update::TARGET_TRIPLE.is_empty());

    // Help: main help documents commands but hides the internal apply worker entry.
    let out = run_cli(&["--help"], &[]);
    assert_eq!(out.status.code(), Some(0));
    let help = String::from_utf8_lossy(&out.stdout);
    for needle in ["USAGE:", "check", "download", "install", "rollback", "status", "keygen", "sign"] {
        assert!(help.contains(needle), "help missing {needle}");
    }
    assert!(!help.contains("scarpa-update apply ["), "apply usage should be hidden from main help");
    assert!(out.stderr.is_empty());
    for args in [vec!["-h"], vec!["help"], vec!["check", "--help"], vec!["status", "-h"], vec!["install", "--help"]] {
        let out = run_cli(&args, &[]);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("USAGE:"));
    }
    let out = run_cli(&["apply", "--help"], &[]);
    assert_eq!(out.status.code(), Some(0));
    let apply_help = String::from_utf8_lossy(&out.stdout);
    assert!(apply_help.contains("internal apply worker"));
    assert!(apply_help.contains("--relaunch"));
    assert!(apply_help.contains("--no-relaunch"));
}

#[test]
fn cli_keygen_sign_roundtrip_and_typed_failures() {
    let dir = tempfile::tempdir().unwrap();
    let key_path = dir.path().join("release-key.json");
    let out = run_cli(
        &["keygen", "--out-key", key_path.to_str().unwrap(), "--json"],
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    assert_eq!(v["status"], "created");
    assert_eq!(v["algorithm"], "ed25519");
    assert_eq!(v["key_file"], key_path.display().to_string());
    let pub_hex = v["public_key"].as_str().unwrap().to_string();
    assert_eq!(pub_hex.len(), 64);
    assert!(pub_hex.bytes().all(|c| c.is_ascii_hexdigit()));
    let key_json: serde_json::Value = serde_json::from_slice(&fs::read(&key_path).unwrap()).unwrap();
    assert_eq!(key_json["schema"], KEY_SCHEMA);
    assert_eq!(key_json["public_key"], pub_hex);

    // Overwrite refused (exit 1), --force rotates.
    let out = run_cli(&["keygen", "--out-key", key_path.to_str().unwrap()], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("already exists"));
    let out = run_cli(
        &["keygen", "--out-key", key_path.to_str().unwrap(), "--force", "--json"],
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    let pub_hex2 = stdout_json(&out)["public_key"].as_str().unwrap().to_string();
    assert_ne!(pub_hex, pub_hex2);

    // Sign a manifest file; default output is FILE.sig.
    let artifact = b"artifact-bytes";
    let manifest_text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", "https://example.test/a.zip", artifact)],
    );
    let manifest_path = dir.path().join("scarpa-update.json");
    fs::write(&manifest_path, &manifest_text).unwrap();
    let out = run_cli(
        &["sign", manifest_path.to_str().unwrap(), "--key", key_path.to_str().unwrap(), "--json"],
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let sv = stdout_json(&out);
    assert_eq!(sv["status"], "signed");
    assert_eq!(sv["input"], manifest_path.display().to_string());
    assert_eq!(sv["public_key"], pub_hex2);
    let sig = sv["signature"].as_str().unwrap().to_string();
    assert_eq!(sig.len(), 128);
    assert!(sig.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
    let sig_file = PathBuf::from(format!("{}.sig", manifest_path.display()));
    assert_eq!(fs::read_to_string(&sig_file).unwrap(), format!("{sig}\n"));

    // Custom --out.
    let custom_sig = dir.path().join("custom.sig");
    let out = run_cli(
        &[
            "sign",
            manifest_path.to_str().unwrap(),
            "--key",
            key_path.to_str().unwrap(),
            "--out",
            custom_sig.to_str().unwrap(),
        ],
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(fs::read_to_string(&custom_sig).unwrap(), format!("{sig}\n"));

    // Check verifies with the generated public key from env.
    let check_args = [
        "check",
        "--manifest",
        manifest_path.to_str().unwrap(),
        "--current",
        "0.1.0",
        "--target",
        "windows-x64",
        "--channel",
        "stable",
        "--json",
    ];
    let out = run_cli(&check_args, &[("SCARPA_UPDATE_PUBKEY", &pub_hex2)]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let cv = stdout_json(&out);
    assert_eq!(cv["status"], "available");
    assert_eq!(cv["version"], "0.2.0");

    // Tampered manifest bytes -> exit 1 typed Signature, stdout empty.
    let mut tampered = manifest_text.clone().into_bytes();
    tampered.push(b'\n');
    fs::write(&manifest_path, &tampered).unwrap();
    let out = run_cli(&check_args, &[("SCARPA_UPDATE_PUBKEY", &pub_hex2)]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with(&format!("scarpa-update for {}:", manifest_path.display())), "{err}");
    assert!(err.contains("signature:"), "{err}");
    // Restore and verify wrong public key fails.
    fs::write(&manifest_path, &manifest_text).unwrap();
    let out = run_cli(&check_args, &[("SCARPA_UPDATE_PUBKEY", &pub_hex)]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("signature:"));
    // Embedded key (no env) also fails for our generated key.
    let out = run_cli(&check_args, &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("signature:"));
    // Malformed base64 public key in env is a typed Signature failure.
    let out = run_cli(&check_args, &[("SCARPA_UPDATE_PUBKEY", "!!!not-base64!!!")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("signature:"));
    // Uppercase signature file is refused.
    let sig_text = fs::read_to_string(&sig_file).unwrap();
    fs::write(&sig_file, sig_text.to_uppercase()).unwrap();
    let out = run_cli(&check_args, &[("SCARPA_UPDATE_PUBKEY", &pub_hex2)]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("lowercase"));
    fs::write(&sig_file, &sig_text).unwrap();

    // Typed CLI failures keep stdout empty (including with --json).
    let out = run_cli(
        &[
            "check",
            "--manifest",
            dir.path().join("missing.json").to_str().unwrap(),
            "--json",
        ],
        &[],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("scarpa-update for "));

    let out = run_cli(
        &[
            "check",
            "--manifest",
            manifest_path.to_str().unwrap(),
            "--current",
            "garbage",
            "--target",
            "windows-x64",
            "--channel",
            "stable",
            "--json",
        ],
        &[("SCARPA_UPDATE_PUBKEY", &pub_hex2)],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with(&format!("scarpa-update for {}:", manifest_path.display())), "{err}");
    assert!(err.contains("version:"), "{err}");

    let out = run_cli(
        &[
            "check",
            "--manifest",
            manifest_path.to_str().unwrap(),
            "--current",
            "0.1.0",
            "--target",
            "windows-arm64",
            "--channel",
            "stable",
            "--json",
        ],
        &[("SCARPA_UPDATE_PUBKEY", &pub_hex2)],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unsupported:"));

    // sign with mismatched key file fails typed exit 1.
    let bad_key = dir.path().join("bad-key.json");
    let mut bad = key_json.clone();
    bad["public_key"] = serde_json::Value::String("00".repeat(32));
    fs::write(&bad_key, serde_json::to_vec(&bad).unwrap()).unwrap();
    let out = run_cli(
        &["sign", manifest_path.to_str().unwrap(), "--key", bad_key.to_str().unwrap()],
        &[],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("does not match"));
}

#[test]
fn cli_json_shapes_and_lifecycle_flow() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    let layout = layout_for_target(&target).unwrap();
    seed_install(&data, &install, &target, "0.1.0");

    let artifact = make_host_artifact(&target);
    let ext = if target == "windows-x64" { "zip" } else { "tar.gz" };
    let art_path = format!("/scarpa-0.2.0-{target}.{ext}");
    fixture.route_bytes(&art_path, artifact.clone());
    let manifest_text = manifest_json(
        "0.2.0",
        "stable",
        &[(&target, &fixture.url(&art_path), &artifact)],
    );
    let manifest_path = write_signed_text(dir.path(), "manifest.json", &manifest_text, &key);
    let manifest_arg = manifest_path.display().to_string();
    let pub_env = [("SCARPA_UPDATE_PUBKEY", key.pub_hex.as_str())];

    // check --json available: exact CheckReport fields.
    let out = run_cli(
        &[
            "check",
            "--manifest",
            &manifest_arg,
            "--current",
            "0.1.0",
            "--target",
            &target,
            "--channel",
            "stable",
            "--json",
        ],
        &pub_env,
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stderr.is_empty());
    let v = stdout_json(&out);
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(|s| s.as_str()).collect();
    let expected_keys = [
        "channel",
        "current_version",
        "manifest_source",
        "manifest_version",
        "notes_url",
        "published_at",
        "sha256",
        "size",
        "status",
        "target",
        "url",
        "version",
    ];
    for k in expected_keys {
        assert!(v.get(k).is_some(), "check --json missing {k}: {v}");
    }
    assert_eq!(keys.len(), expected_keys.len(), "unexpected extra keys: {keys:?}");
    assert_eq!(v["status"], "available");
    assert_eq!(v["version"], "0.2.0");
    assert_eq!(v["manifest_version"], "0.2.0");
    assert_eq!(v["current_version"], "0.1.0");
    assert_eq!(v["channel"], "stable");
    assert_eq!(v["target"], target.as_str());
    assert_eq!(v["size"], artifact.len() as u64);
    assert_eq!(v["sha256"], sha256_hex(&artifact));
    assert_eq!(v["url"], fixture.url(&art_path));
    assert_eq!(v["published_at"], "2027-01-01T00:00:00Z");
    assert_eq!(v["manifest_source"], manifest_arg);

    // up_to_date also exits 0 and is JSON.
    let out = run_cli(
        &[
            "check",
            "--manifest",
            &manifest_arg,
            "--current",
            "0.2.0",
            "--target",
            &target,
            "--channel",
            "stable",
            "--json",
        ],
        &pub_env,
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout_json(&out)["status"], "up_to_date");

    // download --json shape.
    let data_arg = data.display().to_string();
    let install_arg = install.display().to_string();
    let out = run_cli(
        &[
            "download",
            "--manifest",
            &manifest_arg,
            "--target",
            &target,
            "--channel",
            "stable",
            "--current",
            "0.1.0",
            "--data-dir",
            &data_arg,
            "--install-dir",
            &install_arg,
            "--json",
        ],
        &pub_env,
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stderr.is_empty());
    let d = stdout_json(&out);
    for k in [
        "status",
        "version",
        "target",
        "channel",
        "staged_dir",
        "payload_dir",
        "artifact",
        "url",
        "sha256",
        "size",
        "manifest_source",
        "notes_url",
        "published_at",
        "install_dir",
    ] {
        assert!(d.get(k).is_some(), "download --json missing {k}: {d}");
    }
    assert_eq!(d.as_object().unwrap().len(), 14);
    assert_eq!(d["status"], "staged");
    assert_eq!(d["version"], "0.2.0");
    assert_eq!(d["target"], target.as_str());
    assert_eq!(d["channel"], "stable");
    assert_eq!(d["sha256"], sha256_hex(&artifact));
    assert_eq!(d["size"], artifact.len() as u64);
    assert_eq!(d["install_dir"], install_arg);
    assert_eq!(
        PathBuf::from(d["staged_dir"].as_str().unwrap()),
        staged_root(&data).join("0.2.0")
    );

    // status --json shape before install: staged valid, no current state claims.
    let out = run_cli(
        &["status", "--data-dir", &data_arg, "--install-dir", &install_arg, "--json"],
        &pub_env,
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let s = stdout_json(&out);
    assert_eq!(s["schema"], "scarpa.update.status/1");
    assert_eq!(s["data_dir"], data_arg);
    assert_eq!(s["install_dir"], install_arg);
    assert_eq!(s["target"], target.as_str());
    assert_eq!(s["state_present"], true);
    assert_eq!(s["current"], "0.1.0");
    assert!(s["pending"].is_null());
    assert!(s["pending_boot"].is_null());
    assert_eq!(s["current_payload_present"], true);
    assert_eq!(s["previous_payload_present"], false);
    assert_eq!(s["staged"].as_array().unwrap().len(), 1);
    assert_eq!(s["staged"][0]["version"], "0.2.0");
    assert_eq!(s["staged"][0]["valid"], true);
    assert!(s["staged"][0]["problem"].is_null());

    // Status honesty: state says current 9.9.9 but that install root has no payload
    // -> payload absent; status never claims installed beyond payload presence/state.
    {
        let mut st = load_state(&data).unwrap();
        st.current = Some("9.9.9".to_string());
        save_state(&data, &st).unwrap();
        let empty_install = dir.path().join("empty-install");
        fs::create_dir_all(&empty_install).unwrap();
        let out = run_cli(
            &[
                "status",
                "--data-dir",
                &data_arg,
                "--install-dir",
                empty_install.to_str().unwrap(),
                "--json",
            ],
            &pub_env,
        );
        assert_eq!(out.status.code(), Some(0));
        let s2 = stdout_json(&out);
        assert_eq!(s2["current"], "9.9.9");
        assert_eq!(s2["current_payload_present"], false);
        let mut st = load_state(&data).unwrap();
        st.current = Some("0.1.0".to_string());
        save_state(&data, &st).unwrap();
    }

    // install --wait --json (no relaunch): applied_pending_boot shape.
    let out = run_cli(
        &[
            "install",
            "--data-dir",
            &data_arg,
            "--install-dir",
            &install_arg,
            "--version",
            "0.2.0",
            "--wait",
            "--json",
        ],
        &pub_env,
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let i = stdout_json(&out);
    for k in [
        "status",
        "pending",
        "applied",
        "boot_confirmed",
        "version",
        "target",
        "install_dir",
        "data_dir",
        "relaunch",
        "worker_pid",
        "current",
        "previous",
        "pending_boot",
        "rollback_reason",
    ] {
        assert!(i.get(k).is_some(), "install --json missing {k}: {i}");
    }
    assert_eq!(i.as_object().unwrap().len(), 14);
    assert_eq!(i["status"], "applied_pending_boot");
    assert_eq!(i["pending"], false);
    assert_eq!(i["applied"], true);
    assert_eq!(i["boot_confirmed"], false);
    assert_eq!(i["version"], "0.2.0");
    assert_eq!(i["current"], "0.2.0");
    assert_eq!(i["previous"], "0.1.0");
    assert!(i["worker_pid"].is_null());
    assert_eq!(i["relaunch"], false);
    assert_eq!(i["pending_boot"]["version"], "0.2.0");
    assert_eq!(i["pending_boot"]["relaunch"], false);

    // status now shows pending_boot honestly.
    let out = run_cli(
        &["status", "--data-dir", &data_arg, "--install-dir", &install_arg, "--json"],
        &pub_env,
    );
    assert_eq!(out.status.code(), Some(0));
    let s = stdout_json(&out);
    assert_eq!(s["current"], "0.2.0");
    assert_eq!(s["previous"], "0.1.0");
    assert_eq!(s["pending_boot"]["version"], "0.2.0");
    assert_eq!(s["staged"].as_array().unwrap().len(), 0);

    // apply --json resumes health with fake UI marker: applied status.
    let ui_ok = fake_ui_boot_ok(&scripts, &data, "0.2.0");
    let out = run_cli(
        &[
            "apply",
            "--data-dir",
            &data_arg,
            "--install-dir",
            &install_arg,
            "--relaunch",
            "--health-timeout-ms",
            "3000",
            "--ui-bin",
            ui_ok.to_str().unwrap(),
            "--json",
        ],
        &pub_env,
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let a = stdout_json(&out);
    for k in [
        "status",
        "applied",
        "boot_confirmed",
        "version",
        "current",
        "previous",
        "pending_boot",
        "rollback_reason",
        "last_rollback",
        "install_dir",
        "data_dir",
    ] {
        assert!(a.get(k).is_some(), "apply --json missing {k}: {a}");
    }
    assert_eq!(a["status"], "applied");
    assert_eq!(a["applied"], true);
    assert_eq!(a["boot_confirmed"], true);
    assert_eq!(a["version"], "0.2.0");
    assert_eq!(a["current"], "0.2.0");
    assert_eq!(a["previous"], "0.1.0");
    assert!(a["pending_boot"].is_null());
    assert!(a["rollback_reason"].is_null());
    // Idempotent apply again -> nothing_pending.
    let out = run_cli(
        &["apply", "--data-dir", &data_arg, "--install-dir", &install_arg, "--json"],
        &pub_env,
    );
    assert_eq!(out.status.code(), Some(0));
    let a2 = stdout_json(&out);
    assert_eq!(a2["status"], "nothing_pending");
    assert_eq!(a2["applied"], false);
    assert_eq!(a2["boot_confirmed"], false);
    assert!(a2["version"].is_null());

    // rollback --json shape and payload swap; second rollback reverses.
    let out = run_cli(
        &[
            "rollback",
            "--data-dir",
            &data_arg,
            "--install-dir",
            &install_arg,
            "--ui-pid",
            &u32::MAX.to_string(),
            "--json",
        ],
        &pub_env,
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let r = stdout_json(&out);
    for k in [
        "status",
        "rolled_back",
        "current",
        "previous",
        "install_dir",
        "data_dir",
        "rollback_reason",
        "last_rollback",
    ] {
        assert!(r.get(k).is_some(), "rollback --json missing {k}: {r}");
    }
    assert_eq!(r.as_object().unwrap().len(), 8);
    assert_eq!(r["status"], "rolled_back");
    assert_eq!(r["rolled_back"], true);
    assert_eq!(r["current"], "0.1.0");
    assert_eq!(r["previous"], "0.2.0");
    assert_eq!(r["last_rollback"]["from_version"], "0.2.0");
    assert_eq!(r["last_rollback"]["to_version"], "0.1.0");
    assert_eq!(r["last_rollback"]["reason"], "manual rollback");
    assert!(old_marker_path(layout, &install).is_file());
    assert!(!current_marker_path(layout, &install).exists());
    let out = run_cli(
        &[
            "rollback",
            "--data-dir",
            &data_arg,
            "--install-dir",
            &install_arg,
            "--ui-pid",
            &u32::MAX.to_string(),
            "--json",
        ],
        &pub_env,
    );
    assert_eq!(out.status.code(), Some(0));
    let r2 = stdout_json(&out);
    assert_eq!(r2["current"], "0.2.0");
    assert_eq!(r2["previous"], "0.1.0");
    assert!(current_marker_path(layout, &install).is_file());

    // rollback with no previous payload is exit 1 with empty stdout.
    let out = run_cli(
        &[
            "rollback",
            "--data-dir",
            &dir.path().join("none").display().to_string(),
            "--install-dir",
            &dir.path().join("none-install").display().to_string(),
            "--ui-pid",
            &u32::MAX.to_string(),
            "--json",
        ],
        &pub_env,
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("scarpa-update for "));
}

#[test]
fn status_and_version_never_touch_the_network() {
    let fixture = HttpFixture::new();
    // Any accidental GET to these would be counted.
    fixture.route_bytes("/scarpa-update.json", b"should not be fetched".to_vec());
    fixture.route_bytes("/scarpa-update.json.sig", b"should not be fetched".to_vec());
    let manifest_url = fixture.url("/scarpa-update.json");
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&install).unwrap();
    // Some staged junk to exercise list_staged/verify_staged locally.
    let junk = staged_root(&data).join("0.9.0");
    fs::create_dir_all(&junk).unwrap();
    fs::write(junk.join("staged.json"), b"{not json").unwrap();

    let env = [
        ("SCARPA_UPDATE_MANIFEST", manifest_url.as_str()),
        ("SCARPA_UPDATE_PUBKEY", "02c6274be8cae84eb6affc29b4d38265f1be031aca3281424916293966959195"),
    ];
    for args in [
        vec!["status", "--data-dir", data.to_str().unwrap(), "--install-dir", install.to_str().unwrap(), "--json"],
        vec!["status", "--data-dir", data.to_str().unwrap(), "--install-dir", install.to_str().unwrap()],
        vec!["--version"],
        vec!["--help"],
        vec!["keygen", "--out-key", dir.path().join("k.json").to_str().unwrap(), "--json"],
    ] {
        let out = run_cli(&args, &env);
        assert!(
            out.status.success(),
            "args {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert_eq!(
        fixture.total_hits(),
        0,
        "status/version/help/keygen unexpectedly contacted the network"
    );

    // Status still works (exit 0) with a bogus manifest env pointing at a closed port.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = format!("http://{}/scarpa-update.json", listener.local_addr().unwrap());
    drop(listener);
    let out = run_cli(
        &["status", "--data-dir", data.to_str().unwrap(), "--install-dir", install.to_str().unwrap(), "--json"],
        &[
            ("SCARPA_UPDATE_MANIFEST", dead.as_str()),
            ("SCARPA_UPDATE_PUBKEY", "02c6274be8cae84eb6affc29b4d38265f1be031aca3281424916293966959195"),
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let s = stdout_json(&out);
    // Invalid staged junk is reported honestly as invalid.
    assert_eq!(s["staged"].as_array().unwrap().len(), 1);
    assert_eq!(s["staged"][0]["valid"], false);
    assert!(s["staged"][0]["problem"].as_str().unwrap().len() > 0);
}

// ---------------------------------------------------------------------------
// State / boot-ok / error surface
// ---------------------------------------------------------------------------

#[test]
fn state_boot_ok_and_error_surface_are_honest_and_typed() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    // Missing state loads as default with no state file on disk.
    let st = load_state(&data).unwrap();
    assert!(st.current.is_none() && st.previous.is_none() && st.pending.is_none());
    assert!(!state_path(&data).exists());
    assert!(read_boot_ok(&data).unwrap().is_none());
    clear_boot_ok(&data).unwrap(); // miss is OK

    // Roundtrip state with all optional records; atomic write leaves no temp siblings.
    let mut st = State::default();
    st.install_dir = Some(data.display().to_string());
    st.current = Some("0.2.0".into());
    st.previous = Some("0.1.0".into());
    st.pending = Some(Pending {
        version: "0.3.0".into(),
        target: "windows-x64".into(),
        from_version: Some("0.2.0".into()),
        install_dir: data.display().to_string(),
        relaunch: true,
        created_at: "2027-01-01T00:00:00Z".into(),
    });
    st.pending_boot = Some(PendingBoot {
        version: "0.2.0".into(),
        target: "windows-x64".into(),
        previous_version: Some("0.1.0".into()),
        started_at: "2027-01-01T00:00:00Z".into(),
        relaunch: false,
    });
    st.rollback_reason = Some("test".into());
    st.last_apply_error = Some("err".into());
    save_state(&data, &st).unwrap();
    let loaded = load_state(&data).unwrap();
    assert_eq!(loaded, st);
    for e in fs::read_dir(&data).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().to_string();
        assert!(!name.starts_with('.'), "temp leftover {name}");
    }
    // Corrupt / wrong-schema / oversized state errors are typed State/Limit.
    fs::write(state_path(&data), b"{not json").unwrap();
    assert!(matches!(load_state(&data).unwrap_err(), UpdateError::State { .. }));
    fs::write(state_path(&data), b"{\"schema\":\"scarpa.update.state/9\"}").unwrap();
    assert!(matches!(load_state(&data).unwrap_err(), UpdateError::State { .. }));
    fs::write(state_path(&data), vec![b' '; 1024 * 1024 + 1]).unwrap();
    assert!(matches!(load_state(&data).unwrap_err(), UpdateError::Limit { .. }));

    // Boot-ok marker roundtrip, clear, malformed/wrong-schema errors.
    write_boot_ok(&data, "0.2.0").unwrap();
    let marker = read_boot_ok(&data).unwrap().unwrap();
    assert_eq!(marker.schema, "scarpa.update.boot-ok/1");
    assert_eq!(marker.version, "0.2.0");
    assert!(marker.at.ends_with('Z'));
    clear_boot_ok(&data).unwrap();
    assert!(read_boot_ok(&data).unwrap().is_none());
    fs::write(boot_ok_path(&data), b"garbage").unwrap();
    assert!(matches!(read_boot_ok(&data).unwrap_err(), UpdateError::State { .. }));
    fs::write(
        boot_ok_path(&data),
        b"{\"schema\":\"scarpa.update.boot-ok/9\",\"version\":\"0.2.0\",\"at\":\"2027-01-01T00:00:00Z\"}",
    )
    .unwrap();
    assert!(matches!(read_boot_ok(&data).unwrap_err(), UpdateError::State { .. }));

    // Status reports an unreadable boot-ok honestly instead of failing.
    fs::remove_file(state_path(&data)).unwrap();
    let status = status_update(&StatusOptions {
        install_dir: Some(dir.path().join("install")),
        data_dir: Some(data.clone()),
        public_key: None,
    })
    .unwrap();
    assert!(status.boot_ok.is_none());
    assert!(status.boot_ok_problem.is_some());
    assert!(!status.state_present);
    assert!(status.staged.is_empty());
    assert!(status.current.is_none());
    assert_eq!(status.rollback_reason, None);
    assert_eq!(status.last_rollback, None);

    // Error surface: exit codes, kinds, cli_line context.
    assert_eq!(UpdateError::Usage("x".into()).exit_code(), 2);
    assert_eq!(UpdateError::Usage("x".into()).kind(), "usage");
    assert_eq!(
        UpdateError::Usage("x".into()).cli_line("ctx"),
        "scarpa-update for usage: x"
    );
    let cases: Vec<(UpdateError, &str, &str)> = vec![
        (UpdateError::Unsupported("u".into()), "unsupported", "unsupported: u"),
        (UpdateError::Config("c".into()), "config", "c"),
        (UpdateError::io_reason("p", "r"), "io", "r"),
        (UpdateError::network("https://x", "n"), "network", "n"),
        (UpdateError::signature("s", "bad"), "signature", "signature: bad"),
        (UpdateError::manifest("m", "bad"), "manifest", "manifest: bad"),
        (UpdateError::Version("v".into()), "version", "version: v"),
        (UpdateError::version_at("at", "down"), "version", "version: down"),
        (UpdateError::limit("bytes", 10, 11), "limit", "bytes is 11, above the limit of 10"),
        (
            UpdateError::Checksum {
                subject: "s".into(),
                expected: "aa".into(),
                got: "bb".into(),
            },
            "checksum",
            "sha256 mismatch: expected aa, got bb",
        ),
        (
            UpdateError::SizeMismatch {
                subject: "s".into(),
                expected: 1,
                got: 2,
            },
            "size_mismatch",
            "size mismatch: expected 1 bytes, got 2",
        ),
        (UpdateError::archive("a", "bad"), "archive", "archive: bad"),
        (UpdateError::state("st", "bad"), "state", "bad"),
        (UpdateError::staged("bad"), "staged", "bad"),
        (UpdateError::Process("bad".into()), "process", "bad"),
        (UpdateError::Health("bad".into()), "health", "bad"),
        (UpdateError::Timeout("bad".into()), "timeout", "timed out: bad"),
        (UpdateError::Cancelled("bad".into()), "cancelled", "cancelled: bad"),
    ];
    for (err, kind, reason) in cases {
        assert_eq!(err.kind(), kind, "{err:?}");
        assert_eq!(err.exit_code(), 1, "{err:?}");
        assert_eq!(err.reason(), reason, "{err:?}");
        let line = err.cli_line("fallback");
        assert!(line.starts_with("scarpa-update for "), "{line}");
        assert!(line.contains(reason), "{line}");
    }
    // Context anchoring for path/url-bearing variants.
    assert_eq!(
        UpdateError::io_reason("some/path", "x").cli_line("fallback"),
        "scarpa-update for some/path: x"
    );
    assert_eq!(
        UpdateError::version_at("manifest.json", "down").cli_line("fallback"),
        "scarpa-update for manifest.json: version: down"
    );
    assert_eq!(
        UpdateError::signature("m.json", "bad").cli_line("fallback"),
        "scarpa-update for m.json: signature: bad"
    );
    assert_eq!(
        UpdateError::Config("x".into()).cli_line("fallback"),
        "scarpa-update for fallback: x"
    );
}
