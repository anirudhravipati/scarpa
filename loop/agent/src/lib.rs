//! # Scarpa Agent SDK (`scarpa-agent`)
//!
//! Declarative agents (`scarpa.agent/1` JSON specs), one reusable runtime library and a CLI.
//! Agents act only through Scarpa's typed command envelope, deterministic sensors and the
//! permission gate:
//!
//! - [`spec::AgentSpec`] — strict spec loader/validator (unknown keys refused, ids are tokens,
//!   `commit: "auto"` scoped to exact non-destructive allowlist entries, no self-escalation).
//! - [`registry::AgentRegistry`] — built-in agents as data (`loop/agent/agents/*.json`) plus
//!   user directories; duplicate ids refused.
//! - [`session::AgentSession`] — spawn + bounded model/tool loop with budgets, timeout, cancel,
//!   JSONL events and an append-only audit log.
//! - [`provider`] — swappable `ModelProvider` (`MockProvider`, `OpenAiCompatibleProvider`).
//! - [`tools`] — tool surface generated from `scarpa-loop commands --json`, previews, queries,
//!   sensors and the permission gate.
//! - [`proposals`] — pending proposals never write the plan; [`proposals::ProposalStore::accept`]
//!   executes the batch atomically with actor/approver provenance; reject discards.
//! - [`codemode`] — sandboxed Rhai code mode with a small host API and default propose-only
//!   commits; one script call queues at most one proposal batch.
//!
//! This crate is an SDK for the CLI, tests, plugins and the future UI; `main.rs` is a thin
//! wrapper around it.

pub mod audit;
pub mod catalog;
pub mod codemode;
pub mod context;
pub mod error;
pub mod glob;
pub mod loop_cli;
pub mod proposals;
pub mod provider;
pub mod registry;
pub mod sensor;
pub mod session;
pub mod spec;
pub mod tools;
pub mod util;

pub use audit::{AuditDraft, AuditLog, AuditRecord};
pub use catalog::{CommandCatalog, CommandInfo};
pub use context::{build_context, SessionContext, MAX_CONTEXT_BYTES};
pub use error::{codes, AgentError, AgentResult};
pub use loop_cli::{Actor, BatchCommand, LoopCli};
pub use proposals::{
    default_audit_path, default_proposals_path, AcceptOutcome, Proposal, ProposalState,
    ProposalStore, ProposalSummary,
};
pub use provider::{
    ChatMessage, CompletionRequest, CompletionResponse, MockProvider, MockScenario,
    ModelProvider, OpenAiCompatibleProvider, TokenUsage, ToolCall,
};
pub use registry::{AgentDir, AgentRegistry, RegistryOptions};
pub use session::{AgentEvent, AgentSession, RunAcceptance, RunReport, RunSummary, SessionConfig};
pub use spec::{AgentSpec, CommitMode, Permissions};
pub use tools::{build_tool_surface, AgentPolicy, ToolContext, ToolOutcome, ToolSpec};

/// Version read at build time from repository-root `VERSION` (fallback `0.1.0`).
pub const VERSION: &str = env!("SCARPA_VERSION");
/// Compile target triple (e.g. `x86_64-pc-windows-msvc`), baked at build time.
pub const TARGET: &str = env!("SCARPA_TARGET");
