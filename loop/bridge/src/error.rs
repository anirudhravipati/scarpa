//! Typed bridge errors. CLI failures print `scarpa-bridge for <path>: <code>: <reason>`;
//! usage errors print `scarpa-bridge for usage: <reason>` and exit 2.

use serde::{Deserialize, Serialize};
use std::fmt;

pub mod codes {
    pub const USAGE: &str = "Usage";
    pub const IO: &str = "Io";
    pub const PLAN_INVALID: &str = "PlanInvalid";
    pub const UNKNOWN_AGENT: &str = "UnknownAgent";
    pub const LOOP_UNAVAILABLE: &str = "LoopUnavailable";
    pub const PROVIDER_CONFIG: &str = "ProviderConfig";
    pub const RELAY_UNAVAILABLE: &str = "RelayUnavailable";
    pub const RELAY_HTTP: &str = "RelayHttp";
    pub const RELAY_PROTOCOL: &str = "RelayProtocol";
    pub const RELAY_STATE_LOST: &str = "RelayStateLost";
    pub const AGENT_FAILED: &str = "AgentFailed";
    pub const SPEECH_UNAVAILABLE: &str = "SpeechUnavailable";
    pub const SPEECH_FAILED: &str = "SpeechFailed";
    pub const TTS_FAILED: &str = "TtsFailed";
    pub const AUDIO_UNSUPPORTED: &str = "AudioUnsupported";
    pub const AUDIO_INVALID: &str = "AudioInvalid";
    pub const PROPOSAL_FAILED: &str = "ProposalFailed";
    pub const CANCELLED: &str = "Cancelled";
}

/// A typed bridge error with the subject path/URL used by the CLI stderr line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeError {
    pub code: String,
    pub message: String,
    #[serde(skip)]
    pub subject: Option<String>,
}

impl BridgeError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        BridgeError {
            code: code.to_string(),
            message: message.into(),
            subject: None,
        }
    }

    pub fn with_subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(codes::USAGE, message)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new(codes::IO, message)
    }

    pub fn subject_or(&self, fallback: &str) -> String {
        self.subject
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| fallback.to_string())
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "code": self.code, "message": self.message })
    }
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for BridgeError {}

pub type BridgeResult<T> = Result<T, BridgeError>;

impl From<scarpa_agent::AgentError> for BridgeError {
    fn from(e: scarpa_agent::AgentError) -> Self {
        BridgeError::new(e.code.as_str(), e.message)
    }
}

impl From<scarpa_speech::SpeechError> for BridgeError {
    fn from(e: scarpa_speech::SpeechError) -> Self {
        BridgeError::new(codes::SPEECH_FAILED, e.to_string())
    }
}
