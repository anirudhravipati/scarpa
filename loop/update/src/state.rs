//! Updater paths, install layout, persistent state and first-launch boot-ok marker.
//!
//! Layout:
//! - `<data-dir>` is the updates cache/state dir (default platform table:
//!   `%LOCALAPPDATA%\Scarpa\updates`, `~/Library/Application Support/Scarpa/updates`,
//!   `$XDG_DATA_HOME/scarpa/updates` or `~/.local/share/scarpa/updates`).
//! - `<data-dir>/state.json` is the persistent state (`current`, `previous`,
//!   `pending`, `pending_boot`, rollback record).
//! - `<data-dir>/boot-ok.json` is the first-launch health marker written by the UI.
//! - `<data-dir>/staged/<version>/` holds `payload/`, `staged.json`, `manifest.json`
//!   and `manifest.json.sig`.
//! - Windows/Linux install root contains `bin/`; macOS install root contains
//!   `Scarpa.app/` (e.g. `~/Applications`).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{UpdateError, UpdateResult};
use crate::sign::hex_encode;
use crate::time::utc_now_iso8601;

pub const STATE_SCHEMA: &str = "scarpa.update.state/1";
pub const BOOT_OK_SCHEMA: &str = "scarpa.update.boot-ok/1";
pub const MAX_STATE_BYTES: u64 = 1024 * 1024;
/// Env override for the updates cache/state dir (shared by UI/tests/dev).
/// Precedence: explicit `--data-dir` > non-empty `SCARPA_UPDATE_DATA_DIR` > platform default.
pub const DATA_DIR_ENV: &str = "SCARPA_UPDATE_DATA_DIR";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Windows/Linux: `<install>/bin`, `<install>/bin.previous`, `<install>/bin.next`.
    FlatBin,
    /// macOS: `<install>/Scarpa.app`, `<install>/Scarpa.previous.app`,
    /// `<install>/Scarpa.next.app`.
    MacApp,
}

pub fn layout_for_target(target: &str) -> UpdateResult<Layout> {
    match target {
        "windows-x64" | "linux-x64" | "linux-arm64" => Ok(Layout::FlatBin),
        "macos-arm64" => Ok(Layout::MacApp),
        other => Err(UpdateError::Unsupported(format!(
            "no install layout for target {other:?}"
        ))),
    }
}

impl Layout {
    pub fn current_dir(self, install_root: &Path) -> PathBuf {
        match self {
            Layout::FlatBin => install_root.join("bin"),
            Layout::MacApp => install_root.join("Scarpa.app"),
        }
    }
    pub fn previous_dir(self, install_root: &Path) -> PathBuf {
        match self {
            Layout::FlatBin => install_root.join("bin.previous"),
            Layout::MacApp => install_root.join("Scarpa.previous.app"),
        }
    }
    pub fn next_dir(self, install_root: &Path) -> PathBuf {
        match self {
            Layout::FlatBin => install_root.join("bin.next"),
            Layout::MacApp => install_root.join("Scarpa.next.app"),
        }
    }
    pub fn rollback_tmp_dir(self, install_root: &Path) -> PathBuf {
        match self {
            Layout::FlatBin => install_root.join("bin.rollbacking"),
            Layout::MacApp => install_root.join("Scarpa.rollbacking.app"),
        }
    }
    /// Default UI binary path inside the installed payload.
    pub fn ui_binary(self, install_root: &Path) -> PathBuf {
        match self {
            Layout::FlatBin => install_root
                .join("bin")
                .join(format!("scarpa-ui{}", std::env::consts::EXE_SUFFIX)),
            Layout::MacApp => install_root
                .join("Scarpa.app")
                .join("Contents")
                .join("MacOS")
                .join("scarpa-ui"),
        }
    }
}

