//! `scarpa-bridge` — the Scarpa desktop bridge between the phone interface relay,
//! the agent SDK (proposals/audit), and the local speech pipeline.
//!
//! Normative contract: `docs/paper-loop/phase2-bridge.md`. Build report:
//! `docs/research/phase2-bridge-build.md`.
//!
//! - [`bridge::Bridge`] runs the relay state/intents/audio loop, agent turns, proposal
//!   accept/reject/edit, push-to-talk ASR and TTS.
//! - [`settings`] reads `scarpa.settings/1` with corrupt/missing fallback.
//! - [`state`] mirrors the `scarpa.phone/1` snapshot validation bounds.
//! - [`speech`] wraps `scarpa-speech` mock/real ASR and TTS.
//! - [`audit`] appends the bridge's own JSONL audit.

pub mod audit;
pub mod bridge;
pub mod cli;
pub mod error;
pub mod relay;
pub mod settings;
pub mod speech;
pub mod state;

pub use bridge::{Bridge, BridgeConfig, BridgeConfig as Config, ErrorRow, ProviderChoice};
pub use error::{codes, BridgeError, BridgeResult};
pub use speech::{SpeechMode, TtsMode};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
