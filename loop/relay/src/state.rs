//! Shared relay state: configuration, pairing auth, device registry, frame ring, bounded
//! event log and shutdown/revocation signals.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::{broadcast, watch};

use crate::error::RelayError;
use crate::files::OutDir;
use crate::net::{advertised_host, loopback_host};
use crate::protocol::{
    DEFAULT_FPS, DEFAULT_MAX_DEVICES, DEFAULT_MAX_WIDTH, DEFAULT_PORT, DEFAULT_RING_FRAMES,
    DEFAULT_RING_MAX_BYTES, MAX_DEVICES_LIMIT, MAX_FPS, MAX_FRAME_BYTES, MAX_FRAME_SIDE,
    MAX_AUDIO_BYTES, PROTOCOL_VERSION,
};
use crate::registry::{now_unix_ms, DeviceRegistry, DeviceStatus};
use crate::ring::{FrameRing, StoredFrame};
use crate::token::{
    pairing_url, validate_custom_token, CodeLimiter, SessionAuth, DEFAULT_TOKEN_TTL_SECS,
};

/// Maximum events kept in memory for `/api/status` and the CLI log.
pub const MAX_EVENT_LOG: usize = 200;
pub const STATUS_EVENT_TAIL: usize = 100;
/// Ring capacity in bytes when none is configured (64 MiB) and frame count default (8).
pub const MIN_MAX_WIDTH: u32 = 64;
pub const MAX_MAX_WIDTH: u32 = MAX_FRAME_SIDE as u32;
pub const MIN_RING_FRAMES: usize = 1;
pub const MAX_RING_FRAMES: usize = 64;
pub const MIN_RING_MAX_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenSpec {
    Auto,
    Fixed(String),
}

impl TokenSpec {
    pub fn parse(s: &str) -> Result<Self, RelayError> {
        if s == "auto" {
            Ok(TokenSpec::Auto)
        } else {
            validate_custom_token(s)?;
            Ok(TokenSpec::Fixed(s.to_string()))
        }
    }
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub bind: IpAddr,
    pub port: u16,
    pub out: Option<PathBuf>,
    pub fps: u32,
    pub max_width: u32,
    pub token: TokenSpec,
    pub no_tls: bool,
    pub once: bool,
    pub max_devices: usize,
    pub token_ttl: Duration,
    pub ring_frames: usize,
    pub ring_max_bytes: usize,
    /// Hard accepted-frame rate cap (default 30; library/tests may lower it).
    pub fps_cap: u32,
    /// Explicit opt-in for plaintext `--no-tls` on a non-loopback bind (dev only;
    /// default false: `--no-tls` must bind a loopback address).
    pub allow_insecure_lan: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED),
            port: DEFAULT_PORT,
            out: None,
            fps: DEFAULT_FPS,
            max_width: DEFAULT_MAX_WIDTH,
            token: TokenSpec::Auto,
            no_tls: false,
            once: false,
            max_devices: DEFAULT_MAX_DEVICES,
            token_ttl: Duration::from_secs(DEFAULT_TOKEN_TTL_SECS),
            ring_frames: DEFAULT_RING_FRAMES,
            ring_max_bytes: DEFAULT_RING_MAX_BYTES,
            fps_cap: MAX_FPS,
            allow_insecure_lan: false,
        }
    }
}

