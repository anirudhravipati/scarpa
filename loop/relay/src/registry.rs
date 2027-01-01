//! Device registry and per-device ingest statistics.
//!
//! The registry is the desktop's source of truth: who joined, with what role, whether
//! they are connected and streaming, their measured fps, last resolution, last frame
//! time, dropped and rejected counts. Disconnected devices stay listed (with
//! `connected: false`) so their stats remain inspectable until the server exits.

use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::error::RelayError;
use crate::protocol::{AudioCodec, FrameFormat, MAX_DEVICE_NAME_LEN};

/// A device with no accepted frame/audio for this long is no longer "streaming".
pub const STREAMING_WINDOW: Duration = Duration::from_secs(5);
/// FPS measurement window (accepted frame timestamps within the last 2 s).
pub const FPS_WINDOW: Duration = Duration::from_secs(2);
const FPS_SAMPLE_RETENTION: Duration = Duration::from_secs(5);
const FPS_MAX_SAMPLES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Camera,
    Mic,
    View,
    /// Phone interface page (scarpa.phone/1): receives state + TTS, sends intents and
    /// push-to-talk microphone audio; never sends camera frames.
    Interface,
}

impl Role {
    pub fn parse(s: &str) -> Result<Self, RelayError> {
        match s {
            "camera" => Ok(Role::Camera),
            "mic" => Ok(Role::Mic),
            "view" => Ok(Role::View),
            "interface" => Ok(Role::Interface),
            other => Err(RelayError::InvalidRole(other.to_string())),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Camera => "camera",
            Role::Mic => "mic",
            Role::View => "view",
            Role::Interface => "interface",
        }
    }

    pub fn allows_frames(self) -> bool {
        matches!(self, Role::Camera)
    }

    pub fn allows_audio(self) -> bool {
        matches!(self, Role::Camera | Role::Mic | Role::Interface)
    }
}

/// Device name: 1–48 chars of ASCII letters, digits, space, `_`, `-`, `.`; trimmed.
/// Anything else is a typed refusal (names never reach file paths).
pub fn sanitize_device_name(raw: &str) -> Result<String, RelayError> {
    let name = raw.trim();
    if name.is_empty() || name.len() > MAX_DEVICE_NAME_LEN {
        return Err(RelayError::InvalidDeviceName(raw.to_string()));
    }
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'_' || b == b'-' || b == b'.')
    {
        return Err(RelayError::InvalidDeviceName(raw.to_string()));
    }
    Ok(name.to_string())
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
pub struct DeviceRecord {
    pub id: String,
    pub name: String,
    pub role: Role,
    pub connected: bool,
    pub remote: String,
    pub connected_at_ms: u64,
    pub disconnected_at_ms: Option<u64>,
    pub frames_received: u64,
    pub frames_accepted: u64,
    pub dropped_frames: u64,
    pub frames_rejected: u64,
    pub bytes_received: u64,
    pub audio_chunks: u64,
    pub audio_bytes: u64,
    pub audio_rejected: u64,
    pub last_audio_codec: Option<AudioCodec>,
    pub width: Option<u16>,
    pub height: Option<u16>,
    pub format: Option<FrameFormat>,
    pub last_frame_ms: Option<u64>,
    pub last_frame_accepted_at: Option<Instant>,
    pub last_frame_instant: Option<Instant>,
    pub last_audio_ms: Option<u64>,
    pub last_audio_instant: Option<Instant>,
    pub fps_samples: VecDeque<Instant>,
}

impl DeviceRecord {
    /// Measured accepted-frame rate over the last `FPS_WINDOW` (0.0 with fewer than two
    /// accepted samples in the window).
    pub fn fps_at(&self, now: Instant) -> f64 {
        let mut samples = self
            .fps_samples
            .iter()
            .copied()
            .filter(|t| now.saturating_duration_since(*t) <= FPS_WINDOW)
            .peekable();
        let Some(&first) = samples.peek() else {
            return 0.0;
        };
        let mut last = first;
        let mut n = 0usize;
        for t in samples {
            last = t;
            n += 1;
        }
        if n < 2 {
            return 0.0;
        }
        let span = last.saturating_duration_since(first).as_secs_f64();
        if span <= 0.0 {
            0.0
        } else {
            ((n - 1) as f64 / span * 10.0).round() / 10.0
        }
    }

