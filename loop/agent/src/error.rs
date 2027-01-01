//! Typed errors shared by the agent SDK and the `scarpa-agent` CLI.
//!
//! Every failure carries a stable machine code and a human message. The CLI prints
//! `scarpa-agent for <path>: <message>` (or exits 2 for usage errors).

use serde::{Deserialize, Serialize};
use std::fmt;

/// Stable error codes used in tool results, proposal refusals and audit records.
pub mod codes {
    pub const INVALID_SPEC: &str = "InvalidSpec";
    pub const DUPLICATE_AGENT: &str = "DuplicateAgent";
    pub const UNKNOWN_AGENT: &str = "UnknownAgent";
    pub const USAGE: &str = "Usage";
    pub const IO: &str = "Io";
    pub const LOOP_UNAVAILABLE: &str = "LoopUnavailable";
    pub const LOOP_FAILED: &str = "LoopFailed";
    pub const UNKNOWN_COMMAND: &str = "UnknownCommand";
    pub const COMMAND_NOT_ALLOWED: &str = "CommandNotAllowed";
    pub const INVALID_ARGS: &str = "InvalidArgs";
    pub const PERMISSION_DENIED: &str = "PermissionDenied";
    pub const STALE_BASE: &str = "StaleBase";
    pub const PROPOSAL_STATE: &str = "ProposalState";
    pub const PROPOSAL_NOT_FOUND: &str = "ProposalNotFound";
    pub const PROPOSAL_INVALID: &str = "ProposalInvalid";
    pub const PROPOSAL_BUSY: &str = "ProposalBusy";
    pub const RUN_FAILED: &str = "RunFailed";
    pub const BUDGET_EXCEEDED: &str = "BudgetExceeded";
    pub const TIMEOUT: &str = "Timeout";
    pub const CANCELLED: &str = "Cancelled";
    pub const SCRIPT_ERROR: &str = "ScriptError";
    pub const PROVIDER_ERROR: &str = "ProviderError";
    pub const PROVIDER_CONFIG: &str = "ProviderConfig";
    pub const PATH_OUTSIDE_WORKSPACE: &str = "PathOutsideWorkspace";
    pub const SENSOR_UNAVAILABLE: &str = "SensorUnavailable";
    pub const SENSOR_FAILED: &str = "SensorFailed";
}

/// A typed agent error. Serialises as `{"code": "...", "message": "..."}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentError {
    pub code: String,
    pub message: String,
}

impl AgentError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        AgentError {
            code: code.to_string(),
            message: message.into(),
        }
    }

    pub fn invalid_spec(message: impl Into<String>) -> Self {
        Self::new(codes::INVALID_SPEC, message)
    }

    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(codes::USAGE, message)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new(codes::IO, message)
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "code": self.code, "message": self.message })
    }
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AgentError {}

pub type AgentResult<T> = Result<T, AgentError>;