impl ServerConfig {
    pub fn validate(&self) -> Result<(), RelayError> {
        if !(1..=MAX_FPS).contains(&self.fps) {
            return Err(RelayError::usage(format!(
                "--fps must be 1..={MAX_FPS}, got {}",
                self.fps
            )));
        }
        if !(1..=MAX_FPS).contains(&self.fps_cap) {
            return Err(RelayError::usage(format!(
                "fps_cap must be 1..={MAX_FPS}, got {}",
                self.fps_cap
            )));
        }
        if !(MIN_MAX_WIDTH..=MAX_MAX_WIDTH).contains(&self.max_width) {
            return Err(RelayError::usage(format!(
                "--max-width must be {MIN_MAX_WIDTH}..={MAX_MAX_WIDTH}, got {}",
                self.max_width
            )));
        }
        if !(1..=MAX_DEVICES_LIMIT).contains(&self.max_devices) {
            return Err(RelayError::usage(format!(
                "--max-devices must be 1..={MAX_DEVICES_LIMIT}, got {}",
                self.max_devices
            )));
        }
        if !(MIN_RING_FRAMES..=MAX_RING_FRAMES).contains(&self.ring_frames) {
            return Err(RelayError::usage(format!(
                "ring_frames must be {MIN_RING_FRAMES}..={MAX_RING_FRAMES}, got {}",
                self.ring_frames
            )));
        }
        if self.ring_max_bytes < MIN_RING_MAX_BYTES {
            return Err(RelayError::usage(format!(
                "ring_max_bytes must be at least {MIN_RING_MAX_BYTES}, got {}",
                self.ring_max_bytes
            )));
        }
        if self.token_ttl.is_zero() {
            return Err(RelayError::usage("--token-ttl must be at least 1 second"));
        }
        if let TokenSpec::Fixed(t) = &self.token {
            validate_custom_token(t)?;
        }
        if self.no_tls && !self.bind.is_loopback() && !self.allow_insecure_lan {
            return Err(RelayError::usage(format!(
                "--no-tls is dev/localhost only: bind a loopback address (127.0.0.1 or ::1) or pass --allow-insecure-lan to accept plaintext on the LAN (bind {})",
                self.bind
            )));
        }
        Ok(())
    }

    pub fn scheme(&self) -> &'static str {
        if self.no_tls {
            "http"
        } else {
            "https"
        }
    }
}

/// Why a connected device's WebSocket is being closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    None,
    TokenRevoked,
    DeviceRevoked,
    ServerShutdown,
}