    pub fn streaming_at(&self, now: Instant) -> bool {
        if !self.connected || !(self.role.allows_frames() || self.role.allows_audio()) {
            return false;
        }
        let recent_frame = self
            .last_frame_instant
            .is_some_and(|t| now.saturating_duration_since(t) <= STREAMING_WINDOW);
        let recent_audio = self
            .last_audio_instant
            .is_some_and(|t| now.saturating_duration_since(t) <= STREAMING_WINDOW);
        recent_frame || recent_audio
    }

    pub fn status_at(&self, now: Instant, now_ms: u64) -> DeviceStatus {
        DeviceStatus {
            id: self.id.clone(),
            name: self.name.clone(),
            role: self.role.as_str().to_string(),
            connected: self.connected,
            streaming: self.streaming_at(now),
            remote: self.remote.clone(),
            fps: self.fps_at(now),
            width: self.width,
            height: self.height,
            resolution: match (self.width, self.height) {
                (Some(w), Some(h)) => Some(format!("{w}x{h}")),
                _ => None,
            },
            format: self.format.map(|f| f.name().to_string()),
            last_frame_ms: self.last_frame_ms,
            last_frame_age_ms: self
                .last_frame_ms
                .map(|t| now_ms.saturating_sub(t)),
            last_audio_ms: self.last_audio_ms,
            frames_received: self.frames_received,
            frames_accepted: self.frames_accepted,
            dropped_frames: self.dropped_frames,
            frames_rejected: self.frames_rejected,
            bytes_received: self.bytes_received,
            audio_chunks: self.audio_chunks,
            audio_bytes: self.audio_bytes,
            audio_rejected: self.audio_rejected,
            last_audio_codec: self.last_audio_codec.map(|c| c.name().to_string()),
            connected_at_ms: self.connected_at_ms,
            disconnected_at_ms: self.disconnected_at_ms,
            connected_for_ms: self
                .disconnected_at_ms
                .unwrap_or(now_ms)
                .saturating_sub(self.connected_at_ms),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceStatus {
    pub id: String,
    pub name: String,
    pub role: String,
    pub connected: bool,
    pub streaming: bool,
    pub remote: String,
    pub fps: f64,
    pub width: Option<u16>,
    pub height: Option<u16>,
    /// `"<width>x<height>"` of the last accepted frame, when known.
    pub resolution: Option<String>,
    pub format: Option<String>,
    pub last_frame_ms: Option<u64>,
    pub last_frame_age_ms: Option<u64>,
    pub last_audio_ms: Option<u64>,
    pub frames_received: u64,
    pub frames_accepted: u64,
    pub dropped_frames: u64,
    pub frames_rejected: u64,
    pub bytes_received: u64,
    pub audio_chunks: u64,
    pub audio_bytes: u64,
    pub audio_rejected: u64,
    pub last_audio_codec: Option<String>,
    pub connected_at_ms: u64,
    pub disconnected_at_ms: Option<u64>,
    pub connected_for_ms: u64,
}

#[derive(Debug, Clone)]
pub struct DeviceRegistry {
    devices: Vec<DeviceRecord>,
    next_num: u64,
    max_devices: usize,
}

impl DeviceRegistry {
    pub fn new(max_devices: usize) -> Self {
        Self {
            devices: Vec::new(),
            next_num: 1,
            max_devices,
        }
    }

    pub fn max_devices(&self) -> usize {
        self.max_devices
    }

    pub fn connected_count(&self) -> usize {
        self.devices.iter().filter(|d| d.connected).count()
    }

    pub fn register(
        &mut self,
        name: &str,
        role: Role,
        remote: &str,
        now_ms: u64,
        _now: Instant,
    ) -> Result<String, RelayError> {
        if self.connected_count() >= self.max_devices {
            return Err(RelayError::MaxDevices {
                max: self.max_devices,
            });
        }
        let id = format!("dev-{}", self.next_num);
        self.next_num += 1;
        self.devices.push(DeviceRecord {
            id: id.clone(),
            name: name.to_string(),
            role,
            connected: true,
            remote: remote.to_string(),
            connected_at_ms: now_ms,
            disconnected_at_ms: None,
            frames_received: 0,
            frames_accepted: 0,
            dropped_frames: 0,
            frames_rejected: 0,
            bytes_received: 0,
            audio_chunks: 0,
            audio_bytes: 0,
            audio_rejected: 0,
            last_audio_codec: None,
            width: None,
            height: None,
            format: None,
            last_frame_ms: None,
            last_frame_accepted_at: None,
            last_frame_instant: None,
            last_audio_ms: None,
            last_audio_instant: None,
            fps_samples: VecDeque::new(),
        });
        Ok(id)
    }

    pub fn disconnect(&mut self, id: &str, now_ms: u64) -> Option<&DeviceRecord> {
        let d = self.devices.iter_mut().find(|d| d.id == id)?;
        if d.connected {
            d.connected = false;
            d.disconnected_at_ms = Some(now_ms);
        }
        Some(d)
    }

    pub fn get(&self, id: &str) -> Option<&DeviceRecord> {
        self.devices.iter().find(|d| d.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut DeviceRecord> {
        self.devices.iter_mut().find(|d| d.id == id)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.devices.iter().any(|d| d.id == id)
    }

    pub fn devices(&self) -> &[DeviceRecord] {
        &self.devices
    }

    /// True when the fps cap allows another frame now (does not update state).
    pub fn frame_allowed_by_fps(&self, id: &str, now: Instant, min_interval: Duration) -> bool {
        match self.get(id).and_then(|d| d.last_frame_accepted_at) {
            None => true,
            Some(last) => now.saturating_duration_since(last) >= min_interval,
        }
    }

    pub fn count_frame_received(&mut self, id: &str) {
        if let Some(d) = self.get_mut(id) {
            d.frames_received += 1;
        }
    }

    pub fn record_frame_accepted(
        &mut self,
        id: &str,
        width: u16,
        height: u16,
        format: FrameFormat,
        payload_len: usize,
        now_ms: u64,
        now: Instant,
    ) {
        if let Some(d) = self.get_mut(id) {
            d.frames_accepted += 1;
            d.bytes_received += payload_len as u64;
            d.width = Some(width);
            d.height = Some(height);
            d.format = Some(format);
            d.last_frame_ms = Some(now_ms);
            d.last_frame_accepted_at = Some(now);
            d.last_frame_instant = Some(now);
            while let Some(front) = d.fps_samples.front().copied() {
                if now.saturating_duration_since(front) > FPS_SAMPLE_RETENTION
                    || d.fps_samples.len() >= FPS_MAX_SAMPLES
                {
                    d.fps_samples.pop_front();
                } else {
                    break;
                }
            }
            d.fps_samples.push_back(now);
        }
    }

    pub fn record_frame_dropped(&mut self, id: &str) {
        if let Some(d) = self.get_mut(id) {
            d.dropped_frames += 1;
        }
    }

    pub fn record_frame_rejected(&mut self, id: &str) {
        if let Some(d) = self.get_mut(id) {
            d.frames_rejected += 1;
        }
    }

    pub fn record_audio_accepted(
        &mut self,
        id: &str,
        codec: AudioCodec,
        payload_len: usize,
        now_ms: u64,
        now: Instant,
    ) {
        if let Some(d) = self.get_mut(id) {
            d.audio_chunks += 1;
            d.audio_bytes += payload_len as u64;
            d.last_audio_codec = Some(codec);
            d.last_audio_ms = Some(now_ms);
            d.last_audio_instant = Some(now);
        }
    }

    pub fn record_audio_rejected(&mut self, id: &str) {
        if let Some(d) = self.get_mut(id) {
            d.audio_rejected += 1;
        }
    }

    pub fn statuses(&self, now: Instant, now_ms: u64) -> Vec<DeviceStatus> {
        self.devices
            .iter()
            .map(|d| d.status_at(now, now_ms))
            .collect()
    }
}
