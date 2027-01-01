//! Supported targets, install layouts and platform default directories.
//!
//! The install layout matches `scarpa-update`'s `Layout::FlatBin` /
//! `Layout::MacApp` exactly so the first in-place update succeeds:
//! - Windows/Linux: `<root>/bin` holds the flat payload (`Layout::FlatBin`).
//! - macOS: `<root>/Scarpa.app` holds the bundle (`Layout::MacApp`).

use std::path::{Path, PathBuf};

use crate::error::{InstallError, InstallResult};

pub const SUPPORTED_TARGETS: [&str; 4] = ["windows-x64", "macos-arm64", "linux-x64", "linux-arm64"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Windows/Linux: `<root>/bin`, updater siblings `<root>/bin.previous` / `bin.next`.
    FlatBin,
    /// macOS: `<root>/Scarpa.app`, updater siblings `Scarpa.previous.app` / `Scarpa.next.app`.
    MacApp,
}

impl Layout {
    /// Directory (relative to the install root) that holds the payload.
    pub fn payload_dir_name(self) -> &'static str {
        match self {
            Layout::FlatBin => "bin",
            Layout::MacApp => "Scarpa.app",
        }
    }
}

/// The `--version` target triple.
pub const TARGET_TRIPLE: &str = env!("SCARPA_TARGET_TRIPLE");
/// Scarpa target id compiled into this binary (`unsupported` for unknown triples).
pub const HOST_TARGET: &str = env!("SCARPA_HOST_TARGET");
/// Application version baked at build time from repo-root `VERSION`.
pub const VERSION: &str = env!("SCARPA_BUILD_VERSION");

pub fn is_supported_target(target: &str) -> bool {
    SUPPORTED_TARGETS.contains(&target)
}

/// Map a Rust target triple to a Scarpa target id.
pub fn target_for_triple(triple: &str) -> Option<&'static str> {
    match triple {
        "x86_64-pc-windows-msvc" => Some("windows-x64"),
        "aarch64-apple-darwin" => Some("macos-arm64"),
        "x86_64-unknown-linux-gnu" => Some("linux-x64"),
        "aarch64-unknown-linux-gnu" => Some("linux-arm64"),
        _ => None,
    }
}

pub fn layout_for_target(target: &str) -> InstallResult<Layout> {
    match target {
        "windows-x64" | "linux-x64" | "linux-arm64" => Ok(Layout::FlatBin),
        "macos-arm64" => Ok(Layout::MacApp),
        other => Err(InstallError::Unsupported(format!(
            "no install layout for target {other:?}"
        ))),
    }
}

/// Host target id compiled into this binary, or a typed unsupported error.
pub fn host_target() -> InstallResult<&'static str> {
    if is_supported_target(HOST_TARGET) {
        Ok(HOST_TARGET)
    } else {
        Err(InstallError::Unsupported(format!(
            "this binary was built for unsupported target triple {TARGET_TRIPLE:?}"
        )))
    }
}