impl StopReason {
    pub fn code(self) -> &'static str {
        match self {
            StopReason::None => "closed",
            StopReason::TokenRevoked => "token_revoked",
            StopReason::DeviceRevoked => "device_revoked",
            StopReason::ServerShutdown => "server_shutdown",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            StopReason::None => "connection closed",
            StopReason::TokenRevoked => "session token revoked by the desktop",
            StopReason::DeviceRevoked => "device disconnected by the desktop",
            StopReason::ServerShutdown => "relay server shutting down",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct EventEntry {
    pub at_ms: u64,
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GlobalStats {
    pub frames_decoded: u64,
    pub frames_received: u64,
    pub frames_accepted: u64,
    pub frames_dropped: u64,
    pub frames_rejected: u64,
    pub frame_bytes_accepted: u64,
    pub audio_chunks: u64,
    pub audio_bytes: u64,
    pub audio_rejected: u64,
    pub snapshots_saved: u64,
    pub snapshot_write_errors: u64,
}

#[derive(Debug, Clone)]
pub struct BoundInfo {
    pub bind: IpAddr,
    pub port: u16,
    pub tls: bool,
    pub lan_ip: Option<Ipv4Addr>,
    pub fingerprint_hex: Option<String>,
}

#[derive(Clone)]
pub struct RelayState {
    pub(crate) inner: Arc<Inner>,
}

impl std::fmt::Debug for RelayState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RelayState")
            .field("bind", &self.inner.config.bind)
            .field("port", &self.inner.config.port)
            .finish()
    }
}

pub struct Inner {
    pub config: ServerConfig,
    pub auth: Mutex<SessionAuth>,
    pub registry: Mutex<DeviceRegistry>,
    pub ring: Mutex<FrameRing>,
    pub stats: Mutex<GlobalStats>,
    pub events: Mutex<Vec<EventEntry>>,
    pub event_tx: broadcast::Sender<EventEntry>,
    pub out: Option<OutDir>,
    pub fps_min_interval: Duration,
    pub cancel_tx: Mutex<HashMap<String, watch::Sender<StopReason>>>,
    pub shutdown_tx: watch::Sender<bool>,
    pub bound: Mutex<Option<BoundInfo>>,
    pub next_ingest_seq: AtomicU64,
    /// Per-source pairing-code attempt buckets (per-IP lockout, not global).
    pub code_limiter: Mutex<CodeLimiter>,
    /// scarpa.phone/1 bridge: latest state, intent queue, proposal decisions, TTS counters.
    pub interface: Mutex<crate::interface::InterfaceBridge>,
    /// Latest state broadcast (serialized `{type:"state", ...}` + proposal updates),
    /// coalescing for phones; never dropped by TTS backpressure.
    pub interface_state_tx: watch::Sender<Option<Arc<crate::interface::StateBroadcast>>>,
    /// Per-interface-device TTS audio sinks (bounded channel + byte accounting).
    pub interface_tx: Mutex<HashMap<String, crate::interface::InterfaceSink>>,
    /// Reliable TTS stop signal (epoch + reason), a coalescing watch so stop/interrupt
    /// is never dropped when a phone's audio queue is full.
    pub tts_stop_tx: watch::Sender<Option<crate::interface::TtsStopSignal>>,
    /// Lock-protected queued (unsent) TTS byte accounting across all interface phones
    /// (aggregate total + per-sink queued bytes). Lock order: interface_tx -> tts_budget.
    pub tts_budget: Mutex<crate::interface::TtsBudget>,
}

impl RelayState {
    pub fn new(
        config: ServerConfig,
        auth: SessionAuth,
        out: Option<OutDir>,
    ) -> Result<Self, RelayError> {
        let fps_cap = config.fps_cap.max(1);
        let fps_min_interval = Duration::from_nanos(1_000_000_000 / fps_cap as u64);
        let registry = DeviceRegistry::new(config.max_devices);
        let ring = FrameRing::new(config.ring_frames, config.ring_max_bytes);
        let (event_tx, _) = broadcast::channel(256);
        let (shutdown_tx, _) = watch::channel(false);
        let (interface_state_tx, _) = watch::channel(None);
        let (tts_stop_tx, _) = watch::channel(None);
        Ok(Self {
            inner: Arc::new(Inner {
                config,
                auth: Mutex::new(auth),
                registry: Mutex::new(registry),
                ring: Mutex::new(ring),
                stats: Mutex::new(GlobalStats::default()),
                events: Mutex::new(Vec::new()),
                event_tx,
                out,
                fps_min_interval,
                cancel_tx: Mutex::new(HashMap::new()),
                shutdown_tx,
                bound: Mutex::new(None),
                next_ingest_seq: AtomicU64::new(1),
                code_limiter: Mutex::new(CodeLimiter::new()),
                interface: Mutex::new(crate::interface::InterfaceBridge::new()),
                interface_state_tx,
                interface_tx: Mutex::new(HashMap::new()),
                tts_stop_tx,
                tts_budget: Mutex::new(crate::interface::TtsBudget::new()),
            }),
        })
    }

    pub fn config(&self) -> &ServerConfig {
        &self.inner.config
    }

    pub fn set_bound(&self, info: BoundInfo) {
        if let Ok(mut b) = self.inner.bound.lock() {
            *b = Some(info);
        }
    }

