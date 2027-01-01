//! `scarpa.phone/1` interface bridge.
//!
//! The relay is a bus between the desktop agent host/UI and paired phone interface
//! pages: the desktop publishes validated state snapshots (latest is stored and fanned
//! out to every `role=interface` WebSocket), phones send intents that are queued for the
//! desktop to consume with `GET /api/interface/events?after=<seq>`, and the desktop
//! pushes TTS audio chunks that are forwarded as `SCV1` binary frames.
//!
//! The relay never executes proposals. It records the first proposal action per
//! proposal id (accept / reject / edit) so a duplicate from another phone is answered
//! `ack {ok:false, reason:"already_decided"}` and is not queued twice; the desktop
//! remains the authority for applying an approval.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::error::RelayError;
use crate::protocol::{
    encode_scv1, AudioCodec, ClientControl, Scv1Header, TtsCodec, MAX_CONTROL_TEXT_BYTES,
    MAX_TTS_BYTES, MAX_TTS_SAMPLE_RATE, MIN_TTS_SAMPLE_RATE,
};
use crate::registry::Role;
use crate::state::RelayState;

pub const PHONE_SCHEMA: &str = "scarpa.phone/1";
pub const PHONE_AUDIO_SCHEMA: &str = "scarpa.phone.audio/1";
pub const INTERFACE_STATUS_SCHEMA: &str = "scarpa.relay.interface-status/1";

/// Request-body and queue bounds for the interface bridge.
pub const MAX_STATE_BODY_BYTES: usize = 256 * 1024;
pub const MAX_TTS_BODY_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_TTS_TOTAL_PAYLOAD: usize = 2 * 1024 * 1024;
pub const MAX_TTS_CHUNKS_PER_REQUEST: usize = 8;
pub const MAX_INTERFACE_EVENTS: usize = 256;
pub const MAX_DECIDED_PROPOSALS: usize = 512;
pub const INTERFACE_OUT_CHANNEL: usize = 64;
/// Queued (unsent) TTS bytes allowed per phone and across all phones. Control messages
/// (state, proposal_update, tts_stop/tts_begin, acks) do not travel through this queue.
pub const MAX_TTS_QUEUED_BYTES_PER_PHONE: usize = 2 * 1024 * 1024;
pub const MAX_TTS_QUEUED_BYTES_TOTAL: usize = 8 * 1024 * 1024;

/// Phone push-to-talk utterance delivery bounds (Phase 2 relay addition).
/// Codec 0 is PCM16 mono at 16 kHz (32 000 bytes/s); one utterance is capped at
/// 60 s (= 1 920 000 bytes, which is below the 2 MiB byte cap) and 2 MiB absolute.
pub const PCM16_SAMPLE_RATE: u32 = 16_000;
pub const MAX_UTTERANCE_DURATION_MS: u64 = 60_000;
pub const MAX_UTTERANCE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_UTTERANCE_PCM_BYTES: usize = 60 * PCM16_SAMPLE_RATE as usize * 2;
/// Effective retained PCM cap: the stricter of the 60 s duration cap and 2 MiB.
const MAX_UTTERANCE_CAPTURE_BYTES: usize = if MAX_UTTERANCE_PCM_BYTES < MAX_UTTERANCE_BYTES {
    MAX_UTTERANCE_PCM_BYTES
} else {
    MAX_UTTERANCE_BYTES
};
/// Bounded utterance ring: at most 8 finalized utterances and 16 MiB of retained
/// PCM16 bytes; the oldest is evicted (and counted as dropped) when either cap is hit.
pub const MAX_AUDIO_UTTERANCES: usize = 8;
pub const MAX_AUDIO_RING_BYTES: usize = 16 * 1024 * 1024;
/// Largest `limit` accepted by `GET /api/interface/audio` (mirrors events).
pub const MAX_AUDIO_QUERY_LIMIT: usize = 256;

pub const MAX_PROMPT_TEXT_CHARS: usize = 4000;
pub const MAX_INTENT_ID_CHARS: usize = 128;
pub const MAX_CONTEXT_CHARS: usize = 160;
pub const MAX_TRANSCRIPT_ENTRIES: usize = 100;
pub const MAX_TRANSCRIPT_CHARS: usize = 2000;
pub const MAX_PROPOSALS: usize = 40;
pub const MAX_PROPOSAL_SUMMARY_CHARS: usize = 500;
pub const MAX_AFFECTED_IDS: usize = 32;
pub const MAX_AFFECTED_ID_CHARS: usize = 64;
pub const MAX_REGISTER_ITEMS: usize = 32;
pub const MAX_REGISTER_ITEM_CHARS: usize = 200;
pub const MAX_REGISTER_DELTA_CHARS: usize = 300;
pub const MAX_PLAN_SHEETS: usize = 32;
pub const MAX_PLAN_NAME_CHARS: usize = 120;
pub const MAX_AGENT_FIELD_CHARS: usize = 80;
pub const MAX_ERROR_COUNT: u32 = 1_000_000;

// ---------------------------------------------------------------------------
// scarpa.phone/1 state snapshot
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlanState {
    pub name: String,
    pub sheets: Vec<String>,
    pub active_space: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    #[default]
    Idle,
    Listening,
    Thinking,
    Proposing,
    Speaking,
}

