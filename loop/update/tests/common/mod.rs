//! Shared test helpers: local loopback HTTP fixture, Ed25519 test keys + signed
//! manifests, archive builders (valid + malicious), platform-aware fake UI scripts.
#![allow(dead_code)]

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use ed25519_dalek::SigningKey;
use scarpa_update::sign::{hex_encode, sign_bytes, generate_keypair};
use sha2::{Digest, Sha256};

pub struct TestKey {
    pub signing: SigningKey,
    pub pub_hex: String,
}

impl TestKey {
    pub fn new() -> Self {
        let (signing, verifying) = generate_keypair().expect("keygen");
        TestKey {
            signing,
            pub_hex: hex_encode(verifying.as_bytes()),
        }
    }
    pub fn sign(&self, bytes: &[u8]) -> String {
        sign_bytes(bytes, &self.signing)
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_encode(&Sha256::digest(bytes))
}

#[derive(Clone)]
pub struct Route {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub stall_ms: u64,
}

pub struct HttpFixture {
    addr: String,
    routes: Arc<Mutex<HashMap<String, Route>>>,
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}

impl HttpFixture {
    pub fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().unwrap().to_string();
        listener.set_nonblocking(true).unwrap();
        let routes: Arc<Mutex<HashMap<String, Route>>> = Arc::new(Mutex::new(HashMap::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let routes_thread = Arc::clone(&routes);
        let stop_thread = Arc::clone(&stop);
        let join = thread::spawn(move || {
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let routes = Arc::clone(&routes_thread);
                        thread::spawn(move || {
                            let _ = handle_conn(stream, routes);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(3));
                    }
                    Err(_) => break,
                }
            }
        });
        HttpFixture {
            addr,
            routes,
            stop,
            join: Some(join),
        }
    }

    pub fn base(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }

    pub fn route(&self, path: &str, status: u16, headers: &[(&str, &str)], body: Vec<u8>) {
        self.routes.lock().unwrap().insert(
            path.to_string(),
            Route {
                status,
                headers: headers
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
                body,
                stall_ms: 0,
            },
        );
    }

    pub fn route_bytes(&self, path: &str, body: Vec<u8>) {
        self.route(path, 200, &[], body);
    }

    pub fn route_stall(&self, path: &str, body: Vec<u8>, stall_ms: u64) {
        self.routes.lock().unwrap().insert(
            path.to_string(),
            Route {
                status: 200,
                headers: Vec::new(),
                body,
                stall_ms,
            },
        );
    }