    pub fn bound(&self) -> Option<BoundInfo> {
        self.inner.bound.lock().ok().and_then(|b| b.clone())
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<EventEntry> {
        self.inner.event_tx.subscribe()
    }

    /// Append to the bounded event log and notify live subscribers.
    pub fn emit(&self, kind: &str, message: impl Into<String>) {
        let entry = EventEntry {
            at_ms: now_unix_ms(),
            kind: kind.to_string(),
            message: message.into(),
        };
        if let Ok(mut log) = self.inner.events.lock() {
            if log.len() >= MAX_EVENT_LOG {
                let excess = log.len() + 1 - MAX_EVENT_LOG;
                log.drain(0..excess);
            }
            log.push(entry.clone());
        }
        let _ = self.inner.event_tx.send(entry);
    }

    // ---- pairing / auth ----

    pub fn validate_token(&self, token: &str) -> Result<(), RelayError> {
        let auth = self.inner.auth.lock().map_err(lock_err)?;
        auth.validate_token(token, Instant::now())
    }

    /// Redeem the single-use pairing code for the token, rate-limited per source IP.
    /// One source's lockout never blocks other sources; a successful redemption
    /// consumes the code. Lock order: auth then code_limiter.
    pub fn exchange_code_from(&self, source: IpAddr, code: &str) -> Result<String, RelayError> {
        let now = Instant::now();
        let mut auth = self.inner.auth.lock().map_err(lock_err)?;
        let mut limiter = self.inner.code_limiter.lock().map_err(lock_err)?;
        limiter.check(source, now)?;
        match auth.redeem_code(code, now) {
            Ok(token) => {
                limiter.record_success(source);
                Ok(token)
            }
            Err(RelayError::InvalidCode) => Err(limiter.record_failure(source, now)),
            Err(e) => Err(e),
        }
    }

    /// Rotate the session token + pairing code (old token stops working for new joins;
    /// already-connected devices keep streaming). Returns the new token.
    pub fn rotate_token(&self) -> Result<String, RelayError> {
        let mut auth = self.inner.auth.lock().map_err(lock_err)?;
        let token = auth.rotate(Instant::now())?;
        drop(auth);
        self.emit(
            "token_rotated",
            "pairing token and code rotated; previous token rejected for new joins",
        );
        Ok(token)
    }

    /// Revoke the session token and ask every connected device to close. Returns the
    /// connected device ids that were signalled.
    pub fn revoke_token(&self) -> Result<Vec<String>, RelayError> {
        {
            let mut auth = self.inner.auth.lock().map_err(lock_err)?;
            auth.revoke();
        }
        let ids: Vec<String> = self
            .inner
            .registry
            .lock()
            .map_err(lock_err)?
            .devices()
            .iter()
            .filter(|d| d.connected)
            .map(|d| d.id.clone())
            .collect();
        self.emit(
            "token_revoked",
            format!(
                "session token revoked; {} connected device(s) signalled to close",
                ids.len()
            ),
        );
        self.signal_all(StopReason::TokenRevoked);
        Ok(ids)
    }

    /// Disconnect one registered device; the session token stays valid. Returns whether
    /// the device was connected (and therefore signalled).
    pub fn revoke_device(&self, device_id: &str) -> Result<bool, RelayError> {
        let connected = {
            let reg = self.inner.registry.lock().map_err(lock_err)?;
            match reg.get(device_id) {
                None => return Err(RelayError::UnknownDevice(device_id.to_string())),
                Some(d) => d.connected,
            }
        };
        if !connected {
            return Ok(false);
        }
        let sender = self
            .inner
            .cancel_tx
            .lock()
            .map_err(lock_err)?
            .get(device_id)
            .cloned();
        if let Some(tx) = sender {
            let _ = tx.send(StopReason::DeviceRevoked);
        }
        self.emit(
            "device_revoked",
            format!("device {device_id} disconnected by the desktop"),
        );
        Ok(true)
    }

    fn signal_all(&self, reason: StopReason) {
        let senders: Vec<watch::Sender<StopReason>> = match self.inner.cancel_tx.lock() {
            Ok(map) => map.values().cloned().collect(),
            Err(_) => Vec::new(),
        };
        for tx in senders {
            let _ = tx.send(reason);
        }
    }

    pub fn request_shutdown(&self) {
        let _ = self.inner.shutdown_tx.send(true);
        self.signal_all(StopReason::ServerShutdown);
    }

    pub fn subscribe_shutdown(&self) -> watch::Receiver<bool> {
        self.inner.shutdown_tx.subscribe()
    }

    /// True once shutdown has been requested.
    pub fn is_shutdown(&self) -> bool {
        *self.inner.shutdown_tx.borrow()
    }

    /// Allocate a server-wide ingest sequence (starts at 1).
    pub fn next_ingest_seq(&self) -> u64 {
        self.inner.next_ingest_seq.fetch_add(1, Ordering::SeqCst)
    }

    pub fn out_dir(&self) -> Option<&OutDir> {
        self.inner.out.as_ref()
    }

    pub fn fps_min_interval(&self) -> Duration {
        self.inner.fps_min_interval
    }

    pub fn registry_lock(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, DeviceRegistry>, RelayError> {
        self.inner.registry.lock().map_err(lock_err)
    }

    pub fn ring_lock(&self) -> Result<std::sync::MutexGuard<'_, FrameRing>, RelayError> {
        self.inner.ring.lock().map_err(lock_err)
    }

    pub fn stats_lock(&self) -> Result<std::sync::MutexGuard<'_, GlobalStats>, RelayError> {
        self.inner.stats.lock().map_err(lock_err)
    }