pub fn host_layout() -> InstallResult<Layout> {
    layout_for_target(host_target()?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOs {
    Windows,
    MacOs,
    Linux,
}

pub fn current_os() -> HostOs {
    if cfg!(target_os = "windows") {
        HostOs::Windows
    } else if cfg!(target_os = "macos") {
        HostOs::MacOs
    } else {
        HostOs::Linux
    }
}

fn env_nonempty(get: &dyn Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    get(name).and_then(|v| {
        let t = v.trim();
        if t.is_empty() {
            None
        } else {
            Some(v)
        }
    })
}

/// Pure platform default install root resolution (testable with a fake env).
pub fn default_install_root_for(
    os: HostOs,
    get: &dyn Fn(&str) -> Option<String>,
) -> InstallResult<PathBuf> {
    match os {
        HostOs::Windows => {
            if let Some(local) = env_nonempty(get, "LOCALAPPDATA") {
                return Ok(PathBuf::from(local).join("Programs").join("Scarpa"));
            }
            if let Some(profile) = env_nonempty(get, "USERPROFILE") {
                return Ok(PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("Programs")
                    .join("Scarpa"));
            }
            Err(InstallError::Config(
                "cannot determine %LOCALAPPDATA% for the install directory; pass --dir".to_string(),
            ))
        }
        HostOs::MacOs => {
            let home = env_nonempty(get, "HOME").ok_or_else(|| {
                InstallError::Config("cannot determine $HOME; pass --dir".to_string())
            })?;
            Ok(PathBuf::from(home).join("Applications"))
        }
        HostOs::Linux => {
            if let Some(xdg) = env_nonempty(get, "XDG_DATA_HOME") {
                return Ok(PathBuf::from(xdg).join("scarpa"));
            }
            let home = env_nonempty(get, "HOME").ok_or_else(|| {
                InstallError::Config("cannot determine $HOME; pass --dir".to_string())
            })?;
            Ok(PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("scarpa"))
        }
    }
}

/// Platform default install root for this host.
pub fn default_install_root() -> InstallResult<PathBuf> {
    default_install_root_for(current_os(), &|k| std::env::var(k).ok())
}

/// Resolve `--dir` or the platform default.
pub fn resolve_install_root(explicit: Option<&Path>) -> InstallResult<PathBuf> {
    match explicit {
        Some(p) if p.as_os_str().is_empty() => {
            Err(InstallError::usage("--dir must not be empty"))
        }
        Some(p) => Ok(p.to_path_buf()),
        None => default_install_root(),
    }
}

pub fn payload_dir(root: &Path, layout: Layout) -> PathBuf {
    root.join(layout.payload_dir_name())
}

/// Default UI binary inside the installed payload.
pub fn ui_binary(root: &Path, layout: Layout) -> PathBuf {
    match layout {
        Layout::FlatBin => root
            .join("bin")
            .join(format!("scarpa-ui{}", std::env::consts::EXE_SUFFIX)),
        Layout::MacApp => root
            .join("Scarpa.app")
            .join("Contents")
            .join("MacOS")
            .join("scarpa-ui"),
    }
}

/// Companion uninstaller installed at the top of the install root (outside
/// `bin/` / `Scarpa.app`, so updater payload swaps never move or remove it).
pub fn uninstaller_path(root: &Path, _layout: Layout) -> PathBuf {
    root.join(format!("scarpa-uninstall{}", std::env::consts::EXE_SUFFIX))
}

/// FlatBin installs keep a `scarpa.install/1` manifest at `<root>/install.json`.
/// macOS installs in `~/Applications` do not write anything beside `Scarpa.app`;
/// their version comes from `Scarpa.app/Contents/Info.plist`.
pub fn manifest_path(root: &Path, layout: Layout) -> Option<PathBuf> {
    match layout {
        Layout::FlatBin => Some(root.join("install.json")),
        Layout::MacApp => None,
    }
}

/// `$XDG_DATA_HOME` or `~/.local/share`.
pub fn xdg_data_home_for(get: &dyn Fn(&str) -> Option<String>) -> InstallResult<PathBuf> {
    if let Some(xdg) = env_nonempty(get, "XDG_DATA_HOME") {
        return Ok(PathBuf::from(xdg));
    }
    let home = env_nonempty(get, "HOME")
        .ok_or_else(|| InstallError::Config("cannot determine $HOME; pass --dir".to_string()))?;
    Ok(PathBuf::from(home).join(".local").join("share"))
}

pub fn xdg_data_home() -> InstallResult<PathBuf> {
    xdg_data_home_for(&|k| std::env::var(k).ok())
}

/// `$HOME` on Unix platforms.
pub fn home_dir() -> InstallResult<PathBuf> {
    std::env::var("HOME")
        .ok()
        .filter(|h| !h.trim().is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| InstallError::Config("cannot determine $HOME".to_string()))
}

/// `%APPDATA%` on Windows (Roaming), used for the Start Menu shortcut.
#[cfg(windows)]
pub fn appdata_dir() -> InstallResult<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .filter(|h| !h.trim().is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| InstallError::Config("cannot determine %APPDATA%".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn fake_env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k: &str| map.get(k).cloned()
    }

    #[test]
    fn target_triples_and_layouts() {
        assert_eq!(target_for_triple("x86_64-pc-windows-msvc"), Some("windows-x64"));
        assert_eq!(target_for_triple("aarch64-apple-darwin"), Some("macos-arm64"));
        assert_eq!(target_for_triple("x86_64-unknown-linux-gnu"), Some("linux-x64"));
        assert_eq!(target_for_triple("aarch64-unknown-linux-gnu"), Some("linux-arm64"));
        assert_eq!(target_for_triple("wasm32-unknown-unknown"), None);
        assert_eq!(layout_for_target("windows-x64").unwrap(), Layout::FlatBin);
        assert_eq!(layout_for_target("linux-x64").unwrap(), Layout::FlatBin);
        assert_eq!(layout_for_target("linux-arm64").unwrap(), Layout::FlatBin);
        assert_eq!(layout_for_target("macos-arm64").unwrap(), Layout::MacApp);
        assert!(layout_for_target("windows-arm64").is_err());
    }

    #[test]
    fn default_roots_follow_the_contract_table() {
        let env = fake_env(&[
            ("LOCALAPPDATA", r"C:\Users\a\AppData\Local"),
            ("HOME", "/home/a"),
            ("XDG_DATA_HOME", "/data/a"),
        ]);
        assert_eq!(
            default_install_root_for(HostOs::Windows, &env).unwrap(),
            PathBuf::from(r"C:\Users\a\AppData\Local").join("Programs").join("Scarpa")
        );
        assert_eq!(
            default_install_root_for(HostOs::MacOs, &env).unwrap(),
            PathBuf::from("/home/a").join("Applications")
        );
        assert_eq!(
            default_install_root_for(HostOs::Linux, &env).unwrap(),
            PathBuf::from("/data/a").join("scarpa")
        );
        let env_home_only = fake_env(&[("HOME", "/home/a")]);
        assert_eq!(
            default_install_root_for(HostOs::Linux, &env_home_only).unwrap(),
            PathBuf::from("/home/a").join(".local").join("share").join("scarpa")
        );
        assert_eq!(
            xdg_data_home_for(&env_home_only).unwrap(),
            PathBuf::from("/home/a").join(".local").join("share")
        );
        assert!(default_install_root_for(HostOs::Windows, &fake_env(&[])).is_err());
        assert!(default_install_root_for(HostOs::Linux, &fake_env(&[])).is_err());
    }

    #[test]
    fn layout_paths_match_updater_layout() {
        let root = Path::new("/tmp/scarpa-root");
        assert_eq!(payload_dir(root, Layout::FlatBin), root.join("bin"));
        assert_eq!(
            manifest_path(root, Layout::FlatBin),
            Some(root.join("install.json"))
        );
        assert_eq!(manifest_path(root, Layout::MacApp), None);
        assert_eq!(
            uninstaller_path(root, Layout::FlatBin),
            root.join(format!("scarpa-uninstall{}", std::env::consts::EXE_SUFFIX))
        );
        assert_eq!(
            ui_binary(root, Layout::FlatBin),
            root.join("bin").join(format!(
                "scarpa-ui{}",
                std::env::consts::EXE_SUFFIX
            ))
        );
    }
}
