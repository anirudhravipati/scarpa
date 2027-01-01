//! `scarpa-install` — Scarpa's native single-file self-extracting installer.
//!
//! Implements the normative contract in `docs/paper-loop/installer.md`:
//!
//! - **Self-extracting setup executable**: a bare stub binary (`scarpa-install`)
//!   with a compressed deterministic payload archive appended, followed by a
//!   fixed [`footer::Footer`] (`SCARPA-SETUP/1` magic, target, version, sizes,
//!   payload SHA-256, archive SHA-256, compression id, entry count). The
//!   installer reads `current_exe`'s tail, validates magic/bounds/SHA-256 and
//!   parses the archive **before writing anything**.
//! - **Append helper for xtask/release packaging**: [`append_setup`] /
//!   [`append_installer`] (given stub path, payload dir, target, version,
//!   compression, output path) builds the deterministic archive, compresses it,
//!   appends the footer, verifies the produced file by reading it back through
//!   the installer's own validator, and atomically renames it into place.
//! - **Install**: atomic sibling staging + rename into the updater's exact
//!   layout (`Layout::FlatBin` `<root>/bin`, `Layout::MacApp`
//!   `<root>/Scarpa.app`), install manifest (`install.json` for FlatBin),
//!   installed small companion uninstaller (stub prefix copied as
//!   `scarpa-uninstall[.exe]`), direct Win32 / freedesktop / macOS shell
//!   integration, optional launch. Never leaves a partial install; a failed
//!   shell integration restores the previous payload/integration.
//! - **Uninstall** (`scarpa-uninstall[.exe]` or `scarpa-install --uninstall`):
//!   process guard (bounded wait) that refuses while processes run from this
//!   install, removes only payload, manifest, installed uninstaller and shell
//!   integration belonging to this root; never touches plans, settings, models,
//!   audit dirs or updater state (`updates/`, `bin.previous`, `bin.next`,
//!   `Scarpa.previous.app`, `Scarpa.next.app`).
//! - **CLI**: `scarpa-install [--dir DIR] [--yes] [--launch]
//!   [--no-shell-integration] [--force] [--json] [--quiet] [--bin-link]`;
//!   typed errors exit 1, usage exit 2; `--json` prints one result object.
//!
//! No network access, no admin elevation, no telemetry, no PowerShell/cmd/bash
//! scripts at install or uninstall time. Unsigned until Authenticode/Developer
//! ID certificates exist.

pub mod archive;
pub mod cli;
pub mod compress;
pub mod error;
pub mod extract;
pub mod footer;
pub mod install;
pub mod linux_shell;
pub mod macos_shell;
pub mod payload;
pub mod process;
pub mod semver;
pub mod shell;
pub mod target;
pub mod time;
pub mod uninstall;
pub mod util;
pub mod win_shell;

pub use archive::{ArchiveEntry, ArchiveFile, ExtractLimits};
pub use cli::{run as run_cli, ProgramMode};
pub use compress::{Compression, DEFAULT_COMPRESSION};
pub use error::{InstallError, InstallResult};
pub use footer::{Footer, FOOTER_SIZE, MAGIC};
pub use install::{install_from_path, install_self, install_validated, InstallOptions, InstallReport};
pub use payload::{
    append_installer, append_setup, build_payload_archive, build_payload_files, read_setup_payload,
    AppendOptions, AppendReport, SetupPayload,
};
pub use target::{host_target, layout_for_target, Layout, SUPPORTED_TARGETS};
pub use uninstall::{uninstall, UninstallOptions, UninstallReport};

/// Application/core version baked at build time from the repo-root `VERSION` file.
pub const VERSION: &str = env!("SCARPA_BUILD_VERSION");
/// Rust target triple baked at build time.
pub const TARGET_TRIPLE: &str = env!("SCARPA_TARGET_TRIPLE");

/// `<bin-name> <version> (<target-triple>)`.
pub fn version_line(bin_name: &str) -> String {
    format!("{bin_name} {VERSION} ({TARGET_TRIPLE})")
}