    pub fn cancel_lock(
        &self,
    ) -> Result<
        std::sync::MutexGuard<'_, HashMap<String, watch::Sender<StopReason>>>,
        RelayError,
    > {
        self.inner.cancel_tx.lock().map_err(lock_err)
    }

    pub fn connected_count(&self) -> usize {
        self.inner
            .registry
            .lock()
            .map(|r| r.connected_count())
            .unwrap_or(0)
    }

    /// Number of connected devices currently streaming camera frames or audio.
    pub fn sensing_count(&self) -> usize {
        let now = Instant::now();
        self.inner
            .registry
            .lock()
            .map(|r| r.devices().iter().filter(|d| d.streaming_at(now)).count())
            .unwrap_or(0)
    }

    /// Push an accepted frame into the ring and bump global stats. Returns the ring outcome.
    pub fn store_frame(&self, frame: StoredFrame) -> crate::ring::PushOutcome {
        let payload_len = frame.payload.len() as u64;
        let outcome = match self.inner.ring.lock() {
            Ok(mut ring) => ring.push(frame),
            Err(_) => crate::ring::PushOutcome {
                stored: false,
                evicted: 0,
            },
        };
        if let Ok(mut stats) = self.inner.stats.lock() {
            stats.frames_accepted += 1;
            stats.frame_bytes_accepted += payload_len;
        }
        outcome
    }

    // ---- URLs ----

    pub fn local_url(&self, token: &str) -> String {
        let scheme = self.inner.config.scheme();
        let (bind, port) = self.bound_host_port();
        let host = if bind.is_unspecified() {
            loopback_host(bind).to_string()
        } else {
            bind.to_string()
        };
        pairing_url(scheme, &host, port, token)
    }

    pub fn lan_url(&self, token: &str) -> Option<String> {
        let scheme = self.inner.config.scheme();
        let bound = self.bound()?;
        if bound.bind.is_loopback() {
            return None;
        }
        if bound.bind.is_unspecified() && bound.lan_ip.is_none() {
            return None;
        }
        let host = advertised_host(bound.bind, bound.lan_ip);
        let host = if host == "127.0.0.1" || host == "::1" {
            return None;
        } else {
            host
        };
        Some(pairing_url(scheme, &host, bound.port, token))
    }

    pub fn local_base_url(&self) -> String {
        let scheme = self.inner.config.scheme();
        let (bind, port) = self.bound_host_port();
        let host = if bind.is_unspecified() {
            loopback_host(bind).to_string()
        } else {
            bind.to_string()
        };
        let host = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host
        };
        format!("{scheme}://{host}:{port}")
    }

    fn bound_host_port(&self) -> (IpAddr, u16) {
        match self.bound() {
            Some(b) => (b.bind, b.port),
            None => (self.inner.config.bind, self.inner.config.port),
        }
    }

    // ---- status ----