/// Default updates cache/state dir for this platform.
pub fn default_updates_dir() -> UpdateResult<PathBuf> {
    if cfg!(target_os = "windows") {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.trim().is_empty() {
                return Ok(PathBuf::from(local).join("Scarpa").join("updates"));
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.trim().is_empty() {
                return Ok(PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("Scarpa")
                    .join("updates"));
            }
        }
        Err(UpdateError::Config(
            "cannot determine %LOCALAPPDATA% for the updates directory; pass --data-dir".to_string(),
        ))
    } else if cfg!(target_os = "macos") {
        let home = std::env::var("HOME")
            .map_err(|_| UpdateError::Config("cannot determine $HOME; pass --data-dir".to_string()))?;
        Ok(PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("Scarpa")
            .join("updates"))
    } else {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.trim().is_empty() {
                return Ok(PathBuf::from(xdg).join("scarpa").join("updates"));
            }
        }
        let home = std::env::var("HOME")
            .map_err(|_| UpdateError::Config("cannot determine $HOME; pass --data-dir".to_string()))?;
        Ok(PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("scarpa")
            .join("updates"))
    }
}

pub fn resolve_data_dir(explicit: Option<&Path>) -> UpdateResult<PathBuf> {
    match explicit {
        Some(p) if !p.as_os_str().is_empty() => Ok(p.to_path_buf()),
        Some(_) => Err(UpdateError::Usage("--data-dir must not be empty".to_string())),
        None => {
            if let Ok(env_dir) = std::env::var(DATA_DIR_ENV) {
                let trimmed = env_dir.trim();
                if !trimmed.is_empty() {
                    return Ok(PathBuf::from(trimmed));
                }
            }
            default_updates_dir()
        }
    }
}

/// Default install root for this platform.
pub fn default_install_dir() -> UpdateResult<PathBuf> {
    if cfg!(target_os = "windows") {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.trim().is_empty() {
                return Ok(PathBuf::from(local)
                    .join("Programs")
                    .join("Scarpa"));
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.trim().is_empty() {
                return Ok(PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("Programs")
                    .join("Scarpa"));
            }
        }
        Err(UpdateError::Config(
            "cannot determine %LOCALAPPDATA% for the install directory; pass --install-dir".to_string(),
        ))
    } else if cfg!(target_os = "macos") {
        let home = std::env::var("HOME")
            .map_err(|_| UpdateError::Config("cannot determine $HOME; pass --install-dir".to_string()))?;
        Ok(PathBuf::from(home).join("Applications"))
    } else {
        let home = std::env::var("HOME")
            .map_err(|_| UpdateError::Config("cannot determine $HOME; pass --install-dir".to_string()))?;
        Ok(PathBuf::from(home).join(".local").join("share").join("scarpa"))
    }
}

