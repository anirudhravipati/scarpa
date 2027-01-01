//! `scarpa-relay` — local WiFi device relay for the Scarpa paper loop.
//!
//! A LAN-only HTTPS + WebSocket server that pairs phones (browser page) and ingests
//! camera frames (`SCF1`) and microphone audio (`SCA1`) into a bounded in-memory ring
//! buffer with optional snapshot files. No cloud, no accounts, no outbound network
//! calls. See `README.md` and `docs/research/relay-build.md`.

pub mod client;
pub mod error;
pub mod files;
pub mod interface;
pub mod net;
pub mod page;
pub mod protocol;
pub mod qr;
pub mod registry;
pub mod ring;
pub mod server;
pub mod state;
pub mod tls;
pub mod token;

pub use error::RelayError;
pub use server::{router, RelayServer};
pub use state::{RelayState, ServerConfig, TokenSpec};

/// Version read at build time from repository-root `VERSION` (fallback `0.1.0`).
pub const VERSION: &str = env!("SCARPA_VERSION");
/// Compile target triple (e.g. `x86_64-pc-windows-msvc`), baked at build time.
pub const TARGET: &str = env!("SCARPA_TARGET");
