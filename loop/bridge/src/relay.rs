//! Blocking relay control-API client (`ureq`, bounded timeouts, no redirects).
//!
//! Endpoints used: `POST /api/interface/state`, `GET /api/interface/events`,
//! `GET /api/interface/audio`, `POST/DELETE /api/interface/say`, `GET /api/status`.
//! Auth is loopback trust or `X-Scarpa-Token: <session token>` when `--relay-token` is given.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::state::{
    AgentState, Calibration, CameraState, PhoneState, PHONE_AUDIO_SCHEMA, PHONE_SCHEMA,
};

pub const MAX_EVENTS_RESPONSE_BYTES: u64 = 1024 * 1024;
pub const MAX_STATUS_RESPONSE_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_AUDIO_RESPONSE_BYTES: u64 = 24 * 1024 * 1024;
pub const MAX_SMALL_RESPONSE_BYTES: u64 = 256 * 1024;
pub const AUDIO_POLL_LIMIT: usize = 4;
pub const EVENTS_POLL_LIMIT: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelayCallError {
    Unavailable(String),
    Http { status: u16, body: String },
    Protocol(String),
}

impl RelayCallError {
    pub fn is_unavailable(&self) -> bool {
        matches!(self, RelayCallError::Unavailable(_))
    }

    pub fn message(&self) -> String {
        match self {
            RelayCallError::Unavailable(m) => format!("relay unreachable: {m}"),
            RelayCallError::Http { status, body } => {
                let detail = serde_json::from_str::<Value>(body)
                    .ok()
                    .and_then(|v| {
                        v.get("message")
                            .and_then(|m| m.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_else(|| crate::state::truncate_chars(body.trim(), 300));
                format!("relay returned HTTP {status}: {detail}")
            }
            RelayCallError::Protocol(m) => format!("relay protocol error: {m}"),
        }
    }
}

impl std::fmt::Display for RelayCallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct RelayEvent {
    pub seq: u64,
    #[serde(default)]
    pub at_ms: u64,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub device: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub context: Option<Value>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AudioUtterance {
    pub id: u64,
    #[serde(default)]
    pub device: String,
    pub codec: u8,
    #[serde(default)]
    pub sample_rate: u32,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub pcm16_base64: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AudioResponse {
    #[serde(default)]
    pub schema: String,
    #[serde(default)]
    pub utterances: Vec<AudioUtterance>,
    #[serde(default)]
    pub dropped: u64,
    #[serde(default)]
    pub next_after: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PublishOutcome {
    pub seq: u64,
    pub duplicate: bool,
    pub broadcast: usize,
    pub proposal_updates: usize,
}

#[derive(Debug, Clone)]
pub enum PublishResult {
    Accepted(PublishOutcome),
    StaleSeq { last: u64, message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SayOutcome {
    pub chunks: usize,
    pub seqs: Vec<u32>,
    pub epoch: u64,
    pub phones: usize,
    pub queued: usize,
    pub dropped: usize,
    pub speaking: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct StatusDevice {
    #[serde(default)]
    role: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    streaming: bool,
    #[serde(default)]
    last_frame_ms: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct StatusLatest {
    #[serde(default)]
    received_at_ms: u64,
    #[serde(default)]
    device_id: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct StatusFrames {
    #[serde(default)]
    latest: Option<StatusLatest>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RelayStatusInfo {
    #[serde(default)]
    sensing: bool,
    #[serde(default)]
    devices: Vec<StatusDevice>,
    #[serde(default)]
    frames: StatusFrames,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct InterfaceStatusInfo {
    #[serde(default)]
    last_intent_seq: u64,
    #[serde(default)]
    last_state_seq: u64,
}

pub struct RelayClient {
    base: String,
    token: Option<String>,
    agent: ureq::Agent,
}

impl RelayClient {
    pub fn new(relay_url: &str, token: Option<&str>) -> Result<Self, RelayCallError> {
        let trimmed = relay_url.trim().trim_end_matches('/');
        if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            return Err(RelayCallError::Protocol(format!(
                "relay URL must start with http:// or https:// (got {relay_url:?})"
            )));
        }
        if trimmed.len() < 9 {
            return Err(RelayCallError::Protocol(format!(
                "relay URL has no host (got {relay_url:?})"
            )));
        }
        #[allow(deprecated)]
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let mut tls_builder = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(provider);
        // `scarpa-relay serve` listens with an ephemeral self-signed certificate on its
        // single port (TLS for phones on the LAN). The bridge's control connection is
        // loopback-only by contract; the relay already treats loopback peers as trusted
        // (docs/paper-loop/relay.md), and no network path can intercept loopback, so for
        // loopback HTTPS URLs we accept the relay's ephemeral certificate. Non-loopback
        // HTTPS URLs keep normal webpki verification.
        if is_loopback_https_url(trimmed) {
            tls_builder = tls_builder.disable_verification(true);
        }
        let tls_config = tls_builder.build();
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .tls_config(tls_config)
                .timeout_global(Some(Duration::from_millis(4_000)))
                .timeout_connect(Some(Duration::from_millis(1_000)))
                .timeout_recv_body(Some(Duration::from_millis(4_000)))
                .max_redirects(0)
                .max_redirects_will_error(false)
                .http_status_as_error(false)
                .build(),
        );
        Ok(RelayClient {
            base: trimmed.to_string(),
            token: token
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string),
            agent,
        })
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    fn apply_auth<B>(&self, req: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
        match &self.token {
            Some(t) => req.header("X-Scarpa-Token", t),
            None => req,
        }
    }

    fn read_body(mut resp: ureq::http::Response<ureq::Body>, limit: u64) -> Result<String, RelayCallError> {
        resp.body_mut()
            .with_config()
            .limit(limit)
            .read_to_string()
            .map_err(|e| RelayCallError::Unavailable(format!("cannot read response body: {e}")))
    }

    fn map_transport(e: ureq::Error) -> RelayCallError {
        RelayCallError::Unavailable(e.to_string())
    }

    pub fn poll_events(&self, after: u64) -> Result<Vec<RelayEvent>, RelayCallError> {
        let url = self.url(&format!(
            "/api/interface/events?after={after}&limit={EVENTS_POLL_LIMIT}"
        ));
        let resp = self
            .apply_auth(self.agent.get(&url))
            .call()
            .map_err(Self::map_transport)?;
        let status = resp.status().as_u16();
        let body = Self::read_body(resp, MAX_EVENTS_RESPONSE_BYTES)?;
        if status != 200 {
            return Err(RelayCallError::Http { status, body });
        }
        serde_json::from_str::<Vec<RelayEvent>>(&body)
            .map_err(|e| RelayCallError::Protocol(format!("events response is not a JSON array: {e}")))
    }

    pub fn poll_audio(&self, after: u64, limit: usize) -> Result<AudioResponse, RelayCallError> {
        let url = self.url(&format!(
            "/api/interface/audio?after={after}&limit={limit}"
        ));
        let resp = self
            .apply_auth(self.agent.get(&url))
            .call()
            .map_err(Self::map_transport)?;
        let status = resp.status().as_u16();
        let body = Self::read_body(resp, MAX_AUDIO_RESPONSE_BYTES)?;
        if status != 200 {
            return Err(RelayCallError::Http { status, body });
        }
        let parsed: AudioResponse = serde_json::from_str(&body)
            .map_err(|e| RelayCallError::Protocol(format!("audio response is malformed: {e}")))?;
        if parsed.schema != PHONE_AUDIO_SCHEMA {
            return Err(RelayCallError::Protocol(format!(
                "audio response schema {:?} is not {PHONE_AUDIO_SCHEMA:?}",
                parsed.schema
            )));
        }
        Ok(parsed)
    }

    pub fn publish_state(&self, state: &PhoneState) -> Result<PublishResult, RelayCallError> {
        state.validate().map_err(RelayCallError::Protocol)?;
        let url = self.url("/api/interface/state");
        let body = serde_json::to_vec(state)
            .map_err(|e| RelayCallError::Protocol(format!("cannot encode state: {e}")))?;
        let resp = self
            .apply_auth(
                self.agent
                    .post(&url)
                    .header("Content-Type", "application/json"),
            )
            .send(body.as_slice())
            .map_err(Self::map_transport)?;
        let status = resp.status().as_u16();
        let text = Self::read_body(resp, MAX_SMALL_RESPONSE_BYTES)?;
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if status == 200 {
            if value.get("ok").and_then(Value::as_bool) == Some(false) {
                return Err(RelayCallError::Protocol(
                    value
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("state publish refused")
                        .to_string(),
                ));
            }
            return Ok(PublishResult::Accepted(PublishOutcome {
                seq: value
                    .get("seq")
                    .and_then(Value::as_u64)
                    .unwrap_or(state.seq),
                duplicate: value
                    .get("duplicate")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                broadcast: value
                    .get("broadcast")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize,
                proposal_updates: value
                    .get("proposal_updates")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize,
            }));
        }
        if status == 409 {
            let last = value
                .get("last_state_seq")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let message = value
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("stale state seq")
                .to_string();
            return Ok(PublishResult::StaleSeq { last, message });
        }
        Err(RelayCallError::Http { status, body: text })
    }

    pub fn say_chunks(
        &self,
        chunks: &[SayChunk],
        sample_rate: u32,
    ) -> Result<SayOutcome, RelayCallError> {
        let payload = json!({
            "codec": "pcm16",
            "sample_rate": sample_rate,
            "chunks": chunks.iter().map(|c| json!({
                "audio_base64": c.audio_base64,
                "codec": "pcm16",
                "sample_rate": sample_rate,
                "timestamp_us": c.timestamp_us,
            })).collect::<Vec<_>>(),
        });
        let body = serde_json::to_vec(&payload)
            .map_err(|e| RelayCallError::Protocol(format!("cannot encode say request: {e}")))?;
        let url = self.url("/api/interface/say");
        let resp = self
            .apply_auth(
                self.agent
                    .post(&url)
                    .header("Content-Type", "application/json"),
            )
            .send(body.as_slice())
            .map_err(Self::map_transport)?;
        let status = resp.status().as_u16();
        let text = Self::read_body(resp, MAX_SMALL_RESPONSE_BYTES)?;
        if status != 200 {
            return Err(RelayCallError::Http { status, body: text });
        }
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| RelayCallError::Protocol(format!("say response is malformed: {e}")))?;
        if value.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(RelayCallError::Protocol(
                value
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("say refused")
                    .to_string(),
            ));
        }
        Ok(SayOutcome {
            chunks: value
                .get("chunks")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize,
            seqs: value
                .get("seqs")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_u64)
                        .map(|n| n as u32)
                        .collect()
                })
                .unwrap_or_default(),
            epoch: value.get("epoch").and_then(Value::as_u64).unwrap_or(0),
            phones: value.get("phones").and_then(Value::as_u64).unwrap_or(0) as usize,
            queued: value.get("queued").and_then(Value::as_u64).unwrap_or(0) as usize,
            dropped: value
                .get("dropped")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize,
            speaking: value
                .get("speaking")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
    }

    pub fn say_stop(&self) -> Result<(), RelayCallError> {
        let url = self.url("/api/interface/say");
        let resp = self
            .apply_auth(self.agent.delete(&url))
            .call()
            .map_err(Self::map_transport)?;
        let status = resp.status().as_u16();
        let text = Self::read_body(resp, MAX_SMALL_RESPONSE_BYTES)?;
        if status != 200 {
            return Err(RelayCallError::Http { status, body: text });
        }
        Ok(())
    }

    /// Relay `/api/status` camera/sensing fields (honest defaults when unavailable).
    pub fn camera_status(&self) -> Result<CameraState, RelayCallError> {
        let url = self.url("/api/status");
        let resp = self
            .apply_auth(self.agent.get(&url))
            .call()
            .map_err(Self::map_transport)?;
        let status = resp.status().as_u16();
        let text = Self::read_body(resp, MAX_STATUS_RESPONSE_BYTES)?;
        if status != 200 {
            return Err(RelayCallError::Http { status, body: text });
        }
        let info: RelayStatusInfo = serde_json::from_str(&text)
            .map_err(|e| RelayCallError::Protocol(format!("status response is malformed: {e}")))?;
        let camera = info
            .devices
            .iter()
            .find(|d| d.role == "camera" && d.streaming)
            .or_else(|| info.devices.iter().find(|d| d.role == "camera"));
        let mut cam = CameraState {
            sensing: false,
            calibration: Calibration::Unclaimed,
            device: String::new(),
            last_frame_ms: None,
        };
        if let Some(d) = camera {
            cam.sensing = d.streaming && (info.sensing || d.last_frame_ms.is_some());
            // A camera device that has accepted a frame is genuinely streaming.
            if d.streaming && d.last_frame_ms.is_some() {
                cam.sensing = true;
            }
            cam.device = crate::state::truncate_chars(
                &d.name,
                crate::state::MAX_AGENT_FIELD_CHARS,
            );
            cam.last_frame_ms = d.last_frame_ms;
        }
        if cam.last_frame_ms.is_none() {
            if let Some(latest) = &info.frames.latest {
                if cam.device.is_empty() {
                    cam.device = crate::state::truncate_chars(
                        &latest.device_id,
                        crate::state::MAX_AGENT_FIELD_CHARS,
                    );
                }
                cam.last_frame_ms = Some(latest.received_at_ms);
            }
        }
        Ok(cam)
    }

    /// Relay `/api/interface/status` seq cursors (used after reconnect to detect a restarted
    /// relay whose event/state sequence restarted from 1).
    pub fn interface_status(&self) -> Result<(u64, u64), RelayCallError> {
        let url = self.url("/api/interface/status");
        let resp = self
            .apply_auth(self.agent.get(&url))
            .call()
            .map_err(Self::map_transport)?;
        let status = resp.status().as_u16();
        let text = Self::read_body(resp, MAX_SMALL_RESPONSE_BYTES)?;
        if status != 200 {
            return Err(RelayCallError::Http { status, body: text });
        }
        let info: InterfaceStatusInfo = serde_json::from_str(&text)
            .map_err(|e| RelayCallError::Protocol(format!("interface status malformed: {e}")))?;
        Ok((info.last_intent_seq, info.last_state_seq))
    }
}

/// One TTS chunk payload for `POST /api/interface/say` (relay wraps it in `SCV1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SayChunk {
    pub audio_base64: String,
    pub timestamp_us: u64,
}

/// Build a baseline `scarpa.phone/1` state snapshot.
pub fn empty_phone_state(seq: u64, agent: &AgentState) -> PhoneState {
    PhoneState {
        schema: PHONE_SCHEMA.to_string(),
        seq,
        plan: Default::default(),
        agent: agent.clone(),
        transcript: Vec::new(),
        proposals: Vec::new(),
        register: Default::default(),
        errors: Default::default(),
        camera: CameraState::default(),
        tts: Default::default(),
    }
}

/// True when `url` is `https://` to a loopback host literal (`127.0.0.1`, `::1`,
/// `localhost`), where the bridge may accept the relay's ephemeral self-signed cert.
fn is_loopback_https_url(url: &str) -> bool {
    let rest = match url.strip_prefix("https://") {
        Some(r) => r,
        None => return false,
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    matches!(host, "127.0.0.1" | "::1" | "localhost")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_https_detection() {
        assert!(is_loopback_https_url("https://127.0.0.1:47653"));
        assert!(is_loopback_https_url("https://localhost:47653/base"));
        assert!(is_loopback_https_url("https://[::1]:47653"));
        assert!(!is_loopback_https_url("http://127.0.0.1:47653"));
        assert!(!is_loopback_https_url("https://192.168.1.15:47653"));
        assert!(!is_loopback_https_url("https://example.com"));
    }

    #[test]
    fn relay_client_builds_for_loopback_https() {
        assert!(RelayClient::new("https://127.0.0.1:47653", Some("token")).is_ok());
        assert!(RelayClient::new("https://192.168.1.15:47653", None).is_ok());
        assert!(RelayClient::new("ftp://127.0.0.1", None).is_err());
    }
}