    pub fn route_redirect(&self, path: &str, location: &str) {
        self.route(
            path,
            302,
            &[("Location", location)],
            b"redirect".to_vec(),
        );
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

fn handle_conn(mut stream: TcpStream, routes: Arc<Mutex<HashMap<String, Route>>>) -> std::io::Result<()> {
    // Accepted sockets on Windows can inherit the listener's non-blocking mode;
    // force blocking mode for this connection.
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
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 16 * 1024 {
            break;
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let first = text.lines().next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let _method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");
    let route = routes.lock().unwrap().get(path).cloned().unwrap_or(Route {
        status: 404,
        headers: Vec::new(),
        body: b"not found".to_vec(),
        stall_ms: 0,
    });
    let reason = match route.status {
        200 => "OK",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        404 => "Not Found",
        _ => "Status",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        route.status,
        reason,
        route.body.len()
    );
    for (k, v) in &route.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.flush()?;
    if route.stall_ms > 0 {
        thread::sleep(Duration::from_millis(route.stall_ms));
    }
    let _ = stream.write_all(&route.body);
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
    Ok(())
}

pub fn manifest_json(
    version: &str,
    channel: &str,
    targets: &[(&str, &str, &[u8])],
) -> String {
    let mut t = serde_json::Map::new();
    for (id, url, artifact) in targets {
        t.insert(
            id.to_string(),
            serde_json::json!({
                "url": url,
                "sha256": sha256_hex(artifact),
                "size": artifact.len() as u64,
            }),
        );
    }
    let value = serde_json::json!({
        "schema": "scarpa.update/1",
        "version": version,
        "channel": channel,
        "published_at": "2027-01-01T00:00:00Z",
        "notes_url": format!("https://example.test/scarpa/releases/tag/v{version}"),
        "targets": t,
    });
    serde_json::to_string_pretty(&value).unwrap()
}

/// Publish a signed manifest + detached sig on the fixture at `manifest_path`.
pub fn publish_manifest(
    fixture: &HttpFixture,
    manifest_path: &str,
    manifest_text: &str,
    key: &TestKey,
) -> String {
    let bytes = manifest_text.as_bytes().to_vec();
    let sig = key.sign(&bytes);
    fixture.route_bytes(manifest_path, bytes);
    fixture.route_bytes(
        &format!("{manifest_path}.sig"),
        format!("{sig}\n").into_bytes(),
    );
    fixture.url(manifest_path)
}

// ---------------------------------------------------------------------------
// Archive builders
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct ZipSpec {
    pub name: String,
    pub data: Vec<u8>,
    pub dir: bool,
    pub symlink_target: Option<String>,
}

impl ZipSpec {
    pub fn file(name: &str, data: &[u8]) -> Self {
        ZipSpec {
            name: name.to_string(),
            data: data.to_vec(),
            dir: false,
            symlink_target: None,
        }
    }
    pub fn dir(name: &str) -> Self {
        ZipSpec {
            name: name.to_string(),
            data: Vec::new(),
            dir: true,
            symlink_target: None,
        }
    }
    pub fn symlink(name: &str, target: &str) -> Self {
        ZipSpec {
            name: name.to_string(),
            data: Vec::new(),
            dir: false,
            symlink_target: Some(target.to_string()),
        }
    }
}

pub fn make_zip(specs: &[ZipSpec]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o755);
        for spec in specs {
            if spec.dir {
                writer
                    .add_directory(spec.name.trim_end_matches('/'), opts)
                    .unwrap();
            } else if let Some(target) = &spec.symlink_target {
                writer.add_symlink(&spec.name, target, opts).unwrap();
            } else {
                writer.start_file(&spec.name, opts).unwrap();
                writer.write_all(&spec.data).unwrap();
            }
        }
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

#[derive(Clone)]
pub struct TarSpec {
    pub name: String,
    pub data: Vec<u8>,
    pub kind: TarKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TarKind {
    File,
    Dir,
    Symlink,
    Hardlink,
}

impl TarSpec {
    pub fn file(name: &str, data: &[u8]) -> Self {
        TarSpec {
            name: name.to_string(),
            data: data.to_vec(),
            kind: TarKind::File,
        }
    }
    pub fn dir(name: &str) -> Self {
        TarSpec {
            name: name.to_string(),
            data: Vec::new(),
            kind: TarKind::Dir,
        }
    }
    pub fn symlink(name: &str, target: &str) -> Self {
        TarSpec {
            name: name.to_string(),
            data: target.as_bytes().to_vec(),
            kind: TarKind::Symlink,
        }
    }
    pub fn hardlink(name: &str, target: &str) -> Self {
        TarSpec {
            name: name.to_string(),
            data: target.as_bytes().to_vec(),
            kind: TarKind::Hardlink,
        }
    }
}

fn tar_octal(field: &mut [u8], value: u64) {
    let digits = field.len() - 1;
    let s = format!("{value:0digits$o}");
    field[..digits].copy_from_slice(&s.as_bytes()[..digits]);
    field[digits] = 0;
}

fn raw_tar_header(name: &str, typeflag: u8, size: u64, link: &str) -> [u8; 512] {
    let mut h = [0u8; 512];
    let name_bytes = name.as_bytes();
    let n = name_bytes.len().min(100);
    h[..n].copy_from_slice(&name_bytes[..n]);
    tar_octal(&mut h[100..108], 0o755);
    tar_octal(&mut h[108..116], 0);
    tar_octal(&mut h[116..124], 0);
    tar_octal(&mut h[124..136], size);
    tar_octal(&mut h[136..148], 0);
    for b in &mut h[148..156] {
        *b = b' ';
    }
    h[156] = typeflag;
    let link_bytes = link.as_bytes();
    let l = link_bytes.len().min(100);
    h[157..157 + l].copy_from_slice(&link_bytes[..l]);
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    let sum: u32 = h.iter().map(|b| *b as u32).sum();
    let chk = format!("{sum:06o}\0 ");
    h[148..156].copy_from_slice(chk.as_bytes());
    h
}

/// Raw tar writer (so malicious paths such as `../evil` and duplicates can be
/// constructed; the high-level tar crate refuses those on write).
pub fn make_tar_gz(specs: &[TarSpec]) -> Vec<u8> {
    let mut tar_bytes: Vec<u8> = Vec::new();
    for spec in specs {
        let (typeflag, body): (u8, &[u8]) = match spec.kind {
            TarKind::File => (b'0', &spec.data),
            TarKind::Dir => (b'5', &[]),
            TarKind::Symlink => (b'2', &[]),
            TarKind::Hardlink => (b'1', &[]),
        };
        let link = match spec.kind {
            TarKind::Symlink | TarKind::Hardlink => {
                String::from_utf8_lossy(&spec.data).to_string()
            }
            _ => String::new(),
        };
        let header = raw_tar_header(&spec.name, typeflag, body.len() as u64, &link);
        tar_bytes.extend_from_slice(&header);
        if !body.is_empty() {
            tar_bytes.extend_from_slice(body);
            let rem = body.len() % 512;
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

/// Valid host artifact for the current host target.
pub fn make_host_artifact(target: &str) -> Vec<u8> {
    match target {
        "windows-x64" => make_zip(&[
            ZipSpec::file("scarpa-ui.exe", b"new-ui-binary"),
            ZipSpec::file("scarpa-core.exe", b"new-core-binary"),
        ]),
        "linux-x64" | "linux-arm64" => make_tar_gz(&[
            TarSpec::file("scarpa-ui", b"new-ui-binary"),
            TarSpec::file("scarpa-core", b"new-core-binary"),
        ]),
        "macos-arm64" => make_tar_gz(&[
            TarSpec::dir("Scarpa.app/"),
            TarSpec::dir("Scarpa.app/Contents/"),
            TarSpec::dir("Scarpa.app/Contents/MacOS/"),
            TarSpec::file("Scarpa.app/Contents/MacOS/scarpa-ui", b"new-ui-binary"),
            TarSpec::file("Scarpa.app/Contents/Resources/readme.txt", b"new"),
        ]),
        other => panic!("unknown target {other}"),
    }
}

// ---------------------------------------------------------------------------
// Fake UI scripts (platform-aware: .cmd on Windows, .sh on Unix)
// ---------------------------------------------------------------------------

fn escape_sh_single(s: &str) -> String {
    s.replace('\'', "'\\''")
}

pub fn write_script(dir: &Path, name: &str, windows_body: &str, unix_body: &str) -> PathBuf {
    let _ = (windows_body, unix_body);
    #[cfg(windows)]
    {
        let path = dir.join(format!("{name}.cmd"));
        let body = format!("@echo off\r\n{}\r\nexit /b 0\r\n", windows_body.replace('\n', "\r\n"));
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

/// Fake UI that writes a valid boot-ok marker for `version` and exits 0.
pub fn fake_ui_boot_ok(dir: &Path, data_dir: &Path, version: &str) -> PathBuf {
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

/// Fake UI that exits immediately without writing boot-ok.
pub fn fake_ui_exit(dir: &Path) -> PathBuf {
    write_script(dir, "fake-ui-exit", "exit /b 0", "exit 0")
}

/// Fake UI that sleeps for `secs` seconds without writing boot-ok.
pub fn fake_ui_sleep(dir: &Path, secs: u32) -> PathBuf {
    let win = format!("\"%SystemRoot%\\System32\\ping.exe\" -n {} 127.0.0.1 >nul", secs + 1);
    let unix = format!("sleep {secs}");
    write_script(dir, &format!("fake-ui-sleep-{secs}"), &win, &unix)
}

/// Spawn a fake process (used as a UI-running stand-in).
pub fn spawn_script(script: &Path) -> Child {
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
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn fake script")
}

/// Seed an install root with an old version payload and matching state.json.
pub fn seed_install(data_dir: &Path, install_dir: &Path, target: &str, version: &str) {
    use scarpa_update::state::{layout_for_target, save_state, State};
    let layout = layout_for_target(target).unwrap();
    let current = layout.current_dir(install_dir);
    fs::create_dir_all(&current).unwrap();
    match layout {
        scarpa_update::state::Layout::FlatBin => {
            fs::write(current.join("old-marker.txt"), format!("old {version}")).unwrap();
        }
        scarpa_update::state::Layout::MacApp => {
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

pub fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
