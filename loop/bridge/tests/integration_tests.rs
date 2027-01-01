//! End-to-end bridge integration tests against the real `scarpa-relay` server binary
//! (`--no-tls`, `--port 0`, fixed token), a fake plain-HTTP/WS phone, the mock agent
//! provider, mock speech/TTS, and the real `scarpa-loop` authority.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const TEST_TOKEN: &str = "test-token-0123456789";

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(tag: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "scarpa-bridge-test-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        TestDir { path }
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn exe_name(base: &str) -> String {
    format!("{base}{}", std::env::consts::EXE_SUFFIX)
}

fn loop_exe() -> PathBuf {
    if let Ok(p) = std::env::var("SCARPA_LOOP_EXE") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return p;
        }
    }
    let name = exe_name("scarpa-loop");
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(&name));
            if let Some(contents) = dir.parent() {
                candidates.push(contents.join("Resources").join(&name));
            }
        }
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    candidates.push(repo.join("build").join(&name));
    if let Ok(td) = std::env::var("CARGO_TARGET_DIR") {
        candidates.push(PathBuf::from(&td).join("debug").join(&name));
        candidates.push(PathBuf::from(&td).join("release").join(&name));
    }
    candidates.push(repo.join("target").join("debug").join(&name));
    candidates.push(repo.join("target").join("release").join(&name));
    for cand in &candidates {
        if cand.is_file() {
            return cand.clone();
        }
    }
    panic!(
        "scarpa-loop authority missing (looked in {:?}); build it (Windows: scripts\\loop-build.ps1, or cargo xtask build)",
        candidates
    );
}

fn relay_exe() -> PathBuf {
    if let Ok(p) = std::env::var("SCARPA_RELAY_EXE") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return p;
        }
    }
    let name = exe_name("scarpa-relay");
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(td) = std::env::var("CARGO_TARGET_DIR") {
        candidates.push(PathBuf::from(&td).join("debug").join(&name));
        candidates.push(PathBuf::from(&td).join("release").join(&name));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(&name));
            if let Some(contents) = dir.parent() {
                candidates.push(contents.join("Resources").join(&name));
            }
        }
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    candidates.push(repo.join("build").join(&name));
    candidates.push(repo.join("loop").join("relay").join("target").join("debug").join(&name));
    candidates.push(repo.join("loop").join("relay").join("target").join("release").join(&name));
    candidates.push(repo.join("target").join("debug").join(&name));
    candidates.push(repo.join("target").join("release").join(&name));
    for c in &candidates {
        if c.is_file() {
            return c.clone();
        }
    }
    panic!(
        "scarpa-relay binary not found (looked in {:?}); build it with `cargo build --offline` in loop/relay or set SCARPA_RELAY_EXE",
        candidates
    );
}

fn bridge_exe() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-bridge")
}

struct RelayProc {
    child: Option<Child>,
    port: u16,
}