    pub fn build_status(&self, include_secrets: bool) -> StatusReport {
        let now = Instant::now();
        let now_ms = now_unix_ms();
        let scheme = self.inner.config.scheme();

        let (pairing, secrets_token, secrets_code) = match self.inner.auth.lock() {
            Ok(auth) => {
                // Lock order auth -> code_limiter (same as exchange_code_from).
                let locked = self
                    .inner
                    .code_limiter
                    .lock()
                    .map(|l| l.any_locked(now))
                    .unwrap_or(false);
                let info = PairingInfo {
                    token: if include_secrets {
                        Some(auth.token().to_string())
                    } else {
                        None
                    },
                    code: if include_secrets {
                        Some(auth.code().to_string())
                    } else {
                        None
                    },
                    ttl_ms: auth.ttl().as_millis() as u64,
                    expires_in_ms: auth.expires_at().saturating_duration_since(now).as_millis() as u64,
                    revoked: auth.is_revoked(),
                    generation: auth.generation(),
                    code_locked: locked,
                    code_used: auth.code_used(),
                };
                let token = if include_secrets {
                    Some(auth.token().to_string())
                } else {
                    None
                };
                let code = if include_secrets {
                    Some(auth.code().to_string())
                } else {
                    None
                };
                (info, token, code)
            }
            Err(_) => (PairingInfo::empty(), None, None),
        };

        let devices: Vec<DeviceStatus> = match self.inner.registry.lock() {
            Ok(reg) => reg.statuses(now, now_ms),
            Err(_) => Vec::new(),
        };
        let connected_devices = devices.iter().filter(|d| d.connected).count();
        let sensing_devices = devices.iter().filter(|d| d.streaming).count();
        let sensing = sensing_devices > 0;

        let (frames, latest) = match self.inner.ring.lock() {
            Ok(ring) => {
                let rs = ring.stats();
                let latest = ring.latest().map(|f| LatestFrameInfo {
                    ingest_seq: f.ingest_seq,
                    device_id: f.device_id.clone(),
                    seq: f.seq,
                    timestamp_us: f.timestamp_us,
                    received_at_ms: f.received_at_ms,
                    width: f.width,
                    height: f.height,
                    format: f.format.name().to_string(),
                    payload_len: f.payload.len() as u64,
                    saved_path: f.saved_path.clone(),
                });
                (rs, latest)
            }
            Err(_) => (crate::ring::RingStats { count: 0, capacity: 0, bytes: 0, max_bytes: 0, pushed: 0, evicted: 0, refused: 0 }, None),
            };
        let stats = self.inner.stats.lock().map(|s| *s).unwrap_or_default();
        let events: Vec<EventEntry> = match self.inner.events.lock() {
            Ok(log) => {
                let start = log.len().saturating_sub(STATUS_EVENT_TAIL);
                log[start..].to_vec()
            }
            Err(_) => Vec::new(),
        };
        let (urls, _) = if include_secrets {
            let local = secrets_token.as_deref().map(|t| self.local_url(t));
            let lan = secrets_token.as_deref().and_then(|t| self.lan_url(t));
            (UrlInfo { local, lan }, ())
        } else {
            (UrlInfo { local: None, lan: None }, ())
        };
        let _ = secrets_code;

        StatusReport {
            schema: "scarpa.relay/1",
            service: "scarpa-relay",
            version: env!("CARGO_PKG_VERSION"),
            tls: !self.inner.config.no_tls,
            bind: self.inner.config.bind.to_string(),
            port: self.bound().map(|b| b.port).unwrap_or(self.inner.config.port),
            urls,
            sensing,
            sensing_devices,
            connected_devices,
            devices,
            frames: FramesInfo {
                total_received: stats.frames_decoded,
                total_accepted: stats.frames_accepted,
                total_dropped: stats.frames_dropped,
                total_rejected: stats.frames_rejected,
                total_bytes_accepted: stats.frame_bytes_accepted,
                audio_chunks: stats.audio_chunks,
                audio_bytes: stats.audio_bytes,
                audio_rejected: stats.audio_rejected,
                snapshots_saved: stats.snapshots_saved,
                snapshot_write_errors: stats.snapshot_write_errors,
                ring_count: frames.count,
                ring_capacity: frames.capacity,
                ring_bytes: frames.bytes,
                ring_max_bytes: frames.max_bytes,
                ring_pushed: frames.pushed,
                ring_evicted: frames.evicted,
                ring_refused: frames.refused,
                latest,
            },
            config: ConfigInfo {
                protocol: PROTOCOL_VERSION,
                fps: self.inner.config.fps,
                fps_cap: self.inner.config.fps_cap,
                max_width: self.inner.config.max_width,
                max_side: MAX_FRAME_SIDE,
                max_frame_bytes: MAX_FRAME_BYTES as u64,
                max_audio_bytes: MAX_AUDIO_BYTES as u64,
                max_devices: self.inner.config.max_devices,
                ring_frames: self.inner.config.ring_frames,
                ring_max_bytes: self.inner.config.ring_max_bytes,
                once: self.inner.config.once,
                scheme: scheme.to_string(),
            },
            pairing,
            events,
            generated_at_ms: now_ms,
        }
    }
}