impl AgentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            AgentStatus::Idle => "idle",
            AgentStatus::Listening => "listening",
            AgentStatus::Thinking => "thinking",
            AgentStatus::Proposing => "proposing",
            AgentStatus::Speaking => "speaking",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AgentState {
    pub id: String,
    pub name: String,
    pub status: AgentStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptRole {
    User,
    Agent,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptEntry {
    pub id: String,
    pub role: TranscriptRole,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub at_seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalState {
    Pending,
    Accepted,
    Rejected,
}

impl ProposalState {
    pub fn as_str(self) -> &'static str {
        match self {
            ProposalState::Pending => "pending",
            ProposalState::Accepted => "accepted",
            ProposalState::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    pub id: String,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub affected_ids: Vec<String>,
    #[serde(default)]
    pub register_delta: String,
    pub state: ProposalState,
    #[serde(default)]
    pub created_seq: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RegisterState {
    pub facts: Vec<String>,
    pub derived: Vec<String>,
    pub estimates: Vec<String>,
    pub proposed: Vec<String>,
    pub not_claimed: Vec<String>,
}

impl RegisterState {
    pub fn sections(&self) -> [(&'static str, &Vec<String>); 5] {
        [
            ("FACTS", &self.facts),
            ("DERIVED", &self.derived),
            ("ESTIMATES", &self.estimates),
            ("PROPOSED", &self.proposed),
            ("not claimed", &self.not_claimed),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ErrorCounts {
    pub error: u32,
    pub warn: u32,
    pub info: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Calibration {
    Known,
    #[default]
    Unclaimed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraState {
    pub sensing: bool,
    pub calibration: Calibration,
    pub device: String,
    pub last_frame_ms: Option<u64>,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            sensing: false,
            calibration: Calibration::Unclaimed,
            device: String::new(),
            last_frame_ms: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TtsState {
    pub speaking: bool,
    pub seq: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterfaceState {
    pub schema: String,
    pub seq: u64,
    #[serde(default)]
    pub plan: PlanState,
    #[serde(default)]
    pub agent: AgentState,
    #[serde(default)]
    pub transcript: Vec<TranscriptEntry>,
    #[serde(default)]
    pub proposals: Vec<Proposal>,
    #[serde(default)]
    pub register: RegisterState,
    #[serde(default)]
    pub errors: ErrorCounts,
    #[serde(default)]
    pub camera: CameraState,
    #[serde(default)]
    pub tts: TtsState,
}

fn chars_ok(s: &str, max: usize, what: &str) -> Result<(), RelayError> {
    if s.chars().count() > max {
        return Err(RelayError::InvalidState(format!(
            "{what} exceeds {max} characters"
        )));
    }
    Ok(())
}

fn register_ok(items: &[String], what: &str) -> Result<(), RelayError> {
    if items.len() > MAX_REGISTER_ITEMS {
        return Err(RelayError::InvalidState(format!(
            "register.{what} has {} items (max {MAX_REGISTER_ITEMS})",
            items.len()
        )));
    }
    for item in items {
        chars_ok(item, MAX_REGISTER_ITEM_CHARS, &format!("register.{what} item"))?;
    }
    Ok(())
}

impl InterfaceState {
    /// Validate schema name and every bounded field. Returns a typed `InvalidState`.
    pub fn validate(&self) -> Result<(), RelayError> {
        if self.schema != PHONE_SCHEMA {
            return Err(RelayError::InvalidState(format!(
                "schema must be {PHONE_SCHEMA:?}, got {:?}",
                self.schema
            )));
        }
        chars_ok(&self.plan.name, MAX_PLAN_NAME_CHARS, "plan.name")?;
        chars_ok(&self.plan.active_space, MAX_PLAN_NAME_CHARS, "plan.active_space")?;
        if self.plan.sheets.len() > MAX_PLAN_SHEETS {
            return Err(RelayError::InvalidState(format!(
                "plan.sheets has {} items (max {MAX_PLAN_SHEETS})",
                self.plan.sheets.len()
            )));
        }
        for sheet in &self.plan.sheets {
            chars_ok(sheet, MAX_PLAN_NAME_CHARS, "plan.sheets item")?;
        }
        chars_ok(&self.agent.id, MAX_AGENT_FIELD_CHARS, "agent.id")?;
        chars_ok(&self.agent.name, MAX_AGENT_FIELD_CHARS, "agent.name")?;

        if self.transcript.len() > MAX_TRANSCRIPT_ENTRIES {
            return Err(RelayError::InvalidState(format!(
                "transcript has {} entries (max {MAX_TRANSCRIPT_ENTRIES})",
                self.transcript.len()
            )));
        }
        for entry in &self.transcript {
            if entry.id.is_empty() || entry.id.chars().count() > 96 {
                return Err(RelayError::InvalidState(
                    "transcript entry id must be 1..=96 characters".to_string(),
                ));
            }
            chars_ok(&entry.text, MAX_TRANSCRIPT_CHARS, "transcript text")?;
        }

        if self.proposals.len() > MAX_PROPOSALS {
            return Err(RelayError::InvalidState(format!(
                "proposals has {} entries (max {MAX_PROPOSALS})",
                self.proposals.len()
            )));
        }
        let mut seen_ids: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for p in &self.proposals {
            if p.id.is_empty() || p.id.chars().count() > MAX_INTENT_ID_CHARS {
                return Err(RelayError::InvalidState(format!(
                    "proposal id must be 1..={MAX_INTENT_ID_CHARS} characters"
                )));
            }
            if p.id.chars().any(|c| c.is_control()) {
                return Err(RelayError::InvalidState(
                    "proposal id contains a control character".to_string(),
                ));
            }
            if !seen_ids.insert(p.id.as_str()) {
                return Err(RelayError::InvalidState(format!(
                    "duplicate proposal id {:?}",
                    p.id
                )));
            }
            chars_ok(&p.agent, MAX_AGENT_FIELD_CHARS, "proposal.agent")?;
            chars_ok(&p.summary, MAX_PROPOSAL_SUMMARY_CHARS, "proposal.summary")?;
            chars_ok(&p.register_delta, MAX_REGISTER_DELTA_CHARS, "proposal.register_delta")?;
            if p.affected_ids.len() > MAX_AFFECTED_IDS {
                return Err(RelayError::InvalidState(format!(
                    "proposal.affected_ids has {} items (max {MAX_AFFECTED_IDS})",
                    p.affected_ids.len()
                )));
            }
            for id in &p.affected_ids {
                if id.is_empty() || id.chars().count() > MAX_AFFECTED_ID_CHARS {
                    return Err(RelayError::InvalidState(format!(
                        "affected id must be 1..={MAX_AFFECTED_ID_CHARS} characters"
                    )));
                }
            }
        }

        register_ok(&self.register.facts, "facts")?;
        register_ok(&self.register.derived, "derived")?;
        register_ok(&self.register.estimates, "estimates")?;
        register_ok(&self.register.proposed, "proposed")?;
        register_ok(&self.register.not_claimed, "not_claimed")?;

        for (name, count) in [
            ("error", self.errors.error),
            ("warn", self.errors.warn),
            ("info", self.errors.info),
        ] {
            if count > MAX_ERROR_COUNT {
                return Err(RelayError::InvalidState(format!(
                    "errors.{name} = {count} exceeds {MAX_ERROR_COUNT}"
                )));
            }
        }
        chars_ok(&self.camera.device, MAX_AGENT_FIELD_CHARS, "camera.device")?;
        Ok(())
    }
}

#[derive(Serialize)]
struct StateEnvelope<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(flatten)]
    state: &'a InterfaceState,
}

/// Serialize a snapshot as the phone-facing `{type:"state", schema, seq, ...}` message.
pub fn state_envelope_json(state: &InterfaceState) -> String {
    serde_json::to_string(&StateEnvelope {
        kind: "state",
        state,
    })
    .unwrap_or_else(|_| "{}".to_string())
}

// ---------------------------------------------------------------------------
// Phone intents
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PromptContext {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PhoneIntent {
    Prompt {
        text: String,
        #[serde(default)]
        context: Option<PromptContext>,
    },
    VoiceStart,
    VoiceStop,
    Interrupt,
    CancelRun,
    ProposalAccept {
        id: String,
    },
    ProposalReject {
        id: String,
    },
    ProposalEdit {
        id: String,
        #[serde(default)]
        text: Option<String>,
    },
    Tab {
        name: String,
    },
    CameraStart,
    CameraStop,
    Ping,
}

impl PhoneIntent {
    pub fn kind(&self) -> &'static str {
        match self {
            PhoneIntent::Prompt { .. } => "prompt",
            PhoneIntent::VoiceStart => "voice_start",
            PhoneIntent::VoiceStop => "voice_stop",
            PhoneIntent::Interrupt => "interrupt",
            PhoneIntent::CancelRun => "cancel_run",
            PhoneIntent::ProposalAccept { .. } => "proposal_accept",
            PhoneIntent::ProposalReject { .. } => "proposal_reject",
            PhoneIntent::ProposalEdit { .. } => "proposal_edit",
            PhoneIntent::Tab { .. } => "tab",
            PhoneIntent::CameraStart => "camera_start",
            PhoneIntent::CameraStop => "camera_stop",
            PhoneIntent::Ping => "ping",
        }
    }

    /// True for the proposal actions that are idempotent per proposal id.
    pub fn is_proposal_action(&self) -> bool {
        matches!(
            self,
            PhoneIntent::ProposalAccept { .. }
                | PhoneIntent::ProposalReject { .. }
                | PhoneIntent::ProposalEdit { .. }
        )
    }

    pub fn validate(&self) -> Result<(), RelayError> {
        match self {
            PhoneIntent::Prompt { text, context } => {
                if text.trim().is_empty() {
                    return Err(RelayError::BadIntent("prompt text is empty".to_string()));
                }
                if text.chars().count() > MAX_PROMPT_TEXT_CHARS {
                    return Err(RelayError::BadIntent(format!(
                        "prompt text exceeds {MAX_PROMPT_TEXT_CHARS} characters"
                    )));
                }
                if let Some(ctx) = context {
                    for (name, value) in [
                        ("selection", &ctx.selection),
                        ("proposal_id", &ctx.proposal_id),
                    ] {
                        if let Some(v) = value {
                            if v.chars().count() > MAX_CONTEXT_CHARS {
                                return Err(RelayError::BadIntent(format!(
                                    "prompt context {name} exceeds {MAX_CONTEXT_CHARS} characters"
                                )));
                            }
                        }
                    }
                }
            }
            PhoneIntent::ProposalAccept { id }
            | PhoneIntent::ProposalReject { id } => {
                validate_proposal_id(id)?;
            }
            PhoneIntent::ProposalEdit { id, text } => {
                validate_proposal_id(id)?;
                if let Some(t) = text {
                    if t.chars().count() > MAX_PROMPT_TEXT_CHARS {
                        return Err(RelayError::BadIntent(format!(
                            "proposal_edit text exceeds {MAX_PROMPT_TEXT_CHARS} characters"
                        )));
                    }
                }
            }
            PhoneIntent::Tab { name } => {
                if !matches!(name.as_str(), "talk" | "review" | "camera" | "view") {
                    return Err(RelayError::BadIntent(format!(
                        "unknown tab {name:?} (expected talk, review, camera or view)"
                    )));
                }
            }
            PhoneIntent::VoiceStart
            | PhoneIntent::VoiceStop
            | PhoneIntent::Interrupt
            | PhoneIntent::CancelRun
            | PhoneIntent::CameraStart
            | PhoneIntent::CameraStop
            | PhoneIntent::Ping => {}
        }
        Ok(())
    }
}

fn validate_proposal_id(id: &str) -> Result<(), RelayError> {
    if id.is_empty() || id.chars().count() > MAX_INTENT_ID_CHARS {
        return Err(RelayError::BadIntent(format!(
            "proposal id must be 1..={MAX_INTENT_ID_CHARS} characters"
        )));
    }
    if id.chars().any(|c| c.is_control()) {
        return Err(RelayError::BadIntent(
            "proposal id contains a control character".to_string(),
        ));
    }
    Ok(())
}

/// Inbound text on an interface WebSocket: either a `scarpa.phone/1` intent or one of
/// the existing relay device control messages (`hello`, `status`, `ack`, `error`, `stop`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterfaceInbound {
    Intent(PhoneIntent),
    Control(ClientControl),
}

const INTENT_TYPES: &[&str] = &[
    "prompt",
    "voice_start",
    "voice_stop",
    "interrupt",
    "cancel_run",
    "proposal_accept",
    "proposal_reject",
    "proposal_edit",
    "tab",
    "camera_start",
    "camera_stop",
    "ping",
];

/// Parse and validate one text message received on an interface WebSocket.
pub fn parse_interface_message(text: &str) -> Result<InterfaceInbound, RelayError> {
    if text.len() > MAX_CONTROL_TEXT_BYTES {
        return Err(RelayError::BadControl(format!(
            "control text of {} bytes exceeds {MAX_CONTROL_TEXT_BYTES} bytes",
            text.len()
        )));
    }
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| RelayError::BadControl(format!("malformed JSON: {e}")))?;
    let kind: String = value
        .get("type")
        .and_then(|t| t.as_str())
        .map(str::to_string)
        .ok_or_else(|| RelayError::BadControl("missing string \"type\" field".to_string()))?;
    if INTENT_TYPES.contains(&kind.as_str()) {
        let intent: PhoneIntent = serde_json::from_value(value)
            .map_err(|e| RelayError::BadIntent(format!("{kind}: {e}")))?;
        intent.validate()?;
        Ok(InterfaceInbound::Intent(intent))
    } else if matches!(kind.as_str(), "hello" | "status" | "ack" | "error" | "stop") {
        crate::protocol::parse_client_control(text).map(InterfaceInbound::Control)
    } else {
        Err(RelayError::BadControl(format!(
            "unknown phone message type {kind:?}"
        )))
    }
}

// ---------------------------------------------------------------------------
// Queued intents/events and idempotency records
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterfaceEvent {
    pub seq: u64,
    pub at_ms: u64,
    pub device_id: String,
    pub device: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<PromptContext>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl InterfaceEvent {
    fn from_intent(
        seq: u64,
        at_ms: u64,
        device_id: &str,
        device: &str,
        intent: &PhoneIntent,
    ) -> Self {
        let mut ev = InterfaceEvent {
            seq,
            at_ms,
            device_id: device_id.to_string(),
            device: device.to_string(),
            kind: intent.kind().to_string(),
            text: None,
            context: None,
            id: None,
            name: None,
        };
        match intent {
            PhoneIntent::Prompt { text, context } => {
                ev.text = Some(text.clone());
                ev.context = context.clone();
            }
            PhoneIntent::ProposalEdit { id, text } => {
                ev.id = Some(id.clone());
                ev.text = text.clone().filter(|t| !t.is_empty());
            }
            PhoneIntent::ProposalAccept { id } | PhoneIntent::ProposalReject { id } => {
                ev.id = Some(id.clone());
            }
            PhoneIntent::Tab { name } => {
                ev.name = Some(name.clone());
            }
            _ => {}
        }
        ev
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    PhoneAccept,
    PhoneReject,
    PhoneEdit,
    DesktopAccepted,
    DesktopRejected,
}

/// One finalized push-to-talk utterance from an interface phone.
/// `codec` is the `SCA1` audio codec (0 = PCM16 mono 16 kHz, 1 = WebM/Opus unsupported:
/// retained as metadata only, `pcm16` empty and never decoded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Utterance {
    pub id: u64,
    pub device: String,
    pub codec: u8,
    pub sample_rate: u32,
    pub duration_ms: u64,
    pub pcm16: Vec<u8>,
    /// Interface event seq of the `voice_start` intent that opened this utterance.
    pub created_seq: u64,
}

/// In-progress push-to-talk utterance for one interface connection. Opened by
/// `voice_start`, appended by `SCA1` chunks, finalized by `voice_stop`, and discarded
/// (counted) on disconnect/error or a restarting `voice_start`.
#[derive(Debug, Clone)]
struct PartialUtterance {
    device: String,
    codec: Option<u8>,
    pcm16: Vec<u8>,
    created_seq: u64,
}

impl PartialUtterance {
    fn effective_codec(&self) -> Option<u8> {
        self.codec
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AudioUtteranceJson {
    pub id: u64,
    pub device: String,
    pub codec: u8,
    pub sample_rate: u32,
    pub duration_ms: u64,
    pub pcm16_base64: String,
}

impl From<&Utterance> for AudioUtteranceJson {
    fn from(u: &Utterance) -> Self {
        Self {
            id: u.id,
            device: u.device.clone(),
            codec: u.codec,
            sample_rate: u.sample_rate,
            duration_ms: u.duration_ms,
            pcm16_base64: base64::engine::general_purpose::STANDARD.encode(&u.pcm16),
        }
    }
}

/// Non-consuming `GET /api/interface/audio` response (`scarpa.phone.audio/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AudioResponse {
    pub schema: &'static str,
    pub utterances: Vec<AudioUtteranceJson>,
    pub dropped: u64,
    pub next_after: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct InterfaceAudioStatus {
    pub utterances: usize,
    pub retained_bytes: usize,
    pub max_utterances: usize,
    pub max_bytes: usize,
    pub max_utterance_bytes: usize,
    pub max_utterance_duration_ms: u64,
    pub max_utterance_pcm_bytes: usize,
    pub last_id: u64,
    pub next_id: u64,
    pub finalized: u64,
    pub dropped: u64,
    pub evicted: u64,
    pub partial_discarded: u64,
    pub dropped_no_start: u64,
    pub dropped_overflow: u64,
    pub dropped_codec_mismatch: u64,
    pub dropped_empty: u64,
    pub overflow_bytes: u64,
    pub unsupported_codec_chunks: u64,
    pub codec1_utterances: u64,
    pub active_partials: usize,
}

#[derive(Debug, Clone)]
pub struct InterfaceBridge {
    pub latest: Option<Arc<InterfaceState>>,
    pub last_state_seq: u64,
    pub events: VecDeque<InterfaceEvent>,
    pub next_event_seq: u64,
    pub decided: HashMap<String, Decision>,
    pub decided_order: VecDeque<String>,
    pub next_tts_seq: u32,
    /// Monotonic speech-session epoch: incremented when a new speech session starts
    /// (`interface_say` while no speech is active). `tts_begin {epoch}` precedes the
    /// epoch's first `SCV1` frame; `tts_stop {epoch, reason}` closes it.
    pub tts_epoch: u64,
    /// True while at least one `SCV1` chunk has been sent in the current active session.
    pub tts_started: bool,
    pub tts_active: bool,
    pub tts_chunks_sent: u64,
    pub tts_dropped: u64,
    pub states_published: u64,
    pub duplicates_rejected: u64,
    /// Active push-to-talk partial utterances keyed by interface device id.
    active_utterances: HashMap<String, PartialUtterance>,
    /// Bounded finalized utterance ring (codec 0 PCM retained; codec 1 metadata only).
    utterances: VecDeque<Utterance>,
    next_utterance_id: u64,
    audio_bytes: usize,
    audio_finalized: u64,
    audio_dropped: u64,
    audio_evicted: u64,
    audio_partial_discarded: u64,
    audio_dropped_no_start: u64,
    audio_dropped_overflow: u64,
    audio_dropped_codec_mismatch: u64,
    audio_dropped_empty: u64,
    audio_overflow_bytes: u64,
    audio_unsupported_chunks: u64,
    audio_codec1_utterances: u64,
}

impl Default for InterfaceBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl InterfaceBridge {
    pub fn new() -> Self {
        Self {
            latest: None,
            last_state_seq: 0,
            events: VecDeque::new(),
            next_event_seq: 1,
            decided: HashMap::new(),
            decided_order: VecDeque::new(),
            next_tts_seq: 1,
            tts_epoch: 0,
            tts_started: false,
            tts_active: false,
            tts_chunks_sent: 0,
            tts_dropped: 0,
            states_published: 0,
            duplicates_rejected: 0,
            active_utterances: HashMap::new(),
            utterances: VecDeque::new(),
            next_utterance_id: 1,
            audio_bytes: 0,
            audio_finalized: 0,
            audio_dropped: 0,
            audio_evicted: 0,
            audio_partial_discarded: 0,
            audio_dropped_no_start: 0,
            audio_dropped_overflow: 0,
            audio_dropped_codec_mismatch: 0,
            audio_dropped_empty: 0,
            audio_overflow_bytes: 0,
            audio_unsupported_chunks: 0,
            audio_codec1_utterances: 0,
        }
    }

    /// Open a push-to-talk utterance for an interface device (`voice_start`), discarding
    /// and counting any previous partial that was never stopped.
    pub fn audio_voice_start(&mut self, device_id: &str, device_name: &str, created_seq: u64) {
        if self.active_utterances.remove(device_id).is_some() {
            self.audio_dropped += 1;
            self.audio_partial_discarded += 1;
        }
        self.active_utterances.insert(
            device_id.to_string(),
            PartialUtterance {
                device: device_name.to_string(),
                codec: None,
                pcm16: Vec::new(),
                created_seq,
            },
        );
    }

    /// Append one `SCA1` chunk to the device's open utterance. Codec 0 PCM16 is capped
    /// (60 s / 2 MiB per utterance; excess bytes are dropped and counted); codec 1
    /// WebM/Opus is retained as unsupported metadata only (never decoded or stored);
    /// chunks with no open `voice_start` are ignored and counted.
    pub fn audio_chunk(&mut self, device_id: &str, codec: AudioCodec, payload: &[u8]) {
        let Some(active) = self.active_utterances.get_mut(device_id) else {
            self.audio_dropped += 1;
            self.audio_dropped_no_start += 1;
            return;
        };
        let codec_u8 = codec.as_u8();
        match active.codec {
            None => active.codec = Some(codec_u8),
            Some(existing) if existing != codec_u8 => {
                self.audio_dropped += 1;
                self.audio_dropped_codec_mismatch += 1;
                return;
            }
            Some(_) => {}
        }
        match codec {
            AudioCodec::Pcm16Mono16k => {
                let remaining = MAX_UTTERANCE_CAPTURE_BYTES.saturating_sub(active.pcm16.len());
                if payload.len() <= remaining {
                    active.pcm16.extend_from_slice(payload);
                } else {
                    if remaining > 0 {
                        active.pcm16.extend_from_slice(&payload[..remaining]);
                    }
                    let overflow = payload.len() - remaining;
                    self.audio_overflow_bytes += overflow as u64;
                    self.audio_dropped_overflow += 1;
                    self.audio_dropped += 1;
                }
            }
            AudioCodec::WebmOpus => {
                // Typed unsupported for the bridge: keep metadata only, never the bytes.
                self.audio_unsupported_chunks += 1;
            }
        }
    }

    /// Finalize the device's open utterance (`voice_stop`) into the bounded ring.
    /// Returns the finalized utterance when one was retained. An empty utterance is
    /// dropped and counted; the oldest finalized utterance is evicted (counted) when the
    /// ring exceeds 8 utterances or 16 MiB of retained PCM16 bytes.
    pub fn audio_voice_stop(&mut self, device_id: &str) -> Option<Utterance> {
        let Some(active) = self.active_utterances.remove(device_id) else {
            return None;
        };
        let (codec, sample_rate, duration_ms, pcm16) = match active.effective_codec() {
            Some(0) => {
                if active.pcm16.is_empty() {
                    self.audio_dropped += 1;
                    self.audio_dropped_empty += 1;
                    return None;
                }
                let duration_ms = ((active.pcm16.len() as u64) * 1000)
                    / ((PCM16_SAMPLE_RATE as u64) * 2);
                (0u8, PCM16_SAMPLE_RATE, duration_ms, active.pcm16)
            }
            Some(1) => {
                self.audio_codec1_utterances += 1;
                (1u8, 0u32, 0u64, Vec::new())
            }
            _ => {
                // voice_start without any audio chunk: nothing to deliver.
                self.audio_dropped += 1;
                self.audio_dropped_empty += 1;
                return None;
            }
        };
        let id = self.next_utterance_id;
        self.next_utterance_id = self.next_utterance_id.saturating_add(1);
        let utterance = Utterance {
            id,
            device: active.device,
            codec,
            sample_rate,
            duration_ms,
            pcm16,
            created_seq: active.created_seq,
        };
        self.audio_bytes += utterance.pcm16.len();
        self.utterances.push_back(utterance.clone());
        self.audio_finalized += 1;
        while self.utterances.len() > MAX_AUDIO_UTTERANCES
            || self.audio_bytes > MAX_AUDIO_RING_BYTES
        {
            let Some(old) = self.utterances.pop_front() else {
                break;
            };
            if old.id == utterance.id {
                // A single utterance larger than the whole ring is never retained.
                self.audio_bytes = self.audio_bytes.saturating_sub(old.pcm16.len());
                self.audio_dropped += 1;
                self.audio_evicted += 1;
                return None;
            }
            self.audio_bytes = self.audio_bytes.saturating_sub(old.pcm16.len());
            self.audio_dropped += 1;
            self.audio_evicted += 1;
        }
        Some(utterance)
    }

    /// Discard an open partial utterance (socket disconnect, error, revoke) and count it.
    /// Returns true when a partial was discarded.
    pub fn audio_discard_partial(&mut self, device_id: &str) -> bool {
        if self.active_utterances.remove(device_id).is_some() {
            self.audio_dropped += 1;
            self.audio_partial_discarded += 1;
            true
        } else {
            false
        }
    }

    /// Non-consuming query of finalized utterances with `id > after`, oldest first, up
    /// to `limit`. `next_after` is the last returned id (or `after` when none matched).
    pub fn audio_query_after(&self, after: u64, limit: usize) -> AudioResponse {
        let selected: Vec<&Utterance> = self
            .utterances
            .iter()
            .filter(|u| u.id > after)
            .take(limit)
            .collect();
        let next_after = selected.last().map(|u| u.id).unwrap_or(after);
        AudioResponse {
            schema: PHONE_AUDIO_SCHEMA,
            utterances: selected.into_iter().map(AudioUtteranceJson::from).collect(),
            dropped: self.audio_dropped,
            next_after,
        }
    }

    /// Non-consuming latest utterance (`GET /api/interface/audio/latest`), in the same
    /// `scarpa.phone.audio/1` envelope with at most one utterance.
    pub fn audio_query_latest(&self) -> AudioResponse {
        match self.utterances.back() {
            Some(u) => AudioResponse {
                schema: PHONE_AUDIO_SCHEMA,
                utterances: vec![AudioUtteranceJson::from(u)],
                dropped: self.audio_dropped,
                next_after: u.id,
            },
            None => AudioResponse {
                schema: PHONE_AUDIO_SCHEMA,
                utterances: Vec::new(),
                dropped: self.audio_dropped,
                next_after: 0,
            },
        }
    }

    pub fn audio_status(&self) -> InterfaceAudioStatus {
        InterfaceAudioStatus {
            utterances: self.utterances.len(),
            retained_bytes: self.audio_bytes,
            max_utterances: MAX_AUDIO_UTTERANCES,
            max_bytes: MAX_AUDIO_RING_BYTES,
            max_utterance_bytes: MAX_UTTERANCE_BYTES,
            max_utterance_duration_ms: MAX_UTTERANCE_DURATION_MS,
            max_utterance_pcm_bytes: MAX_UTTERANCE_PCM_BYTES,
            last_id: self.next_utterance_id.saturating_sub(1),
            next_id: self.next_utterance_id,
            finalized: self.audio_finalized,
            dropped: self.audio_dropped,
            evicted: self.audio_evicted,
            partial_discarded: self.audio_partial_discarded,
            dropped_no_start: self.audio_dropped_no_start,
            dropped_overflow: self.audio_dropped_overflow,
            dropped_codec_mismatch: self.audio_dropped_codec_mismatch,
            dropped_empty: self.audio_dropped_empty,
            overflow_bytes: self.audio_overflow_bytes,
            unsupported_codec_chunks: self.audio_unsupported_chunks,
            codec1_utterances: self.audio_codec1_utterances,
            active_partials: self.active_utterances.len(),
        }
    }

    /// Record the first decision for a proposal id. Returns `false` when a decision was
    /// already recorded (the caller answers `already_decided`). Bounded FIFO eviction.
    pub fn record_decision(&mut self, id: &str, decision: Decision) -> bool {
        if self.decided.contains_key(id) {
            return false;
        }
        self.decided.insert(id.to_string(), decision);
        self.decided_order.push_back(id.to_string());
        while self.decided_order.len() > MAX_DECIDED_PROPOSALS {
            if let Some(old) = self.decided_order.pop_front() {
                self.decided.remove(&old);
            }
        }
        true
    }

    pub fn last_intent_seq(&self) -> u64 {
        self.next_event_seq.saturating_sub(1)
    }

    fn enqueue(
        &mut self,
        at_ms: u64,
        device_id: &str,
        device: &str,
        intent: &PhoneIntent,
    ) -> u64 {
        let seq = self.next_event_seq;
        self.next_event_seq = self.next_event_seq.saturating_add(1);
        while self.events.len() >= MAX_INTERFACE_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(InterfaceEvent::from_intent(
            seq, at_ms, device_id, device, intent,
        ));
        seq
    }
}

/// Outbound TTS audio item for one interface WebSocket's bounded audio queue. Control
/// messages never travel here: state/proposal updates use the coalescing `watch`
/// (`StateBroadcast`), and tts_stop/tts_begin are derived from the stop `watch`
/// (`TtsStopSignal`) + epoch, so a full audio queue can never drop a stop or update.
#[derive(Debug, Clone)]
pub enum InterfaceOut {
    Tts { epoch: u64, bytes: Arc<[u8]> },
}

/// Per-phone TTS audio sink: bounded channel + queued-byte accounting.
#[derive(Debug, Clone)]
pub struct InterfaceSink {
    pub tx: mpsc::Sender<InterfaceOut>,
    pub queued_tts_bytes: Arc<AtomicUsize>,
}

/// Lock-protected queued TTS byte accounting shared by every interface sink.
/// Reserving a frame's bytes, releasing them on dequeue/failure, and removing a sink on
/// unregister all happen under this one mutex, so a concurrent unregister can never race
/// a cloned sink's reservation (no leaked bytes in the aggregate counter, no double
/// subtract, and no underflow of the per-phone counter).
#[derive(Debug, Default)]
pub struct TtsBudget {
    total: usize,
    /// Queued bytes per registered sink, keyed by its counter `Arc` address. An
    /// unregistered sink is removed; later reservations/releases from a stale clone
    /// are no-ops.
    by_sink: HashMap<usize, usize>,
}

impl TtsBudget {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn total(&self) -> usize {
        self.total
    }
}

fn tts_counter_key(counter: &Arc<AtomicUsize>) -> usize {
    Arc::as_ptr(counter) as usize
}

/// Remove `counter` from the budget and return its remaining bytes to the aggregate.
/// Caller holds the `TtsBudget` mutex.
fn release_sink_budget(budget: &mut TtsBudget, counter: &Arc<AtomicUsize>) {
    let key = tts_counter_key(counter);
    if let Some(remaining) = budget.by_sink.remove(&key) {
        budget.total = budget.total.saturating_sub(remaining);
    }
    counter.store(0, Ordering::Release);
}

/// One accepted state snapshot plus the proposal updates derived from it, delivered in
/// order (`state` first, then its `proposal_update`s) through the coalescing watch.
#[derive(Debug, Clone)]
pub struct StateBroadcast {
    pub text: Arc<String>,
    pub seq: u64,
    pub updates: Vec<(String, ProposalState)>,
}

/// Reliable TTS stop signal delivered through a coalescing watch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtsStopSignal {
    pub epoch: u64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishOutcome {
    pub seq: u64,
    pub duplicate: bool,
    pub broadcast: usize,
    pub proposal_updates: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntentAck {
    Queued { seq: u64, kind: &'static str },
    AlreadyDecided { kind: &'static str, id: String },
}

// ---------------------------------------------------------------------------
// RelayState bridge operations
// ---------------------------------------------------------------------------

fn bridge_lock(
    state: &RelayState,
) -> Result<std::sync::MutexGuard<'_, InterfaceBridge>, RelayError> {
    state.inner.interface.lock().map_err(|_| RelayError::Io {
        context: "relay-state".to_string(),
        reason: "interface lock poisoned".to_string(),
    })
}

impl RelayState {
    pub fn subscribe_interface_state(
        &self,
    ) -> tokio::sync::watch::Receiver<Option<Arc<StateBroadcast>>> {
        self.inner.interface_state_tx.subscribe()
    }

    pub fn subscribe_tts_stop(
        &self,
    ) -> tokio::sync::watch::Receiver<Option<TtsStopSignal>> {
        self.inner.tts_stop_tx.subscribe()
    }

    /// Register an interface device's bounded TTS audio queue. Returns the receiver and
    /// the observable per-phone queued-bytes counter (updated under the budget lock as
    /// frames are queued, released on dequeue/failure, and zeroed on unregister).
    pub fn interface_out_register(
        &self,
        device_id: &str,
    ) -> (mpsc::Receiver<InterfaceOut>, Arc<AtomicUsize>) {
        let (tx, rx) = mpsc::channel(INTERFACE_OUT_CHANNEL);
        let queued = Arc::new(AtomicUsize::new(0));
        // Lock order everywhere: interface_tx -> tts_budget.
        if let Ok(mut map) = self.inner.interface_tx.lock() {
            if let Ok(mut budget) = self.inner.tts_budget.lock() {
                let sink = InterfaceSink {
                    tx,
                    queued_tts_bytes: queued.clone(),
                };
                if let Some(old) = map.insert(device_id.to_string(), sink) {
                    // Replacing a registration releases the previous sink's budget too.
                    release_sink_budget(&mut budget, &old.queued_tts_bytes);
                }
                budget.by_sink.insert(tts_counter_key(&queued), 0);
            }
        }
        (rx, queued)
    }

    pub fn interface_out_unregister(&self, device_id: &str) {
        // Lock order everywhere: interface_tx -> tts_budget.
        if let Ok(mut map) = self.inner.interface_tx.lock() {
            if let Some(sink) = map.remove(device_id) {
                // Frames still queued for a vanished phone are no longer retained:
                // release their budget atomically under the accounting lock. Any
                // concurrent stale-sink reserve/release sees no entry and is a no-op.
                if let Ok(mut budget) = self.inner.tts_budget.lock() {
                    release_sink_budget(&mut budget, &sink.queued_tts_bytes);
                } else {
                    sink.queued_tts_bytes.store(0, Ordering::Release);
                }
            }
        }
    }

    /// Reserve `len` bytes of queued TTS budget for `counter` (aggregate + per-phone
    /// caps checked together under the accounting mutex). Returns false when the sink
    /// was unregistered or a cap would be exceeded.
    fn interface_tts_reserve(&self, counter: &Arc<AtomicUsize>, len: usize) -> bool {
        let Ok(mut budget) = self.inner.tts_budget.lock() else {
            return false;
        };
        let key = tts_counter_key(counter);
        let Some(&current) = budget.by_sink.get(&key) else {
            return false;
        };
        if budget.total.saturating_add(len) > MAX_TTS_QUEUED_BYTES_TOTAL {
            return false;
        }
        if current.saturating_add(len) > MAX_TTS_QUEUED_BYTES_PER_PHONE {
            return false;
        }
        let next = current + len;
        budget.by_sink.insert(key, next);
        budget.total += len;
        counter.store(next, Ordering::Release);
        true
    }

    /// Release `len` queued bytes for `counter` (frame dequeued by the interface task
    /// or a failed `try_send`). No-op for a stale counter whose sink was already
    /// unregistered (unregister returned its remaining bytes once).
    pub fn interface_tts_release_queued(&self, counter: &Arc<AtomicUsize>, len: usize) {
        let Ok(mut budget) = self.inner.tts_budget.lock() else {
            return;
        };
        let key = tts_counter_key(counter);
        if let Some(&current) = budget.by_sink.get(&key) {
            let dec = current.min(len);
            let next = current - dec;
            budget.by_sink.insert(key, next);
            budget.total = budget.total.saturating_sub(dec);
            counter.store(next, Ordering::Release);
        }
    }

    fn interface_sinks(&self) -> Vec<InterfaceSink> {
        match self.inner.interface_tx.lock() {
            Ok(map) => map.values().cloned().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn interface_phone_count(&self) -> usize {
        self.inner
            .interface_tx
            .lock()
            .map(|m| m.len())
            .unwrap_or(0)
    }

    /// Publish a validated `scarpa.phone/1` snapshot. `seq` must strictly exceed the
    /// last accepted seq; an identical retransmit of the last seq is an idempotent
    /// duplicate (not rebroadcast); older seq or same seq with different content is
    /// refused `StaleState` (409).
    pub fn publish_interface_state(
        &self,
        state: InterfaceState,
        _now_ms: u64,
    ) -> Result<PublishOutcome, RelayError> {
        state.validate()?;
        let mut updates: Vec<(String, ProposalState)> = Vec::new();
        let mut stop_signal: Option<TtsStopSignal> = None;
        let seq = state.seq;
        {
            let mut bridge = bridge_lock(self)?;
            if let Some(prev) = &bridge.latest {
                if seq < prev.seq {
                    return Err(RelayError::StaleState {
                        got: seq,
                        last: prev.seq,
                    });
                }
                if seq == prev.seq {
                    if **prev == state {
                        return Ok(PublishOutcome {
                            seq,
                            duplicate: true,
                            broadcast: 0,
                            proposal_updates: 0,
                        });
                    }
                    return Err(RelayError::StaleState {
                        got: seq,
                        last: prev.seq,
                    });
                }
                let prev_states: HashMap<&str, ProposalState> = prev
                    .proposals
                    .iter()
                    .map(|p| (p.id.as_str(), p.state))
                    .collect();
                for p in &state.proposals {
                    if let Some(old) = prev_states.get(p.id.as_str()) {
                        if *old != p.state {
                            updates.push((p.id.clone(), p.state));
                        }
                    }
                }
            }
            // Any state with tts.speaking=false stops active TTS (even the first snapshot).
            if !state.tts.speaking {
                if bridge.tts_active || bridge.tts_started {
                    stop_signal = Some(TtsStopSignal {
                        epoch: bridge.tts_epoch,
                        reason: "state".to_string(),
                    });
                }
                bridge.tts_active = false;
                bridge.tts_started = false;
            } else {
                bridge.tts_active = true;
            }
            for p in &state.proposals {
                match p.state {
                    ProposalState::Accepted => {
                        bridge.record_decision(&p.id, Decision::DesktopAccepted);
                    }
                    ProposalState::Rejected => {
                        bridge.record_decision(&p.id, Decision::DesktopRejected);
                    }
                    ProposalState::Pending => {}
                }
            }
            bridge.states_published += 1;
            bridge.last_state_seq = seq;
            let text = Arc::new(state_envelope_json(&state));
            bridge.latest = Some(Arc::new(state));
            // `send_replace` stores the broadcast even when no phone is connected yet, so
            // a phone that joins later receives the latest state immediately. The state
            // snapshot and its proposal updates share one ordered watch value; TTS audio
            // backpressure can never delay or drop them.
            self.inner
                .interface_state_tx
                .send_replace(Some(Arc::new(StateBroadcast {
                    text,
                    seq,
                    updates: updates.clone(),
                })));
        }
        if let Some(signal) = stop_signal {
            self.inner.tts_stop_tx.send_replace(Some(signal));
        }
        let phones = self.interface_phone_count();
        Ok(PublishOutcome {
            seq,
            duplicate: false,
            broadcast: phones,
            proposal_updates: updates.len(),
        })
    }

    /// Queue a phone intent (or answer `already_decided` for a duplicate proposal
    /// action). `Ping` must be handled by the caller (answered with `pong`, not queued).
    pub fn submit_interface_intent(
        &self,
        device_id: &str,
        device_name: &str,
        intent: &PhoneIntent,
        now_ms: u64,
    ) -> Result<IntentAck, RelayError> {
        intent.validate()?;
        let kind = intent.kind();
        let mut bridge = bridge_lock(self)?;
        match intent {
            PhoneIntent::ProposalAccept { id } => {
                if !bridge.record_decision(id, Decision::PhoneAccept) {
                    bridge.duplicates_rejected += 1;
                    return Ok(IntentAck::AlreadyDecided {
                        kind,
                        id: id.clone(),
                    });
                }
                let seq = bridge.enqueue(now_ms, device_id, device_name, intent);
                Ok(IntentAck::Queued { seq, kind })
            }
            PhoneIntent::ProposalReject { id } => {
                if !bridge.record_decision(id, Decision::PhoneReject) {
                    bridge.duplicates_rejected += 1;
                    return Ok(IntentAck::AlreadyDecided {
                        kind,
                        id: id.clone(),
                    });
                }
                let seq = bridge.enqueue(now_ms, device_id, device_name, intent);
                Ok(IntentAck::Queued { seq, kind })
            }
            PhoneIntent::ProposalEdit { id, .. } => {
                if !bridge.record_decision(id, Decision::PhoneEdit) {
                    bridge.duplicates_rejected += 1;
                    return Ok(IntentAck::AlreadyDecided {
                        kind,
                        id: id.clone(),
                    });
                }
                let seq = bridge.enqueue(now_ms, device_id, device_name, intent);
                Ok(IntentAck::Queued { seq, kind })
            }
            PhoneIntent::Ping => Err(RelayError::BadIntent(
                "ping is answered directly and is not queued".to_string(),
            )),
            _ => {
                let seq = bridge.enqueue(now_ms, device_id, device_name, intent);
                Ok(IntentAck::Queued { seq, kind })
            }
        }
    }

    /// Queued intents/events with `seq > after`, oldest first, up to `limit`.
    pub fn interface_events_after(&self, after: u64, limit: usize) -> Vec<InterfaceEvent> {
        match bridge_lock(self) {
            Ok(bridge) => bridge
                .events
                .iter()
                .filter(|e| e.seq > after)
                .take(limit)
                .cloned()
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    // ---- Phone push-to-talk audio utterance queue ----

    pub fn interface_audio_voice_start(
        &self,
        device_id: &str,
        device_name: &str,
        created_seq: u64,
    ) {
        if let Ok(mut bridge) = bridge_lock(self) {
            bridge.audio_voice_start(device_id, device_name, created_seq);
        }
    }

    pub fn interface_audio_chunk(&self, device_id: &str, codec: AudioCodec, payload: &[u8]) {
        if let Ok(mut bridge) = bridge_lock(self) {
            bridge.audio_chunk(device_id, codec, payload);
        }
    }

    pub fn interface_audio_voice_stop(&self, device_id: &str) -> Option<Utterance> {
        match bridge_lock(self) {
            Ok(mut bridge) => bridge.audio_voice_stop(device_id),
            Err(_) => None,
        }
    }

    pub fn interface_audio_discard_partial(&self, device_id: &str) -> bool {
        match bridge_lock(self) {
            Ok(mut bridge) => bridge.audio_discard_partial(device_id),
            Err(_) => false,
        }
    }

    /// `GET /api/interface/audio?after=<id>&limit=<n>` — non-consuming.
    pub fn interface_audio_after(&self, after: u64, limit: usize) -> AudioResponse {
        match bridge_lock(self) {
            Ok(bridge) => bridge.audio_query_after(after, limit),
            Err(_) => AudioResponse {
                schema: PHONE_AUDIO_SCHEMA,
                utterances: Vec::new(),
                dropped: 0,
                next_after: after,
            },
        }
    }

    /// `GET /api/interface/audio/latest` — non-consuming.
    pub fn interface_audio_latest(&self) -> AudioResponse {
        match bridge_lock(self) {
            Ok(bridge) => bridge.audio_query_latest(),
            Err(_) => AudioResponse {
                schema: PHONE_AUDIO_SCHEMA,
                utterances: Vec::new(),
                dropped: 0,
                next_after: 0,
            },
        }
    }

    // ---- TTS ----

    /// Forward one or more validated TTS chunks as `SCV1` frames to every connected
    /// interface phone. Relay assigns the `SCV1` seq (starting at 1). Live only: when no
    /// phone is connected the chunks are counted as dropped, never queued.
    pub fn interface_say(
        &self,
        chunks: Vec<TtsChunkInput>,
        now_us: u64,
    ) -> Result<TtsOutcome, RelayError> {
        if chunks.is_empty() {
            return Err(RelayError::InvalidTts("no audio chunks".to_string()));
        }
        if chunks.len() > MAX_TTS_CHUNKS_PER_REQUEST {
            return Err(RelayError::InvalidTts(format!(
                "too many chunks ({}, max {MAX_TTS_CHUNKS_PER_REQUEST})",
                chunks.len()
            )));
        }
        let mut total = 0usize;
        for c in &chunks {
            validate_tts_payload(c.codec, c.sample_rate, c.payload.len())?;
            total = total.saturating_add(c.payload.len());
        }
        if total > MAX_TTS_TOTAL_PAYLOAD {
            return Err(RelayError::TtsTooLarge {
                len: total,
                cap: MAX_TTS_TOTAL_PAYLOAD,
            });
        }
        let mut frames: Vec<(u32, u64, Arc<[u8]>)> = Vec::with_capacity(chunks.len());
        let epoch;
        {
            let mut bridge = bridge_lock(self)?;
            // A new speech session starts whenever audio is pushed while no speech is
            // active/started; it gets a new epoch. Every `SCV1` frame of the session is
            // tagged with it so tasks can order `tts_begin`/`tts_stop` against audio.
            if !bridge.tts_active || !bridge.tts_started {
                bridge.tts_epoch = bridge.tts_epoch.wrapping_add(1);
                if bridge.tts_epoch == 0 {
                    bridge.tts_epoch = 1;
                }
                bridge.tts_started = true;
            }
            bridge.tts_active = true;
            epoch = bridge.tts_epoch;
            for c in &chunks {
                let seq = bridge.next_tts_seq;
                let next = seq.wrapping_add(1);
                bridge.next_tts_seq = if next == 0 { 1 } else { next };
                let frame = encode_scv1(
                    Scv1Header {
                        seq,
                        timestamp_us: c.timestamp_us.unwrap_or(now_us),
                        codec: c.codec,
                        sample_rate: c.sample_rate,
                        payload_len: c.payload.len() as u32,
                    },
                    &c.payload,
                )?;
                bridge.tts_chunks_sent += 1;
                frames.push((seq, epoch, Arc::from(frame)));
            }
        }
        let sinks = self.interface_sinks();
        let phones = sinks.len();
        let mut queued = 0usize;
        let mut dropped = 0usize;
        for (_, frame_epoch, frame) in &frames {
            let len = frame.len();
            for sink in &sinks {
                // Reserve aggregate + per-phone budget atomically under the accounting
                // lock; a sink unregistered concurrently refuses here without sending.
                if !self.interface_tts_reserve(&sink.queued_tts_bytes, len) {
                    dropped += 1;
                    continue;
                }
                match sink.tx.try_send(InterfaceOut::Tts {
                    epoch: *frame_epoch,
                    bytes: frame.clone(),
                }) {
                    Ok(()) => queued += 1,
                    Err(_) => {
                        self.interface_tts_release_queued(&sink.queued_tts_bytes, len);
                        dropped += 1;
                    }
                }
            }
        }
        if dropped > 0 {
            if let Ok(mut bridge) = bridge_lock(self) {
                bridge.tts_dropped += dropped as u64;
            }
        }
        Ok(TtsOutcome {
            chunks: chunks.len(),
            seqs: frames.iter().map(|(s, _, _)| *s).collect(),
            epoch,
            phones,
            queued,
            dropped,
            speaking: true,
        })
    }

    /// Stop TTS on every phone. The stop is delivered through a coalescing watch
    /// (`TtsStopSignal`), never through the bounded TTS audio queue, so it cannot be
    /// dropped when a phone's audio queue is full. Interface tasks process it before
    /// any further audio frames, skip queued frames of the stopped epoch and emit
    /// `tts_stop {reason, epoch}`; a later `say` starts a new epoch with `tts_begin`.
    /// Returns the number of connected phones the stop signal reaches.
    pub fn interface_tts_stop(&self, reason: &str) -> usize {
        let signal = match bridge_lock(self) {
            Ok(mut bridge) => {
                let epoch = bridge.tts_epoch;
                bridge.tts_active = false;
                bridge.tts_started = false;
                TtsStopSignal {
                    epoch,
                    reason: reason.to_string(),
                }
            }
            Err(_) => return 0,
        };
        self.inner.tts_stop_tx.send_replace(Some(signal));
        self.interface_phone_count()
    }

    pub fn interface_status(&self) -> InterfaceStatusReport {
        let now = std::time::Instant::now();
        // Read per-device and aggregate queued bytes under the same lock order used by
        // register/unregister so the reported sum matches the aggregate snapshot.
        let (queued_by_device, queued_bytes_total) = match self.inner.interface_tx.lock() {
            Ok(map) => match self.inner.tts_budget.lock() {
                Ok(budget) => {
                    let by_device = map
                        .iter()
                        .map(|(id, sink)| {
                            let key = tts_counter_key(&sink.queued_tts_bytes);
                            (id.clone(), budget.by_sink.get(&key).copied().unwrap_or(0))
                        })
                        .collect();
                    (by_device, budget.total)
                }
                Err(_) => (
                    map.iter()
                        .map(|(id, sink)| {
                            (id.clone(), sink.queued_tts_bytes.load(Ordering::Acquire))
                        })
                        .collect(),
                    0,
                ),
            },
            Err(_) => (
                HashMap::new(),
                self.inner.tts_budget.lock().map(|b| b.total).unwrap_or(0),
            ),
        };
        let phones: Vec<InterfacePhoneStatus> = match self.registry_lock() {
            Ok(reg) => reg
                .devices()
                .iter()
                .filter(|d| d.role == Role::Interface && d.connected)
                .map(|d| InterfacePhoneStatus {
                    device_id: d.id.clone(),
                    name: d.name.clone(),
                    remote: d.remote.clone(),
                    connected_at_ms: d.connected_at_ms,
                    last_audio_ms: d.last_audio_ms,
                    audio_chunks: d.audio_chunks,
                    audio_bytes: d.audio_bytes,
                    streaming: d.streaming_at(now),
                    tts_queued_bytes: queued_by_device.get(&d.id).copied().unwrap_or(0),
                })
                .collect(),
            Err(_) => Vec::new(),
        };
        match bridge_lock(self) {
            Ok(bridge) => {
                let tts_last = if bridge.next_tts_seq == 1 {
                    0
                } else {
                    bridge.next_tts_seq - 1
                };
                InterfaceStatusReport {
                    schema: INTERFACE_STATUS_SCHEMA,
                    connected_phones: phones.len(),
                    phones,
                    last_state_seq: bridge.last_state_seq,
                    state_published: bridge.latest.is_some(),
                    last_intent_seq: bridge.last_intent_seq(),
                    queued_events: bridge.events.len(),
                    oldest_event_seq: bridge.events.front().map(|e| e.seq),
                    decided_proposals: bridge.decided.len(),
                    duplicates_rejected: bridge.duplicates_rejected,
                    tts: InterfaceTtsStatus {
                        speaking: bridge.tts_active || bridge.tts_started,
                        epoch: bridge.tts_epoch,
                        last_seq: tts_last,
                        chunks_sent: bridge.tts_chunks_sent,
                        dropped: bridge.tts_dropped,
                        queued_bytes_total,
                        max_queued_bytes_per_phone: MAX_TTS_QUEUED_BYTES_PER_PHONE,
                        max_queued_bytes_total: MAX_TTS_QUEUED_BYTES_TOTAL,
                    },
                    audio: bridge.audio_status(),
                }
            }
            Err(_) => InterfaceStatusReport {
                schema: INTERFACE_STATUS_SCHEMA,
                connected_phones: 0,
                phones: Vec::new(),
                last_state_seq: 0,
                state_published: false,
                last_intent_seq: 0,
                queued_events: 0,
                oldest_event_seq: None,
                decided_proposals: 0,
                duplicates_rejected: 0,
                tts: InterfaceTtsStatus {
                    speaking: false,
                    epoch: 0,
                    last_seq: 0,
                    chunks_sent: 0,
                    dropped: 0,
                    queued_bytes_total: 0,
                    max_queued_bytes_per_phone: MAX_TTS_QUEUED_BYTES_PER_PHONE,
                    max_queued_bytes_total: MAX_TTS_QUEUED_BYTES_TOTAL,
                },
                audio: InterfaceAudioStatus {
                    max_utterances: MAX_AUDIO_UTTERANCES,
                    max_bytes: MAX_AUDIO_RING_BYTES,
                    max_utterance_bytes: MAX_UTTERANCE_BYTES,
                    max_utterance_duration_ms: MAX_UTTERANCE_DURATION_MS,
                    max_utterance_pcm_bytes: MAX_UTTERANCE_PCM_BYTES,
                    next_id: 1,
                    ..InterfaceAudioStatus::default()
                },
            },
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct InterfacePhoneStatus {
    pub device_id: String,
    pub name: String,
    pub remote: String,
    pub connected_at_ms: u64,
    pub last_audio_ms: Option<u64>,
    pub audio_chunks: u64,
    pub audio_bytes: u64,
    pub streaming: bool,
    /// Bytes of TTS frames queued (not yet written to the socket) for this phone.
    pub tts_queued_bytes: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct InterfaceTtsStatus {
    pub speaking: bool,
    /// Current speech-session epoch (0 before the first `say`; increments per session).
    pub epoch: u64,
    pub last_seq: u32,
    pub chunks_sent: u64,
    pub dropped: u64,
    pub queued_bytes_total: usize,
    pub max_queued_bytes_per_phone: usize,
    pub max_queued_bytes_total: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct InterfaceStatusReport {
    pub schema: &'static str,
    pub connected_phones: usize,
    pub phones: Vec<InterfacePhoneStatus>,
    pub last_state_seq: u64,
    pub state_published: bool,
    pub last_intent_seq: u64,
    pub queued_events: usize,
    pub oldest_event_seq: Option<u64>,
    pub decided_proposals: usize,
    pub duplicates_rejected: u64,
    pub tts: InterfaceTtsStatus,
    pub audio: InterfaceAudioStatus,
}

// ---------------------------------------------------------------------------
// TTS request parsing (`POST /api/interface/say`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct TtsChunkInput {
    pub codec: TtsCodec,
    pub sample_rate: u32,
    pub timestamp_us: Option<u64>,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TtsOutcome {
    pub chunks: usize,
    pub seqs: Vec<u32>,
    pub epoch: u64,
    pub phones: usize,
    pub queued: usize,
    pub dropped: usize,
    pub speaking: bool,
}

fn validate_tts_payload(codec: TtsCodec, sample_rate: u32, len: usize) -> Result<(), RelayError> {
    if !(MIN_TTS_SAMPLE_RATE..=MAX_TTS_SAMPLE_RATE).contains(&sample_rate) {
        return Err(RelayError::InvalidSampleRate(sample_rate));
    }
    if len == 0 {
        return Err(RelayError::InvalidTts("audio chunk is empty".to_string()));
    }
    if len > MAX_TTS_BYTES {
        return Err(RelayError::TtsTooLarge {
            len,
            cap: MAX_TTS_BYTES,
        });
    }
    if codec == TtsCodec::Pcm16 && len % 2 != 0 {
        return Err(RelayError::InvalidTts(format!(
            "PCM16 payload must have an even byte length, got {len}"
        )));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum CodecSpec {
    Name(String),
    Num(u8),
}

fn codec_from_spec(spec: Option<&CodecSpec>, default: TtsCodec) -> Result<TtsCodec, RelayError> {
    match spec {
        None => Ok(default),
        Some(CodecSpec::Num(0)) => Ok(TtsCodec::Pcm16),
        Some(CodecSpec::Num(1)) => Ok(TtsCodec::Opus),
        Some(CodecSpec::Num(n)) => Err(RelayError::UnsupportedCodec(*n)),
        Some(CodecSpec::Name(name)) => match name.to_ascii_lowercase().as_str() {
            "pcm16" | "pcm" | "pcm16_16k" => Ok(TtsCodec::Pcm16),
            "opus" => Ok(TtsCodec::Opus),
            other => Err(RelayError::InvalidTts(format!(
                "unknown codec {other:?} (expected pcm16 or opus)"
            ))),
        },
    }
}

fn codec_from_query(s: Option<&String>) -> Result<TtsCodec, RelayError> {
    match s {
        None => Ok(TtsCodec::Pcm16),
        Some(v) => match v.to_ascii_lowercase().as_str() {
            "pcm16" | "pcm" | "0" => Ok(TtsCodec::Pcm16),
            "opus" | "1" => Ok(TtsCodec::Opus),
            other => Err(RelayError::InvalidTts(format!(
                "unknown codec {other:?} (expected pcm16 or opus)"
            ))),
        },
    }
}

fn decode_base64(s: &str) -> Result<Vec<u8>, RelayError> {
    let trimmed = s.trim();
    base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(trimmed))
        .map_err(|_| RelayError::InvalidTts("audio_base64 is not valid base64".to_string()))
}

#[derive(Debug, Deserialize)]
struct SayChunkJson {
    audio_base64: String,
    #[serde(default)]
    codec: Option<CodecSpec>,
    #[serde(default)]
    sample_rate: Option<u32>,
    #[serde(default)]
    timestamp_us: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct SayRequestJson {
    #[serde(default)]
    chunks: Option<Vec<SayChunkJson>>,
    #[serde(default)]
    audio_base64: Option<String>,
    #[serde(default)]
    codec: Option<CodecSpec>,
    #[serde(default)]
    sample_rate: Option<u32>,
    #[serde(default)]
    timestamp_us: Option<u64>,
}

/// Parse a `POST /api/interface/say` request: JSON (`audio_base64` or `chunks` with
/// `codec`, `sample_rate`, optional `timestamp_us`) or raw binary audio with query
/// parameters `codec`, `sample_rate`, optional `timestamp_us`.
pub fn parse_say_request(
    content_type: Option<&str>,
    query: &HashMap<String, String>,
    body: &[u8],
) -> Result<Vec<TtsChunkInput>, RelayError> {
    if body.is_empty() {
        return Err(RelayError::InvalidTts("empty request body".to_string()));
    }
    if body.len() > MAX_TTS_BODY_BYTES {
        return Err(RelayError::TtsTooLarge {
            len: body.len(),
            cap: MAX_TTS_BODY_BYTES,
        });
    }
    let media_type = content_type
        .map(|c| c.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
        .unwrap_or_default();
    let looks_json = media_type == "application/json"
        || (media_type.is_empty() && body.first() == Some(&b'{'));
    if !looks_json {
        let codec = codec_from_query(query.get("codec"))?;
        let sample_rate = match query.get("sample_rate") {
            None => 16000u32,
            Some(v) => v
                .parse::<u32>()
                .map_err(|_| RelayError::InvalidTts(format!("sample_rate is not a number: {v:?}")))?,
        };
        let timestamp_us = match query.get("timestamp_us") {
            None => None,
            Some(v) => Some(
                v.parse::<u64>()
                    .map_err(|_| RelayError::InvalidTts(format!("timestamp_us is not a number: {v:?}")))?,
            ),
        };
        validate_tts_payload(codec, sample_rate, body.len())?;
        return Ok(vec![TtsChunkInput {
            codec,
            sample_rate,
            timestamp_us,
            payload: body.to_vec(),
        }]);
    }

    let req: SayRequestJson = serde_json::from_slice(body)
        .map_err(|e| RelayError::InvalidTts(format!("malformed JSON: {e}")))?;
    let mut chunks = Vec::new();
    let mut total = 0usize;
    match &req.chunks {
        Some(list) => {
            if list.is_empty() {
                return Err(RelayError::InvalidTts("chunks is empty".to_string()));
            }
            if list.len() > MAX_TTS_CHUNKS_PER_REQUEST {
                return Err(RelayError::InvalidTts(format!(
                    "too many chunks ({}, max {MAX_TTS_CHUNKS_PER_REQUEST})",
                    list.len()
                )));
            }
            for item in list {
                let codec = codec_from_spec(
                    item.codec.as_ref().or(req.codec.as_ref()),
                    TtsCodec::Pcm16,
                )?;
                let sample_rate = item.sample_rate.or(req.sample_rate).unwrap_or(16000);
                let timestamp_us = item.timestamp_us.or(req.timestamp_us);
                let payload = decode_base64(&item.audio_base64)?;
                validate_tts_payload(codec, sample_rate, payload.len())?;
                total = total.saturating_add(payload.len());
                if total > MAX_TTS_TOTAL_PAYLOAD {
                    return Err(RelayError::TtsTooLarge {
                        len: total,
                        cap: MAX_TTS_TOTAL_PAYLOAD,
                    });
                }
                chunks.push(TtsChunkInput {
                    codec,
                    sample_rate,
                    timestamp_us,
                    payload,
                });
            }
        }
        None => {
            let b64 = req.audio_base64.as_deref().ok_or_else(|| {
                RelayError::InvalidTts(
                    "audio_base64 is required (or pass a chunks array)".to_string(),
                )
            })?;
            let codec = codec_from_spec(req.codec.as_ref(), TtsCodec::Pcm16)?;
            let sample_rate = req.sample_rate.unwrap_or(16000);
            let payload = decode_base64(b64)?;
            validate_tts_payload(codec, sample_rate, payload.len())?;
            chunks.push(TtsChunkInput {
                codec,
                sample_rate,
                timestamp_us: req.timestamp_us,
                payload,
            });
        }
    }
    Ok(chunks)
}

pub fn now_unix_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0)
}