impl RelayProc {
    fn kill(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for RelayProc {
    fn drop(&mut self) {
        self.kill();
    }
}

fn spawn_relay_process(dir: &Path, tag: &str, port: Option<u16>) -> RelayProc {
    let log_path = dir.join(format!("relay-{tag}.log"));
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&log_path)
        .expect("create relay log");
    let port_arg = port.unwrap_or(0).to_string();
    let child = Command::new(relay_exe())
        .args([
            "serve",
            "--bind",
            "127.0.0.1",
            "--port",
            &port_arg,
            "--no-tls",
            "--token",
            TEST_TOKEN,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::from(file.try_clone().expect("dup relay log")))
        .stderr(Stdio::from(file))
        .spawn()
        .expect("spawn scarpa-relay");
    let mut proc = RelayProc {
        child: Some(child),
        port: port.unwrap_or(0),
    };
    if proc.port == 0 {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let text = std::fs::read_to_string(&log_path).unwrap_or_default();
            if let Some(port) = parse_relay_bind_port(&text) {
                proc.port = port;
                break;
            }
            if let Ok(Some(status)) = proc.child.as_mut().unwrap().try_wait() {
                panic!(
                    "scarpa-relay exited early ({status}); log:\n{}",
                    std::fs::read_to_string(&log_path).unwrap_or_default()
                );
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for relay bind line; log:\n{}",
                text
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    } else {
        // Wait until the restarted relay has printed its bind line.
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let text = std::fs::read_to_string(&log_path).unwrap_or_default();
            if parse_relay_bind_port(&text).is_some() {
                break;
            }
            if let Ok(Some(status)) = proc.child.as_mut().unwrap().try_wait() {
                if Instant::now() >= deadline {
                    panic!("scarpa-relay failed to restart ({status}); log:\n{text}");
                }
                // Port may still be held; retry by caller.
                proc.child = None;
                return proc;
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    proc
}

fn parse_relay_bind_port(log: &str) -> Option<u16> {
    for line in log.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("bind") {
            let rest = rest.trim();
            let addr = rest.split_whitespace().next()?;
            if let Some((_, port)) = addr.rsplit_once(':') {
                if let Ok(p) = port.parse::<u16>() {
                    if p != 0 {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

async fn start_relay(dir: &Path, tag: &str) -> RelayProc {
    spawn_relay_process(dir, tag, None)
}

async fn restart_relay_on_port(dir: &Path, tag: &str, port: u16) -> RelayProc {
    let mut last = None;
    for _ in 0..80 {
        let proc = spawn_relay_process(dir, tag, Some(port));
        if proc.child.is_some() {
            return proc;
        }
        last = Some(proc);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("could not restart relay on port {port}: {:?}", last.map(|p| p.port));
}

async fn http_get_json(port: u16, path: &str) -> Value {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect relay http");
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("http response head");
    serde_json::from_slice(&raw[split + 4..]).expect("json body")
}

async fn interface_status(port: u16) -> Value {
    http_get_json(port, "/api/interface/status").await
}

struct Env {
    dir: TestDir,
    ws: PathBuf,
    plan: PathBuf,
    settings: PathBuf,
    scenario: PathBuf,
}

impl Env {
    fn new(tag: &str) -> Self {
        let dir = TestDir::new(tag);
        let ws = dir.path.join("workspace");
        std::fs::create_dir_all(&ws).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tests")
            .join("fixtures")
            .join("plan-schema9.scarpa");
        let plan = ws.join("plan.scarpa");
        std::fs::copy(&fixture, &plan).unwrap();
        let settings = dir.path.join("settings.json");
        std::fs::write(
            &settings,
            r#"{
  "schema": "scarpa.settings/1",
  "theme": "dark",
  "speech": {"model_id": "", "language": "auto", "cleanup_style": "polished", "vocabulary_note": ""},
  "voice": {"enabled": false, "engine": "", "voice_id": ""}
}"#,
        )
        .unwrap();
        let scenario = write_scenario(
            &dir.path.join("scenario.json"),
            "Proposing one line.",
            "Queued a pending line proposal.",
        );
        Env {
            dir,
            ws,
            plan,
            settings,
            scenario,
        }
    }

    fn audit_path(&self) -> PathBuf {
        self.ws.join(".scarpa-bridge").join("audit.jsonl")
    }

    fn agent_audit_path(&self) -> PathBuf {
        self.ws.join(".scarpa-agent").join("audit.jsonl")
    }

    fn spawn_bridge(&self, mode: &str, relay_url: &str, extra: &[&str]) -> ChildGuard {
        let mut cmd = Command::new(bridge_exe());
        cmd.arg(mode)
            .arg("--plan")
            .arg(&self.plan)
            .arg("--agent")
            .arg("drafter")
            .arg("--relay-url")
            .arg(relay_url)
            .arg("--relay-token")
            .arg(TEST_TOKEN)
            .arg("--provider")
            .arg("mock")
            .arg("--mock-scenario")
            .arg(&self.scenario)
            .arg("--speech")
            .arg("mock")
            .arg("--settings")
            .arg(&self.settings)
            .arg("--workspace")
            .arg(&self.ws)
            .arg("--approver")
            .arg("human:phone")
            .arg("--poll-ms")
            .arg("20");
        for a in extra {
            cmd.arg(a);
        }
        let out_log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.path.join("bridge-stdout.log"))
            .expect("bridge stdout log");
        let err_log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.path.join("bridge-stderr.log"))
            .expect("bridge stderr log");
        cmd.env("SCARPA_LOOP_EXE", loop_exe())
            .env_remove("SCARPA_AGENTS_DIR")
            .env_remove("SCARPA_MODEL_DIR")
            .env_remove("SCARPA_SETTINGS_PATH")
            .env_remove("SCARPA_TRANSCRIBE_BIN")
            .env_remove("SCARPA_TRANSCRIBE_MODEL")
            .stdin(Stdio::null())
            .stdout(Stdio::from(out_log))
            .stderr(Stdio::from(err_log));
        ChildGuard {
            child: cmd.spawn().expect("spawn scarpa-bridge"),
        }
    }
}

fn write_scenario(path: &Path, text1: &str, text2: &str) -> PathBuf {
    let scenario = json!({
        "schema": "scarpa.agent.mock/1",
        "description": "bridge test scenario: one line commit proposal",
        "turns": [
            {
                "text": text1,
                "tool_calls": [
                    {
                        "name": "drawing_line_create",
                        "args": {"layer": "curves", "a_um": [0, 0], "b_um": [60000, 0], "mode": "commit"}
                    }
                ]
            },
            {"text": text2, "tool_calls": []}
        ],
        "final_text": "Done."
    });
    std::fs::write(path, serde_json::to_vec_pretty(&scenario).unwrap()).unwrap();
    path.to_path_buf()
}

struct ChildGuard {
    child: Child,
}

impl ChildGuard {
    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Phone {
    ws: Ws,
}

impl Phone {
    async fn connect(port: u16, device: &str) -> Phone {
        let url = format!("ws://127.0.0.1:{port}/ws/phone?token={TEST_TOKEN}&device={device}");
        let mut last_err = String::new();
        for _ in 0..80 {
            match tokio_tungstenite::connect_async(&url).await {
                Ok((ws, _)) => return Phone { ws },
                Err(e) => {
                    last_err = e.to_string();
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
            }
        }
        panic!("connect fake phone ws failed: {last_err}");
    }

    async fn send_json(&mut self, v: Value) {
        self.ws
            .send(Message::Text(v.to_string().into()))
            .await
            .expect("send text");
    }

    async fn send_binary(&mut self, bytes: Vec<u8>) {
        self.ws
            .send(Message::Binary(bytes.into()))
            .await
            .expect("send binary");
    }

    /// Send an intent and wait for its `ack` (skipping state/proposal/tts messages).
    async fn send_intent(&mut self, v: Value) -> Value {
        let kind = v["type"].as_str().unwrap().to_string();
        self.send_json(v).await;
        self.wait_ack(&kind, Duration::from_secs(5)).await
    }

    async fn wait_ack(&mut self, kind: &str, timeout: Duration) -> Value {
        let deadline = Instant::now() + timeout;
        loop {
            let rem = deadline.saturating_duration_since(Instant::now());
            assert!(!rem.is_zero(), "timeout waiting for ack of {kind}");
            let msg = tokio::time::timeout(rem, self.ws.next())
                .await
                .unwrap_or_else(|_| panic!("timeout waiting for ack of {kind}"))
                .expect("ws closed waiting for ack")
                .expect("ws error waiting for ack");
            if let Message::Text(t) = msg {
                let v: Value = serde_json::from_str(&t).expect("json text");
                if v["type"] == "ack"
                    && v["kind"] == kind
                    && (v.get("ok").is_some() || v.get("accepted").is_some())
                {
                    return v;
                }
            }
        }
    }

    async fn wait_state<F>(&mut self, timeout: Duration, mut pred: F) -> Value
    where
        F: FnMut(&Value) -> bool,
    {
        let deadline = Instant::now() + timeout;
        loop {
            let rem = deadline.saturating_duration_since(Instant::now());
            assert!(!rem.is_zero(), "timeout waiting for matching state");
            let msg = tokio::time::timeout(rem, self.ws.next())
                .await
                .expect("timeout waiting for state")
                .expect("ws closed waiting for state")
                .expect("ws error waiting for state");
            if let Message::Text(t) = msg {
                let v: Value = serde_json::from_str(&t).expect("json text");
                if v["type"] == "state" && pred(&v) {
                    return v;
                }
            }
        }
    }

    async fn wait_state_tts_and_frames(&mut self, timeout: Duration) -> (Value, Vec<Vec<u8>>) {
        let deadline = Instant::now() + timeout;
        let mut frames = Vec::new();
        let mut last_speaking_state: Option<Value> = None;
        loop {
            let rem = deadline.saturating_duration_since(Instant::now());
            assert!(
                !rem.is_zero(),
                "timeout waiting for TTS frames; got {} frames",
                frames.len()
            );
            let msg = tokio::time::timeout(rem, self.ws.next())
                .await
                .expect("timeout waiting for TTS frames")
                .expect("ws closed waiting for TTS")
                .expect("ws error waiting for TTS");
            match msg {
                Message::Binary(b) => frames.push(b.to_vec()),
                Message::Text(t) => {
                    let v: Value = serde_json::from_str(&t).expect("json text");
                    if v["type"] == "state" && v["tts"]["speaking"] == true {
                        last_speaking_state = Some(v);
                    }
                }
                _ => {}
            }
            if !frames.is_empty() && last_speaking_state.is_some() {
                return (last_speaking_state.unwrap(), frames);
            }
        }
    }
}

fn pcm16_chunk(samples: usize, value: i16) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples * 2);
    for _ in 0..samples {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

const CODEC_PCM16: u8 = 0;
const CODEC_OPUS: u8 = 1;

fn sca1(seq: u32, codec: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(21 + payload.len());
    out.extend_from_slice(b"SCA1");
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(&(1_700_000_000_000_000u64 + seq as u64 * 1000).to_le_bytes());
    out.push(codec);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

struct Scv1 {
    seq: u32,
    codec: u8,
    sample_rate: u32,
    payload: Vec<u8>,
}

fn decode_scv1(bytes: &[u8]) -> Scv1 {
    assert!(bytes.len() >= 25, "SCV1 frame too short: {}", bytes.len());
    assert_eq!(&bytes[0..4], b"SCV1", "bad SCV1 magic");
    let seq = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let codec = bytes[16];
    let sample_rate = u32::from_le_bytes([bytes[17], bytes[18], bytes[19], bytes[20]]);
    let payload_len = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]) as usize;
    assert_eq!(payload_len, bytes.len() - 25, "SCV1 payload length mismatch");
    assert!(payload_len > 0);
    Scv1 {
        seq,
        codec,
        sample_rate,
        payload: bytes[25..].to_vec(),
    }
}

fn audit_lines(path: &Path) -> Vec<Value> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("audit line json"))
        .collect()
}

fn find_audit<'a>(lines: &'a [Value], event: &str) -> Vec<&'a Value> {
    lines
        .iter()
        .filter(|v| v["event"].as_str() == Some(event))
        .collect()
}

fn plan_report(plan: &Path) -> String {
    let out = Command::new(loop_exe())
        .arg("report")
        .arg(plan)
        .output()
        .expect("run scarpa-loop report");
    assert!(
        out.status.success(),
        "report failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn entities_total(report: &str) -> Option<u32> {
    for line in report.lines() {
        if let Some(rest) = line.trim().strip_prefix("entities total=") {
            let tok = rest.split_whitespace().next()?;
            return tok.parse().ok();
        }
    }
    None
}

async fn send_ptt_pcm16(phone: &mut Phone, payload: &[u8], codec: u8) {
    let ack = phone.send_intent(json!({"type": "voice_start"})).await;
    assert_eq!(ack["ok"], true);
    phone.send_binary(sca1(1, codec, payload)).await;
    let audio_ack = phone.wait_ack("audio", Duration::from_secs(5)).await;
    assert_eq!(audio_ack["accepted"], true);
    let stop_ack = phone.send_intent(json!({"type": "voice_stop"})).await;
    assert_eq!(stop_ack["ok"], true);
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn initial_state_published_and_late_join_gets_latest() {
    let env = Env::new("initial");
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    // Phone joins before the bridge publishes: it must receive the initial state once
    // the bridge publishes it (relay stores latest).
    let mut phone = Phone::connect(port, "fake-phone").await;
    let mut bridge = env.spawn_bridge("run", &url, &["--tts", "off"]);
    let state = phone
        .wait_state(Duration::from_secs(8), |s| {
            s["schema"] == "scarpa.phone/1" && s["seq"].as_u64().unwrap_or(0) >= 1
        })
        .await;
    assert_eq!(state["schema"], "scarpa.phone/1");
    assert_eq!(state["plan"]["name"], "ui0-curves-demo");
    assert!(state["plan"]["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s.as_str().unwrap().contains("layout1")));
    assert_eq!(state["plan"]["active_space"], "model");
    assert_eq!(state["agent"]["id"], "drafter");
    assert_eq!(state["agent"]["name"], "Drafter");
    assert_eq!(state["agent"]["status"], "idle");
    assert!(state["proposals"].as_array().unwrap().is_empty());
    assert!(state["transcript"].as_array().unwrap().is_empty());
    assert_eq!(state["errors"]["error"], 0);
    assert_eq!(state["errors"]["warn"], 0);
    assert_eq!(state["tts"]["speaking"], false);
    assert!(state["register"]["derived"].as_array().unwrap().len() <= 32);
    assert!(!state["register"]["not_claimed"].as_array().unwrap().is_empty());

    // A late joiner gets the latest stored snapshot from the relay.
    let mut phone2 = Phone::connect(port, "fake-phone-2").await;
    let state2 = phone2
        .wait_state(Duration::from_secs(5), |s| s["type"] == "state")
        .await;
    assert_eq!(state2["seq"], state["seq"]);
    assert_eq!(state2["plan"]["name"], state["plan"]["name"]);

    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn prompt_produces_transcript_and_pending_proposal() {
    let env = Env::new("prompt");
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge("run", &url, &["--tts", "off"]);
    let mut phone = Phone::connect(port, "fake-phone").await;
    let initial = phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;
    let initial_seq = initial["seq"].as_u64().unwrap();
    let plan_before = std::fs::read(&env.plan).unwrap();

    let ack = phone
        .send_intent(json!({"type": "prompt", "text": "Draw a 60 mm guide line on layer curves"}))
        .await;
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["kind"], "prompt");

    let state = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["proposals"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
        })
        .await;
    assert!(state["seq"].as_u64().unwrap() > initial_seq, "state seq must grow");
    let transcript = state["transcript"].as_array().unwrap();
    assert!(transcript.iter().any(|t| t["role"] == "user"
        && t["text"].as_str().unwrap().contains("Draw a 60 mm guide line")));
    assert!(transcript.iter().any(|t| t["role"] == "agent"
        && t["text"].as_str().unwrap().contains("Queued a pending line proposal")));
    let props = state["proposals"].as_array().unwrap();
    assert_eq!(props.len(), 1);
    let p = &props[0];
    assert_eq!(p["state"], "pending");
    assert_eq!(p["agent"], "drafter");
    assert!(p["id"].as_str().unwrap().starts_with("p-"));
    assert!(p["summary"].as_str().unwrap().contains("drawing.line.create"));
    assert!(!p["register_delta"].as_str().unwrap().is_empty());
    assert_eq!(state["agent"]["status"], "proposing");
    assert_eq!(state["register"]["proposed"].as_array().unwrap().len(), 1);
    assert_eq!(std::fs::read(&env.plan).unwrap(), plan_before, "plan must not change without accept");
    // Audit has the intent and the agent turn, without transcript text by default.
    let lines = audit_lines(&env.audit_path());
    assert!(!find_audit(&lines, "intent").is_empty());
    let turns = find_audit(&lines, "agent_turn");
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0]["ok"], true);
    assert!(turns[0].get("reply").is_none(), "transcript text not audited by default");
    assert!(turns[0]["reply_chars"].as_u64().unwrap() > 0);

    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accept_changes_plan_once_audits_approver_and_ignores_duplicate() {
    let env = Env::new("accept");
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge("run", &url, &["--tts", "off"]);
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;

    phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    let prop_state = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["proposals"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
        })
        .await;
    let proposal_id = prop_state["proposals"][0]["id"].as_str().unwrap().to_string();
    let plan_before = std::fs::read(&env.plan).unwrap();
    assert_eq!(entities_total(&plan_report(&env.plan)), Some(12));

    let ack = phone
        .send_intent(json!({"type": "proposal_accept", "id": proposal_id}))
        .await;
    assert_eq!(ack["ok"], true);
    let accepted = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["proposals"]
                .as_array()
                .map(|a| a.iter().any(|p| p["state"] == "accepted"))
                .unwrap_or(false)
        })
        .await;
    let p = &accepted["proposals"][0];
    assert_eq!(p["id"], proposal_id);
    assert_eq!(p["state"], "accepted");
    assert_eq!(accepted["errors"]["error"], 0);
    assert_eq!(accepted["register"]["proposed"].as_array().unwrap().len(), 0);
    // Adding the line raises the plan's derived register count from 11 to 12.
    assert_eq!(accepted["register"]["derived"].as_array().unwrap().len(), 12);
    assert_eq!(accepted["agent"]["status"], "idle");

    let plan_after = std::fs::read(&env.plan).unwrap();
    assert_ne!(plan_after, plan_before, "accept must write the plan");
    assert_eq!(entities_total(&plan_report(&env.plan)), Some(13));

    // Bridge audit records the decision with approver + proposal id.
    let lines = audit_lines(&env.audit_path());
    let accepts = find_audit(&lines, "proposal_accept");
    assert_eq!(accepts.len(), 1);
    assert_eq!(accepts[0]["proposal_id"], proposal_id);
    assert_eq!(accepts[0]["approver"], "human:phone");
    assert_eq!(accepts[0]["ok"], true);
    assert_eq!(accepts[0]["after_sha256"].as_str().unwrap().len(), 64);
    // Agent audit keeps its own record with approver provenance.
    let agent_lines = audit_lines(&env.agent_audit_path());
    let agent_accepts = find_audit(&agent_lines, "proposal_accepted");
    assert_eq!(agent_accepts.len(), 1);
    assert_eq!(agent_accepts[0]["approver"], "human:phone");
    assert_eq!(agent_accepts[0]["proposal_id"], proposal_id);

    // Duplicate accept: relay first-wins refuses it and the plan does not change again.
    let dup = phone
        .send_intent(json!({"type": "proposal_accept", "id": proposal_id}))
        .await;
    assert_eq!(dup["ok"], false);
    assert_eq!(dup["reason"], "already_decided");
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert_eq!(std::fs::read(&env.plan).unwrap(), plan_after, "plan must be changed once");
    let lines2 = audit_lines(&env.audit_path());
    assert_eq!(find_audit(&lines2, "proposal_accept").len(), 1);
    assert!(find_audit(&lines2, "proposal_duplicate_ignored").is_empty());
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reject_leaves_plan_unchanged_and_updates_state() {
    let env = Env::new("reject");
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge("run", &url, &["--tts", "off"]);
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;
    phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    let prop_state = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["proposals"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
        })
        .await;
    let proposal_id = prop_state["proposals"][0]["id"].as_str().unwrap().to_string();
    let plan_before = std::fs::read(&env.plan).unwrap();

    let ack = phone
        .send_intent(json!({"type": "proposal_reject", "id": proposal_id}))
        .await;
    assert_eq!(ack["ok"], true);
    let rejected = phone
        .wait_state(Duration::from_secs(10), |s| {
            s["proposals"]
                .as_array()
                .map(|a| a.iter().any(|p| p["state"] == "rejected"))
                .unwrap_or(false)
        })
        .await;
    assert_eq!(rejected["proposals"][0]["state"], "rejected");
    assert_eq!(rejected["errors"]["error"], 0);
    assert_eq!(rejected["register"]["proposed"].as_array().unwrap().len(), 0);
    assert_eq!(std::fs::read(&env.plan).unwrap(), plan_before, "reject must not change plan");
    assert_eq!(entities_total(&plan_report(&env.plan)), Some(12));

    let lines = audit_lines(&env.audit_path());
    let rejects = find_audit(&lines, "proposal_reject");
    assert_eq!(rejects.len(), 1);
    assert_eq!(rejects[0]["proposal_id"], proposal_id);
    assert_eq!(rejects[0]["approver"], "human:phone");
    let agent_lines = audit_lines(&env.agent_audit_path());
    assert_eq!(find_audit(&agent_lines, "proposal_rejected").len(), 1);

    let dup = phone
        .send_intent(json!({"type": "proposal_reject", "id": proposal_id}))
        .await;
    assert_eq!(dup["ok"], false);
    assert_eq!(dup["reason"], "already_decided");
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stale_base_proposal_errors_typed_and_stays_pending() {
    let env = Env::new("stale");
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge("run", &url, &["--tts", "off"]);
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;
    phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    let prop_state = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["proposals"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
        })
        .await;
    let proposal_id = prop_state["proposals"][0]["id"].as_str().unwrap().to_string();

    // Externally change the plan so the proposal's base hash is stale.
    let mut changed = std::fs::read(&env.plan).unwrap();
    changed.push(0);
    std::fs::write(&env.plan, &changed).unwrap();

    let ack = phone
        .send_intent(json!({"type": "proposal_accept", "id": proposal_id}))
        .await;
    assert_eq!(ack["ok"], true);
    let failed = phone
        .wait_state(Duration::from_secs(10), |s| {
            s["errors"]["error"].as_u64().unwrap_or(0) >= 1
                && s["transcript"]
                    .as_array()
                    .map(|a| {
                        a.iter().any(|t| {
                            t["text"].as_str().unwrap_or("").contains("StaleBase")
                        })
                    })
                    .unwrap_or(false)
        })
        .await;
    assert_eq!(failed["proposals"][0]["state"], "pending", "stale accept leaves proposal pending");
    assert_eq!(std::fs::read(&env.plan).unwrap(), changed, "nothing written to plan");
    let lines = audit_lines(&env.audit_path());
    let fails = find_audit(&lines, "proposal_accept_failed");
    assert_eq!(fails.len(), 1);
    assert_eq!(fails[0]["proposal_id"], proposal_id);
    assert_eq!(fails[0]["error"]["code"], "StaleBase");
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn proposal_edit_starts_agent_turn_with_proposal_context() {
    let env = Env::new("edit");
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge("run", &url, &["--tts", "off"]);
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;
    phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    let prop_state = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["proposals"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
        })
        .await;
    let proposal_id = prop_state["proposals"][0]["id"].as_str().unwrap().to_string();

    let ack = phone
        .send_intent(json!({"type": "proposal_edit", "id": proposal_id, "text": "make it longer"}))
        .await;
    assert_eq!(ack["ok"], true);
    let edited = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["transcript"]
                .as_array()
                .map(|a| {
                    a.iter().any(|t| {
                        t["role"] == "user"
                            && t["text"].as_str().unwrap_or("").contains("Edit proposal")
                            && t["text"].as_str().unwrap_or("").contains("make it longer")
                    })
                })
                .unwrap_or(false)
                && s["proposals"].as_array().map(|a| a.len() >= 2).unwrap_or(false)
        })
        .await;
    let transcript = edited["transcript"].as_array().unwrap();
    assert!(transcript.iter().any(|t| t["role"] == "agent"
        && t["text"].as_str().unwrap().contains("Queued a pending line proposal")));
    let lines = audit_lines(&env.audit_path());
    let edit = find_audit(&lines, "proposal_edit");
    assert_eq!(edit.len(), 1);
    assert_eq!(edit[0]["proposal_id"], proposal_id);
    assert_eq!(edit[0]["has_text"], true);
    assert!(edit[0].get("text").is_none(), "edit text not audited by default");
    assert!(edit[0]["text_chars"].as_u64().unwrap() > 0);
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ptt_pcm16_mock_transcript_codec1_notice_and_partial_disconnect() {
    let env = Env::new("ptt");
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge("run", &url, &["--tts", "off"]);
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;

    // PCM16 PTT: voice_start + SCA1 chunk + voice_stop -> relay utterance -> mock ASR.
    let payload = pcm16_chunk(1600, 500); // 100 ms at 16 kHz mono
    send_ptt_pcm16(&mut phone, &payload, CODEC_PCM16).await;
    let state = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["transcript"]
                .as_array()
                .map(|a| {
                    a.iter().any(|t| {
                        t["role"] == "user"
                            && t["text"]
                                .as_str()
                                .unwrap_or("")
                                .to_lowercase()
                                .contains("mock transcript")
                    })
                })
                .unwrap_or(false)
                && s["proposals"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
        })
        .await;
    let transcript = state["transcript"].as_array().unwrap();
    let user_text = transcript
        .iter()
        .find(|t| t["role"] == "user")
        .and_then(|t| t["text"].as_str())
        .unwrap();
    assert_eq!(user_text, "Mock transcript (100 ms).");
    assert!(transcript.iter().any(|t| t["role"] == "agent"
        && t["text"].as_str().unwrap().contains("Queued a pending line proposal")));
    let user_count_before = transcript.iter().filter(|t| t["role"] == "user").count();
    let warn_before = state["errors"]["warn"].as_u64().unwrap();
    let lines = audit_lines(&env.audit_path());
    let asr = find_audit(&lines, "asr_transcript");
    assert_eq!(asr.len(), 1);
    assert_eq!(asr[0]["utterance_id"], 1);
    assert!(asr[0].get("raw").is_none(), "raw transcript not audited by default");
    assert_eq!(asr[0]["raw_chars"].as_u64().unwrap(), "mock transcript (100 ms)".len() as u64);

    // Codec 1 (WebM/Opus): typed unsupported notice, no fake transcript.
    send_ptt_pcm16(&mut phone, &[1, 2, 3, 4], CODEC_OPUS).await;
    let codec1 = phone
        .wait_state(Duration::from_secs(10), |s| {
            s["errors"]["warn"].as_u64().unwrap_or(0) > warn_before
                && s["transcript"]
                    .as_array()
                    .map(|a| {
                        a.iter().any(|t| {
                            t["role"] == "system"
                                && t["text"].as_str().unwrap_or("").contains("WebM/Opus")
                        })
                    })
                    .unwrap_or(false)
        })
        .await;
    let user_after = codec1["transcript"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["role"] == "user")
        .count();
    assert_eq!(user_after, user_count_before, "codec 1 must not create a user transcript");
    let lines = audit_lines(&env.audit_path());
    let unsupported = find_audit(&lines, "asr_unsupported");
    assert_eq!(unsupported.len(), 1);
    assert_eq!(unsupported[0]["codec"], 1);

    // Partial utterance + disconnect is discarded by the relay and ignored by the bridge.
    let mut phone2 = Phone::connect(port, "partial-phone").await;
    phone2
        .wait_state(Duration::from_secs(5), |s| s["type"] == "state")
        .await;
    let ack = phone2.send_intent(json!({"type": "voice_start"})).await;
    assert_eq!(ack["ok"], true);
    phone2
        .send_binary(sca1(1, CODEC_PCM16, &pcm16_chunk(800, 7)))
        .await;
    let _ = phone2.wait_ack("audio", Duration::from_secs(5)).await;
    drop(phone2); // disconnect without voice_stop
    let mut partial_seen = false;
    for _ in 0..80 {
        let st = interface_status(port).await;
        if st["audio"]["partial_discarded"].as_u64().unwrap_or(0) >= 1 {
            partial_seen = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(partial_seen, "relay must discard the partial utterance on disconnect");
    tokio::time::sleep(Duration::from_millis(250)).await;
    let state_now = phone
        .wait_state(Duration::from_secs(2), |s| {
            s["transcript"]
                .as_array()
                .map(|a| a.iter().filter(|t| t["role"] == "user").count() == user_count_before)
                .unwrap_or(false)
        })
        .await;
    assert!(state_now["proposals"].as_array().unwrap().len() <= 1);
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tts_mock_frames_reach_phone_and_speaking_ends() {
    let env = Env::new("tts");
    // Terse reply: "Done." = 5 chars -> 100 ms MockTts audio (1600 samples = 1 SCV1 chunk).
    let scenario = write_scenario(&env.dir.path.join("scenario-tts.json"), "", "Done.");
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    // Default --tts auto: MockTts is enabled in --speech mock mode without touching settings.
    let mut bridge = env.spawn_bridge(
        "run",
        &url,
        &["--mock-scenario", scenario.to_str().unwrap()],
    );
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;
    phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    let (speaking_state, frames) = phone.wait_state_tts_and_frames(Duration::from_secs(20)).await;
    assert_eq!(speaking_state["tts"]["speaking"], true);
    assert!(speaking_state["tts"]["seq"].as_u64().unwrap() >= 1);
    assert!(!frames.is_empty(), "MockTts frames must arrive at the phone");
    let decoded: Vec<_> = frames.iter().map(|f| decode_scv1(f)).collect();
    assert_eq!(decoded.len(), 1, "Done. is one 200 ms-bounded chunk");
    assert_eq!(decoded[0].codec, 0, "PCM16 codec");
    assert_eq!(decoded[0].sample_rate, 16000);
    assert_eq!(decoded[0].seq, 1);
    assert_eq!(decoded[0].payload.len(), 1600 * 2);
    assert!(decoded[0].payload.iter().any(|b| *b != 0), "MockTts produces non-silent PCM");

    // After the audio duration (+ margin) the bridge closes speaking and publishes state.
    let ended = phone
        .wait_state(Duration::from_secs(5), |s| {
            s["tts"]["speaking"] == false && s["tts"]["seq"].as_u64().unwrap_or(0) >= 2
        })
        .await;
    assert_eq!(ended["tts"]["speaking"], false);
    assert_eq!(ended["agent"]["status"], "proposing");
    let lines = audit_lines(&env.audit_path());
    let started = find_audit(&lines, "tts_started");
    assert_eq!(started.len(), 1);
    assert_eq!(started[0]["chunks"], 1);
    assert_eq!(started[0]["queued"], 1);
    let stopped = find_audit(&lines, "tts_stopped");
    assert!(stopped.iter().any(|s| s["reason"] == "completed"));
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tts_interrupt_stops_speaking_and_relay_tts() {
    let env = Env::new("interrupt");
    let scenario = write_scenario(
        &env.dir.path.join("scenario-long.json"),
        "",
        "This is a longer spoken reply used to verify that an interrupt from the phone stops speech immediately.",
    );
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge(
        "run",
        &url,
        &[
            "--mock-scenario",
            scenario.to_str().unwrap(),
            "--tts",
            "on",
        ],
    );
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;
    phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    let (speaking_state, frames) = phone.wait_state_tts_and_frames(Duration::from_secs(20)).await;
    assert_eq!(speaking_state["tts"]["speaking"], true);
    assert!(!frames.is_empty());
    let ack = phone.send_intent(json!({"type": "interrupt"})).await;
    assert_eq!(ack["ok"], true);
    let stopped = phone
        .wait_state(Duration::from_secs(5), |s| s["tts"]["speaking"] == false)
        .await;
    assert_eq!(stopped["tts"]["speaking"], false);
    assert_ne!(stopped["agent"]["status"], "speaking");
    // Relay TTS session is stopped as well.
    let mut relay_stopped = false;
    for _ in 0..80 {
        let st = interface_status(port).await;
        if st["tts"]["speaking"] == false {
            relay_stopped = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(relay_stopped, "relay TTS speaking must be false after interrupt");
    let lines = audit_lines(&env.audit_path());
    let stopped_events = find_audit(&lines, "tts_stopped");
    assert!(stopped_events.iter().any(|s| s["reason"] == "interrupt"));
    assert_eq!(find_audit(&lines, "interrupt").len(), 1);
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relay_down_restart_recovers_and_processes_new_event_seq() {
    let env = Env::new("relaydown");
    let mut relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge("run", &url, &["--tts", "off", "--json-events"]);
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;
    phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    let prop_state = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["proposals"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
        })
        .await;
    let proposal_id = prop_state["proposals"][0]["id"].as_str().unwrap().to_string();
    let plan_before = std::fs::read(&env.plan).unwrap();

    // Relay goes down: bridge must stay alive, typed error, no plan change.
    relay.kill();
    drop(phone);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(bridge.is_alive(), "bridge crashed when relay went down");
    assert_eq!(std::fs::read(&env.plan).unwrap(), plan_before, "no stale accept while relay down");

    // Restart relay on the same port (new empty state + event seq restarts at 1).
    let relay2 = restart_relay_on_port(&env.dir.path, "restart", port).await;
    let mut phone2 = Phone::connect(port, "fake-phone-2").await;
    let recovered = phone2
        .wait_state(Duration::from_secs(15), |s| {
            s["schema"] == "scarpa.phone/1"
                && s["plan"]["name"] == "ui0-curves-demo"
                && s["errors"]["error"].as_u64().unwrap_or(0) >= 1
        })
        .await;
    assert!(recovered["errors"]["error"].as_u64().unwrap() >= 1);
    assert!(recovered["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == proposal_id && p["state"] == "pending"));

    // New relay event seq 1 must be picked up after the restart (cursor reset).
    let ack = phone2
        .send_intent(json!({"type": "proposal_accept", "id": proposal_id}))
        .await;
    assert_eq!(ack["ok"], true);
    let accepted = phone2
        .wait_state(Duration::from_secs(20), |s| {
            s["proposals"]
                .as_array()
                .map(|a| a.iter().any(|p| p["state"] == "accepted"))
                .unwrap_or(false)
        })
        .await;
    assert_eq!(accepted["proposals"][0]["state"], "accepted");
    assert_ne!(std::fs::read(&env.plan).unwrap(), plan_before);
    let lines = audit_lines(&env.audit_path());
    // Depending on timing the bridge observes either a connection failure (relay_down)
    // or a silent relay state loss (relay_restarted) after the fast swap; both are typed.
    assert!(
        !find_audit(&lines, "relay_down").is_empty()
            || !find_audit(&lines, "relay_restarted").is_empty(),
        "relay outage/restart must be audited; lines: {lines:?}"
    );
    assert_eq!(find_audit(&lines, "proposal_accept").len(), 1);
    assert!(bridge.is_alive());
    drop(relay2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_model_real_speech_errors_typed_and_text_prompts_still_work() {
    let env = Env::new("missingmodel");
    // Settings select a model that is not installed; empty models dir; no transcribe binary.
    let settings = env.dir.path.join("settings-missing-model.json");
    std::fs::write(
        &settings,
        r#"{"schema":"scarpa.settings/1","speech":{"model_id":"definitely-missing-model","language":"auto","cleanup_style":"polished","vocabulary_note":""},"voice":{"enabled":false,"engine":"","voice_id":""}}"#,
    )
    .unwrap();
    let models_dir = env.dir.path.join("empty-models");
    std::fs::create_dir_all(&models_dir).unwrap();
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge(
        "run",
        &url,
        &[
            "--speech",
            "real",
            "--settings",
            settings.to_str().unwrap(),
            "--models-dir",
            models_dir.to_str().unwrap(),
            "--tts",
            "off",
        ],
    );
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;
    let payload = pcm16_chunk(1600, 500);
    send_ptt_pcm16(&mut phone, &payload, CODEC_PCM16).await;
    let failed = phone
        .wait_state(Duration::from_secs(12), |s| {
            s["errors"]["error"].as_u64().unwrap_or(0) >= 1
                && s["transcript"]
                    .as_array()
                    .map(|a| {
                        a.iter().any(|t| {
                            t["role"] == "system"
                                && t["text"]
                                    .as_str()
                                    .unwrap_or("")
                                    .contains("Speech recognition failed")
                        })
                    })
                    .unwrap_or(false)
        })
        .await;
    assert!(failed["transcript"].as_array().unwrap().iter().all(|t| !(t["role"] == "user"
        && t["text"]
            .as_str()
            .unwrap_or("")
            .to_lowercase()
            .contains("mock transcript"))));
    assert!(failed["proposals"].as_array().unwrap().is_empty());
    assert!(bridge.is_alive());
    let lines = audit_lines(&env.audit_path());
    let errors = find_audit(&lines, "asr_error");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["error"]["code"], "SpeechUnavailable");
    assert!(errors[0]["error"]["message"]
        .as_str()
        .unwrap()
        .contains("definitely-missing-model"));

    // Text prompts still work even though real ASR is unavailable.
    phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    let ok_state = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["proposals"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
        })
        .await;
    assert!(ok_state["transcript"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["role"] == "user" && t["text"] == "Draw a line"));
    assert_eq!(ok_state["proposals"][0]["state"], "pending");
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn corrupt_settings_falls_back_with_warning_and_once_exits_cleanly() {
    let env = Env::new("corruptsettings");
    let settings = env.dir.path.join("settings-corrupt.json");
    std::fs::write(&settings, "{ this is not valid json").unwrap();
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    // Phone connects first, then `once` publishes the initial state and exits 0.
    let mut phone = Phone::connect(port, "fake-phone").await;
    let out = std::process::Command::new(bridge_exe())
        .arg("once")
        .arg("--plan")
        .arg(&env.plan)
        .arg("--agent")
        .arg("drafter")
        .arg("--relay-url")
        .arg(&url)
        .arg("--relay-token")
        .arg(TEST_TOKEN)
        .arg("--provider")
        .arg("mock")
        .arg("--mock-scenario")
        .arg(&env.scenario)
        .arg("--speech")
        .arg("mock")
        .arg("--settings")
        .arg(&settings)
        .arg("--workspace")
        .arg(&env.ws)
        .arg("--tts")
        .arg("off")
        .env("SCARPA_LOOP_EXE", loop_exe())
        .output()
        .expect("run scarpa-bridge once");
    assert!(
        out.status.success(),
        "once should exit 0 with corrupt settings; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let state = phone
        .wait_state(Duration::from_secs(8), |s| {
            s["schema"] == "scarpa.phone/1" && s["errors"]["warn"].as_u64().unwrap_or(0) >= 1
        })
        .await;
    assert_eq!(state["errors"]["warn"], 1);
    assert_eq!(state["plan"]["name"], "ui0-curves-demo");
    let lines = audit_lines(&env.audit_path());
    let warnings = find_audit(&lines, "settings_warning");
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["status"], "corrupt");
    assert!(warnings[0]["message"].as_str().unwrap().contains("corrupt"));
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stale_state_seq_409_retries_by_adopting_relay_seq() {
    let env = Env::new("seq409");
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    // Another desktop already published state seq 5 to this relay.
    let client = scarpa_bridge::relay::RelayClient::new(&url, Some(TEST_TOKEN)).unwrap();
    let other_agent = scarpa_bridge::state::AgentState {
        id: "other".into(),
        name: "Other".into(),
        status: scarpa_bridge::state::AgentStatus::Idle,
    };
    let other_state = scarpa_bridge::relay::empty_phone_state(5, &other_agent);
    match client.publish_state(&other_state).unwrap() {
        scarpa_bridge::relay::PublishResult::Accepted(out) => assert_eq!(out.seq, 5),
        other => panic!("external state publish failed: {other:?}"),
    }
    let mut phone = Phone::connect(port, "fake-phone").await;
    let mut bridge = env.spawn_bridge("run", &url, &["--tts", "off", "--json-events"]);
    let state = phone
        .wait_state(Duration::from_secs(10), |s| {
            s["schema"] == "scarpa.phone/1" && s["plan"]["name"] == "ui0-curves-demo"
        })
        .await;
    assert!(
        state["seq"].as_u64().unwrap() >= 6,
        "bridge must adopt last_state_seq + 1 after 409, got {}",
        state["seq"]
    );
    assert_eq!(state["agent"]["id"], "drafter");
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_transcribe_binary_is_typed_and_text_prompts_work() {
    let env = Env::new("missingbin");
    // A valid installed model manifest, but no transcribe.cpp binary configured.
    let models = env.dir.path.join("models");
    std::fs::create_dir_all(&models).unwrap();
    std::fs::write(models.join("fake.gguf"), b"dummy").unwrap();
    std::fs::write(
        models.join("installed.json"),
        r#"{
  "schema": "scarpa.models/1",
  "active": "fake-model",
  "models": {
    "fake-model": {
      "id": "fake-model",
      "file": "fake.gguf",
      "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
      "size_bytes": 5,
      "installed_at": "2027-01-01T00:00:00Z",
      "engine": "transcribe.cpp",
      "name": "Fake model",
      "source_url": ""
    }
  }
}"#,
    )
    .unwrap();
    let settings = env.dir.path.join("settings-bin.json");
    std::fs::write(
        &settings,
        r#"{"schema":"scarpa.settings/1","speech":{"model_id":"fake-model","language":"en","cleanup_style":"polished","vocabulary_note":"soffit, mullion"},"voice":{"enabled":false,"engine":"","voice_id":""}}"#,
    )
    .unwrap();
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge(
        "run",
        &url,
        &[
            "--speech",
            "real",
            "--settings",
            settings.to_str().unwrap(),
            "--models-dir",
            models.to_str().unwrap(),
            "--tts",
            "off",
        ],
    );
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;
    send_ptt_pcm16(&mut phone, &pcm16_chunk(1600, 500), CODEC_PCM16).await;
    let failed = phone
        .wait_state(Duration::from_secs(12), |s| {
            s["errors"]["error"].as_u64().unwrap_or(0) >= 1
                && s["transcript"]
                    .as_array()
                    .map(|a| {
                        a.iter().any(|t| {
                            t["role"] == "system"
                                && t["text"].as_str().unwrap_or("").contains("Speech recognition failed")
                        })
                    })
                    .unwrap_or(false)
        })
        .await;
    assert!(failed["proposals"].as_array().unwrap().is_empty());
    let lines = audit_lines(&env.audit_path());
    let errors = find_audit(&lines, "asr_error");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["error"]["code"], "SpeechUnavailable");
    assert!(errors[0]["error"]["message"]
        .as_str()
        .unwrap()
        .contains("transcribe.cpp binary not configured"));

    phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    let ok_state = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["proposals"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
        })
        .await;
    assert_eq!(ok_state["proposals"][0]["state"], "pending");
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tts_failure_is_typed_error_and_transcript_still_shown() {
    let env = Env::new("ttsfail");
    // Reply that becomes empty after TTS preparation (only a fenced code block).
    let scenario = write_scenario(
        &env.dir.path.join("scenario-code.json"),
        "",
        "```\ncode only\n```",
    );
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge(
        "run",
        &url,
        &["--mock-scenario", scenario.to_str().unwrap()],
    );
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;
    phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    let failed = phone
        .wait_state(Duration::from_secs(20), |s| {
            s["errors"]["error"].as_u64().unwrap_or(0) >= 1
                && s["proposals"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
                && s["transcript"]
                    .as_array()
                    .map(|a| {
                        a.iter().any(|t| {
                            t["role"] == "agent"
                                && t["text"].as_str().unwrap_or("").contains("code only")
                        })
                    })
                    .unwrap_or(false)
        })
        .await;
    assert_eq!(failed["tts"]["speaking"], false);
    assert_eq!(failed["proposals"][0]["state"], "pending");
    let lines = audit_lines(&env.audit_path());
    let tts_errors = find_audit(&lines, "tts_error");
    assert_eq!(tts_errors.len(), 1);
    assert_eq!(tts_errors[0]["stage"], "synthesis");
    assert_eq!(tts_errors[0]["error"]["code"], "TtsFailed");
    assert!(find_audit(&lines, "tts_started").is_empty());
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn audit_transcripts_flag_includes_prompt_reply_without_audio() {
    let env = Env::new("audittext");
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut bridge = env.spawn_bridge("run", &url, &["--tts", "off", "--audit-transcripts"]);
    let mut phone = Phone::connect(port, "fake-phone").await;
    phone
        .wait_state(Duration::from_secs(8), |s| s["schema"] == "scarpa.phone/1")
        .await;
    phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    phone
        .wait_state(Duration::from_secs(20), |s| {
            s["proposals"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
        })
        .await;
    let lines = audit_lines(&env.audit_path());
    let intents = find_audit(&lines, "intent");
    assert!(intents.iter().any(|i| i["kind"] == "prompt" && i["text"] == "Draw a line"));
    let turns = find_audit(&lines, "agent_turn");
    assert!(turns
        .iter()
        .any(|t| t["reply"].as_str().unwrap_or("").contains("Queued a pending line proposal")));
    let started = find_audit(&lines, "agent_turn_started");
    assert!(started.iter().any(|t| t["prompt"] == "Draw a line"));
    assert!(bridge.is_alive());
    drop(relay);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn once_processes_queued_prompt_and_ptt_before_start() {
    let env = Env::new("oncework");
    let relay = start_relay(&env.dir.path, "main").await;
    let port = relay.port;
    let url = format!("http://127.0.0.1:{port}");
    let mut phone = Phone::connect(port, "fake-phone").await;
    // Queue a text prompt and a PCM16 PTT utterance before the bridge process starts.
    let ack = phone
        .send_intent(json!({"type": "prompt", "text": "Draw a line"}))
        .await;
    assert_eq!(ack["ok"], true);
    send_ptt_pcm16(&mut phone, &pcm16_chunk(1600, 500), CODEC_PCM16).await;

    let mut bridge = env.spawn_bridge("once", &url, &["--tts", "off"]);
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        match bridge.child.try_wait().expect("try_wait bridge") {
            Some(st) => break st,
            None => {
                assert!(
                    Instant::now() < deadline,
                    "once did not exit; stderr: {}",
                    std::fs::read_to_string(env.dir.path.join("bridge-stderr.log")).unwrap_or_default()
                );
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        }
    };
    assert!(
        status.success(),
        "once should exit 0; stderr: {}",
        std::fs::read_to_string(env.dir.path.join("bridge-stderr.log")).unwrap_or_default()
    );
    let state = phone
        .wait_state(Duration::from_secs(8), |s| {
            s["proposals"].as_array().map(|a| a.len() >= 2).unwrap_or(false)
        })
        .await;
    let transcript = state["transcript"].as_array().unwrap();
    assert!(transcript
        .iter()
        .any(|t| t["role"] == "user" && t["text"] == "Draw a line"));
    assert!(transcript.iter().any(|t| t["role"] == "user"
        && t["text"].as_str().unwrap_or("") == "Mock transcript (100 ms)."));
    assert_eq!(
        transcript.iter().filter(|t| t["role"] == "agent").count(),
        2,
        "both the prompt turn and the PTT turn should produce an assistant reply"
    );
    assert_eq!(
        state["proposals"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["state"] == "pending")
            .count(),
        2
    );
    drop(relay);
}