fn lock_err<T>(_: T) -> RelayError {
    RelayError::Io {
        context: "relay-state".to_string(),
        reason: "internal lock poisoned".to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct UrlInfo {
    pub local: Option<String>,
    pub lan: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PairingInfo {
    pub token: Option<String>,
    pub code: Option<String>,
    pub ttl_ms: u64,
    pub expires_in_ms: u64,
    pub revoked: bool,
    pub generation: u64,
    pub code_locked: bool,
    pub code_used: bool,
}

impl PairingInfo {
    fn empty() -> Self {
        Self {
            token: None,
            code: None,
            ttl_ms: 0,
            expires_in_ms: 0,
            revoked: false,
            generation: 0,
            code_locked: false,
            code_used: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LatestFrameInfo {
    pub ingest_seq: u64,
    pub device_id: String,
    pub seq: u32,
    pub timestamp_us: u64,
    pub received_at_ms: u64,
    pub width: u16,
    pub height: u16,
    pub format: String,
    pub payload_len: u64,
    pub saved_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FramesInfo {
    pub total_received: u64,
    pub total_accepted: u64,
    pub total_dropped: u64,
    pub total_rejected: u64,
    pub total_bytes_accepted: u64,
    pub audio_chunks: u64,
    pub audio_bytes: u64,
    pub audio_rejected: u64,
    pub snapshots_saved: u64,
    pub snapshot_write_errors: u64,
    pub ring_count: usize,
    pub ring_capacity: usize,
    pub ring_bytes: usize,
    pub ring_max_bytes: usize,
    pub ring_pushed: u64,
    pub ring_evicted: u64,
    pub ring_refused: u64,
    pub latest: Option<LatestFrameInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConfigInfo {
    pub protocol: u32,
    pub fps: u32,
    pub fps_cap: u32,
    pub max_width: u32,
    pub max_side: u16,
    pub max_frame_bytes: u64,
    pub max_audio_bytes: u64,
    pub max_devices: usize,
    pub ring_frames: usize,
    pub ring_max_bytes: usize,
    pub once: bool,
    pub scheme: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusReport {
    pub schema: &'static str,
    pub service: &'static str,
    pub version: &'static str,
    pub tls: bool,
    pub bind: String,
    pub port: u16,
    pub urls: UrlInfo,
    pub sensing: bool,
    pub sensing_devices: usize,
    pub connected_devices: usize,
    pub devices: Vec<DeviceStatus>,
    pub frames: FramesInfo,
    pub config: ConfigInfo,
    pub pairing: PairingInfo,
    pub events: Vec<EventEntry>,
    pub generated_at_ms: u64,
}