pub fn resolve_install_dir(explicit: Option<&Path>) -> UpdateResult<PathBuf> {
    match explicit {
        Some(p) if !p.as_os_str().is_empty() => Ok(p.to_path_buf()),
        Some(_) => Err(UpdateError::Usage(
            "--install-dir must not be empty".to_string(),
        )),
        None => default_install_dir(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Pending {
    pub version: String,
    pub target: String,
    pub from_version: Option<String>,
    pub install_dir: String,
    pub relaunch: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingBoot {
    pub version: String,
    #[serde(default)]
    pub target: String,
    pub previous_version: Option<String>,
    pub started_at: String,
    pub relaunch: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RollbackRecord {
    pub from_version: String,
    pub to_version: Option<String>,
    pub reason: String,
    pub at: String,
}

fn default_state_schema() -> String {
    STATE_SCHEMA.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct State {
    pub schema: String,
    pub install_dir: Option<String>,
    pub current: Option<String>,
    pub previous: Option<String>,
    pub pending: Option<Pending>,
    pub pending_boot: Option<PendingBoot>,
    pub rollback_reason: Option<String>,
    pub last_rollback: Option<RollbackRecord>,
    pub last_apply_error: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        State {
            schema: default_state_schema(),
            install_dir: None,
            current: None,
            previous: None,
            pending: None,
            pending_boot: None,
            rollback_reason: None,
            last_rollback: None,
            last_apply_error: None,
        }
    }
}

pub fn state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("state.json")
}

pub fn boot_ok_path(data_dir: &Path) -> PathBuf {
    data_dir.join("boot-ok.json")
}

pub fn staged_root(data_dir: &Path) -> PathBuf {
    data_dir.join("staged")
}

/// Random suffix for temp sibling names.
fn temp_suffix() -> String {
    let mut bytes = [0u8; 6];
    let _ = getrandom::fill(&mut bytes);
    format!("{}-{}", std::process::id(), hex_encode(&bytes))
}

/// Atomic file write: sibling temp file, fsync, rename over destination.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> UpdateResult<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| UpdateError::io(parent, &e))?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "state.json".to_string());
    let tmp = parent.join(format!(".{file_name}.tmp-{}", temp_suffix()));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(UpdateError::io(&tmp, &e));
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(UpdateError::io(path, &e));
    }
    Ok(())
}

pub fn load_state(data_dir: &Path) -> UpdateResult<State> {
    let path = state_path(data_dir);
    let meta = match fs::metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(State::default()),
        Err(e) => return Err(UpdateError::io(&path, &e)),
    };
    if meta.len() > MAX_STATE_BYTES {
        return Err(UpdateError::limit(
            "state.json bytes",
            MAX_STATE_BYTES,
            meta.len(),
        ));
    }
    let bytes = fs::read(&path).map_err(|e| UpdateError::io(&path, &e))?;
    let state: State = serde_json::from_slice(&bytes)
        .map_err(|e| UpdateError::state(&path, format!("invalid state.json: {e}")))?;
    if state.schema != STATE_SCHEMA {
        return Err(UpdateError::state(
            &path,
            format!("unsupported state schema {:?}", state.schema),
        ));
    }
    Ok(state)
}

pub fn save_state(data_dir: &Path, state: &State) -> UpdateResult<()> {
    let mut st = state.clone();
    st.schema = STATE_SCHEMA.to_string();
    let mut text = serde_json::to_string_pretty(&st)
        .map_err(|e| UpdateError::Config(format!("serialize state: {e}")))?;
    text.push('\n');
    atomic_write_bytes(&state_path(data_dir), text.as_bytes())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BootOk {
    #[serde(default = "default_boot_schema")]
    pub schema: String,
    pub version: String,
    pub at: String,
}

fn default_boot_schema() -> String {
    BOOT_OK_SCHEMA.to_string()
}

/// Written by the new UI once its first frame is up (and by tests).
pub fn write_boot_ok(data_dir: &Path, version: &str) -> UpdateResult<()> {
    let marker = BootOk {
        schema: BOOT_OK_SCHEMA.to_string(),
        version: version.to_string(),
        at: utc_now_iso8601(),
    };
    let mut text = serde_json::to_string_pretty(&marker)
        .map_err(|e| UpdateError::Config(format!("serialize boot-ok: {e}")))?;
    text.push('\n');
    atomic_write_bytes(&boot_ok_path(data_dir), text.as_bytes())
}

pub fn read_boot_ok(data_dir: &Path) -> UpdateResult<Option<BootOk>> {
    let path = boot_ok_path(data_dir);
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(UpdateError::io(&path, &e)),
    };
    if bytes.len() as u64 > MAX_STATE_BYTES {
        return Err(UpdateError::limit(
            "boot-ok.json bytes",
            MAX_STATE_BYTES,
            bytes.len() as u64,
        ));
    }
    let marker: BootOk = serde_json::from_slice(&bytes)
        .map_err(|e| UpdateError::state(&path, format!("invalid boot-ok.json: {e}")))?;
    if marker.schema != BOOT_OK_SCHEMA {
        return Err(UpdateError::state(
            &path,
            format!("unsupported boot-ok schema {:?}", marker.schema),
        ));
    }
    Ok(Some(marker))
}

pub fn clear_boot_ok(data_dir: &Path) -> UpdateResult<()> {
    let path = boot_ok_path(data_dir);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(UpdateError::io(&path, &e)),
    }
}

/// Remove `path` recursively if it exists (ignores NotFound).
pub fn remove_dir_if_exists(path: &Path) -> UpdateResult<()> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            if m.file_type().is_symlink() || m.is_file() {
                fs::remove_file(path).map_err(|e| UpdateError::io(path, &e))
            } else {
                fs::remove_dir_all(path).map_err(|e| UpdateError::io(path, &e))
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(UpdateError::io(path, &e)),
    }
}
