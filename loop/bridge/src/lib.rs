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

/// Single-source version from the repository-root `VERSION` file (fallback `0.1.0`).
pub const VERSION: &str = env!("SCARPA_VERSION");
/// Compile target triple, printed by `--version` as `scarpa-bridge <version> (<target>)`.
pub const TARGET: &str = env!("SCARPA_TARGET");

#[cfg(test)]
mod portability_tests {
    /// HTTP/TLS portability contract: ureq uses rustls + webpki roots, never native-tls /
    /// OpenSSL (so Linux builds need no OpenSSL).
    #[test]
    fn http_client_is_rustls_not_native_tls() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        let lock = std::fs::read_to_string(dir.join("Cargo.lock")).unwrap();
        assert!(!manifest.contains("native-tls") && !manifest.contains("native_tls"));
        assert!(!manifest.contains("openssl"));
        assert!(manifest.contains("rustls-no-provider"));
        assert!(manifest.contains("rustls-webpki-roots"));
        assert!(lock.contains("name = \"rustls\""));
        assert!(lock.contains("name = \"webpki-roots\""));
        assert!(!lock.contains("name = \"native-tls\""));
        assert!(!lock.contains("name = \"openssl\""));
        assert!(!lock.contains("name = \"openssl-sys\""));
        assert!(!lock.contains("name = \"schannel\""));
        assert!(!lock.contains("name = \"security-framework\""));
    }
}
