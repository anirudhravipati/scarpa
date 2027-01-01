//! Cross-platform paths, binary discovery, example layout and folder-opening helpers.
//!
//! Supported targets: Windows x64, macOS arm64 and Linux x64 (see
//! `docs/paper-loop/install-update.md`). Env overrides stay authoritative:
//! `SCARPA_SETTINGS_PATH`, `SCARPA_MODEL_DIR`, `SCARPA_LOOP_EXE`, `SCARPA_SPEECH_EXE`.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    Linux,
}

pub const CURRENT: Platform = if cfg!(target_os = "windows") {
    Platform::Windows
} else if cfg!(target_os = "macos") {
    Platform::MacOs
} else {
    Platform::Linux
};

impl Platform {
    pub fn exe_suffix(self) -> &'static str {
        match self {
            Platform::Windows => ".exe",
            _ => "",
        }
    }

    pub fn exe_file_name(self, base: &str) -> String {
        format!("{base}{}", self.exe_suffix())
    }

    pub fn settings_path(self, env: impl Fn(&str) -> Option<String>) -> PathBuf {
        if let Some(p) = env("SCARPA_SETTINGS_PATH") {
            let t = p.trim();
            if !t.is_empty() {
                return PathBuf::from(t);
            }
        }
        match self {
            Platform::Windows => {
                if let Some(appdata) = env("APPDATA").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    return PathBuf::from(appdata).join("Scarpa").join("settings.json");
                }
                if let Some(profile) = env("USERPROFILE").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    return PathBuf::from(profile)
                        .join("AppData")
                        .join("Roaming")
                        .join("Scarpa")
                        .join("settings.json");
                }
            }
            Platform::MacOs => {
                if let Some(home) = env("HOME").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    return PathBuf::from(home)
                        .join("Library")
                        .join("Application Support")
                        .join("Scarpa")
                        .join("settings.json");
                }
            }
            Platform::Linux => {
                if let Some(xdg) = env("XDG_CONFIG_HOME").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    return PathBuf::from(xdg).join("scarpa").join("settings.json");
                }
                if let Some(home) = env("HOME").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    return PathBuf::from(home).join(".config").join("scarpa").join("settings.json");
                }
            }
        }
        PathBuf::from(".scarpa-settings.json")
    }

    pub fn models_dir(self, settings_dir: Option<&str>, env: impl Fn(&str) -> Option<String>) -> PathBuf {
        if let Some(d) = settings_dir.map(str::trim).filter(|s| !s.is_empty()) {
            return PathBuf::from(d);
        }
        if let Some(d) = env("SCARPA_MODEL_DIR").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            return PathBuf::from(d);
        }
        match self {
            Platform::Windows => {
                if let Some(local) = env("LOCALAPPDATA").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    return PathBuf::from(local).join("Scarpa").join("models");
                }
            }
            Platform::MacOs => {
                if let Some(home) = env("HOME").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    return PathBuf::from(home)
                        .join("Library")
                        .join("Application Support")
                        .join("Scarpa")
                        .join("models");
                }
            }
            Platform::Linux => {
                if let Some(xdg) = env("XDG_DATA_HOME").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    return PathBuf::from(xdg).join("scarpa").join("models");
                }
                if let Some(home) = env("HOME").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    return PathBuf::from(home).join(".local").join("share").join("scarpa").join("models");
                }
            }
        }
        std::env::temp_dir().join("Scarpa").join("models")
    }

    /// Updates data dir (kept for callers that need a path): the platform resolver with a
    /// temp-dir last resort. The boot-ok marker uses `resolve_update_data_dir` directly and
    /// skips silently when the platform is indeterminate.
    pub fn updates_dir(self, env: impl Fn(&str) -> Option<String>) -> PathBuf {
        resolve_update_data_dir(self, env)
            .unwrap_or_else(|| std::env::temp_dir().join("Scarpa").join("updates"))
    }

    /// Program used to reveal a directory in the system file manager.
    pub fn folder_open_program(self) -> &'static str {
        match self {
            Platform::Windows => "explorer.exe",
            Platform::MacOs => "open",
            Platform::Linux => "xdg-open",
        }
    }
}

pub fn current_settings_path(env: impl Fn(&str) -> Option<String>) -> PathBuf {
    CURRENT.settings_path(env)
}

pub fn current_models_dir(settings_dir: Option<&str>, env: impl Fn(&str) -> Option<String>) -> PathBuf {
    CURRENT.models_dir(settings_dir, env)
}

pub fn current_exe_file_name(base: &str) -> String {
    CURRENT.exe_file_name(base)
}

/// Resolve the updater data dir (where `state.json` and the UI's `boot-ok.json` live).
///
/// Precedence: non-empty `SCARPA_UPDATE_DATA_DIR`; else the per-platform default
/// (`%LOCALAPPDATA%\Scarpa\updates` with `%USERPROFILE%\AppData\Local\Scarpa\updates`
/// fallback, macOS `~/Library/Application Support/Scarpa/updates`, Linux
/// `$XDG_DATA_HOME/scarpa/updates` with `~/.local/share/scarpa/updates` fallback). Returns
/// `None` when the platform env is indeterminate so callers skip the marker silently.
pub fn resolve_update_data_dir(platform: Platform, env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(p) = env("SCARPA_UPDATE_DATA_DIR").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let non_empty = |key: &str| env(key).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    match platform {
        Platform::Windows => {
            if let Some(local) = non_empty("LOCALAPPDATA") {
                return Some(PathBuf::from(local).join("Scarpa").join("updates"));
            }
            non_empty("USERPROFILE").map(|profile| {
                PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("Scarpa")
                    .join("updates")
            })
        }
        Platform::MacOs => non_empty("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Scarpa")
                .join("updates")
        }),
        Platform::Linux => {
            if let Some(xdg) = non_empty("XDG_DATA_HOME") {
                return Some(PathBuf::from(xdg).join("scarpa").join("updates"));
            }
            non_empty("HOME").map(|home| {
                PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("scarpa")
                    .join("updates")
            })
        }
    }
}

/// Schema of the UI's first-launch health marker (matches `scarpa-update`).
pub const BOOT_OK_SCHEMA: &str = "scarpa.update.boot-ok/1";

/// Exact compact JSON written to `<data-dir>/boot-ok.json`:
/// `{"schema":"scarpa.update.boot-ok/1","version":"<version>","at":"<UTC ISO8601 Z>"}`.
pub fn boot_ok_json(version: &str, at: &str) -> String {
    let v = serde_json::to_string(version).unwrap_or_else(|_| "\"\"".to_string());
    let a = serde_json::to_string(at).unwrap_or_else(|_| "\"\"".to_string());
    format!("{{\"schema\":\"{BOOT_OK_SCHEMA}\",\"version\":{v},\"at\":{a}}}")
}

/// Format Unix seconds as `YYYY-MM-DDTHH:MM:SSZ` (UTC, civil-from-days arithmetic).
pub fn format_utc_iso8601(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!(
        "{year:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn now_utc_iso8601() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_utc_iso8601(secs)
}

/// Candidate paths beside the current executable (plus the macOS bundle Resources directory).
pub fn beside_exe_candidates(platform: Platform, base_name: &str, exe_path: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let name = platform.exe_file_name(base_name);
    if let Some(exe) = exe_path {
        if let Some(dir) = exe.parent() {
            out.push(dir.join(&name));
            if platform == Platform::MacOs {
                if let Some(contents) = dir.parent() {
                    out.push(contents.join("Resources").join(&name));
                }
            }
        }
    }
    out
}

/// Resolve a shipped helper binary: explicit env override, beside the executable (plus macOS
/// Resources), then repo `build/` / repo-root dev fallbacks across `roots` ancestors.
pub fn resolve_binary(
    env_var: &str,
    base_name: &str,
    platform: Platform,
    env: impl Fn(&str) -> Option<String>,
    exists: impl Fn(&Path) -> bool,
    exe_path: Option<&Path>,
    roots: &[PathBuf],
) -> Option<PathBuf> {
    if let Some(p) = env(env_var) {
        let t = p.trim();
        if !t.is_empty() {
            let pb = PathBuf::from(t);
            if exists(&pb) {
                return Some(pb);
            }
        }
    }
    for cand in beside_exe_candidates(platform, base_name, exe_path) {
        if exists(&cand) {
            return Some(cand);
        }
    }
    let name = platform.exe_file_name(base_name);
    for root in roots {
        for anc in root.ancestors() {
            let build_cand = anc.join("build").join(&name);
            if exists(&build_cand) {
                return Some(build_cand);
            }
            let flat_cand = anc.join(&name);
            if exists(&flat_cand) {
                return Some(flat_cand);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_from(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> + Copy {
        move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn platform_settings_and_models_paths_and_env_overrides() {
        let win = env_from(&[("APPDATA", "C:/Roaming"), ("LOCALAPPDATA", "C:/Local"), ("SCARPA_SETTINGS_PATH", " "), ("SCARPA_MODEL_DIR", "")]);
        assert_eq!(
            Platform::Windows.settings_path(win),
            PathBuf::from("C:/Roaming").join("Scarpa").join("settings.json")
        );
        assert_eq!(
            Platform::Windows.models_dir(None, win),
            PathBuf::from("C:/Local").join("Scarpa").join("models")
        );
        let override_env = env_from(&[("SCARPA_SETTINGS_PATH", "X:/custom/s.json"), ("APPDATA", "C:/Roaming")]);
        assert_eq!(Platform::Windows.settings_path(override_env), PathBuf::from("X:/custom/s.json"));
        let model_override = env_from(&[("SCARPA_MODEL_DIR", "E:/shared-models"), ("LOCALAPPDATA", "C:/Local")]);
        assert_eq!(Platform::Windows.models_dir(None, model_override), PathBuf::from("E:/shared-models"));
        assert_eq!(
            Platform::Windows.models_dir(Some("D:/settings-models"), model_override),
            PathBuf::from("D:/settings-models")
        );

        let mac = env_from(&[("HOME", "/Users/ana")]);
        assert_eq!(
            Platform::MacOs.settings_path(mac),
            PathBuf::from("/Users/ana").join("Library").join("Application Support").join("Scarpa").join("settings.json")
        );
        assert_eq!(
            Platform::MacOs.models_dir(None, mac),
            PathBuf::from("/Users/ana").join("Library").join("Application Support").join("Scarpa").join("models")
        );
        assert_eq!(
            Platform::MacOs.updates_dir(mac),
            PathBuf::from("/Users/ana").join("Library").join("Application Support").join("Scarpa").join("updates")
        );

        let linux = env_from(&[("HOME", "/home/ana"), ("XDG_CONFIG_HOME", "/home/ana/.xdg-config"), ("XDG_DATA_HOME", "/home/ana/.xdg-data")]);
        assert_eq!(
            Platform::Linux.settings_path(linux),
            PathBuf::from("/home/ana/.xdg-config").join("scarpa").join("settings.json")
        );
        assert_eq!(
            Platform::Linux.models_dir(None, linux),
            PathBuf::from("/home/ana/.xdg-data").join("scarpa").join("models")
        );
        let linux_default = env_from(&[("HOME", "/home/ana")]);
        assert_eq!(
            Platform::Linux.settings_path(linux_default),
            PathBuf::from("/home/ana").join(".config").join("scarpa").join("settings.json")
        );
        assert_eq!(
            Platform::Linux.models_dir(None, linux_default),
            PathBuf::from("/home/ana").join(".local").join("share").join("scarpa").join("models")
        );
    }

    #[test]
    fn exe_suffix_and_binary_discovery_order_beside_exe_bundle_and_build() {
        assert_eq!(Platform::Windows.exe_file_name("scarpa-loop"), "scarpa-loop.exe");
        assert_eq!(Platform::MacOs.exe_file_name("scarpa-loop"), "scarpa-loop");
        assert_eq!(Platform::Linux.exe_file_name("scarpa-loop"), "scarpa-loop");
        assert_eq!(Platform::Windows.folder_open_program(), "explorer.exe");
        assert_eq!(Platform::MacOs.folder_open_program(), "open");
        assert_eq!(Platform::Linux.folder_open_program(), "xdg-open");

        let exe = PathBuf::from("P:/Apps/Scarpa/scarpa-ui.exe");
        let beside = PathBuf::from("P:/Apps/Scarpa/scarpa-loop.exe");
        let repo_build = PathBuf::from("P:/repo/build/scarpa-loop.exe");
        let roots = vec![PathBuf::from("P:/repo")];
        // Explicit override wins.
        let override_path = PathBuf::from("Z:/override/scarpa-loop.exe");
        let override_text = override_path.to_string_lossy().to_string();
        let found = resolve_binary(
            "SCARPA_LOOP_EXE",
            "scarpa-loop",
            Platform::Windows,
            move |k| (k == "SCARPA_LOOP_EXE").then(|| override_text.clone()),
            |p| p == override_path || p == beside || p == repo_build,
            Some(&exe),
            &roots,
        );
        assert_eq!(found, Some(override_path));
        // Beside the executable beats repo build fallback.
        let found = resolve_binary(
            "SCARPA_LOOP_EXE",
            "scarpa-loop",
            Platform::Windows,
            |_| None,
            |p| p == beside || p == repo_build,
            Some(&exe),
            &roots,
        );
        assert_eq!(found, Some(beside));
        // Dev fallback build/ when not beside exe.
        let found = resolve_binary(
            "SCARPA_LOOP_EXE",
            "scarpa-loop",
            Platform::Windows,
            |_| None,
            |p| p == repo_build,
            Some(&exe),
            &roots,
        );
        assert_eq!(found, Some(repo_build));
        // No hard-coded .exe on macOS/Linux: beside exe uses the platform suffix.
        let mac_exe = PathBuf::from("/Applications/Scarpa.app/Contents/MacOS/scarpa-ui");
        let mac_core = PathBuf::from("/Applications/Scarpa.app/Contents/MacOS/scarpa-loop");
        let found = resolve_binary(
            "SCARPA_LOOP_EXE",
            "scarpa-loop",
            Platform::MacOs,
            |_| None,
            |p| p == mac_core,
            Some(&mac_exe),
            &[],
        );
        assert_eq!(found, Some(mac_core));
        let mac_resources = PathBuf::from("/Applications/Scarpa.app/Contents/Resources/scarpa-loop");
        let found = resolve_binary(
            "SCARPA_LOOP_EXE",
            "scarpa-loop",
            Platform::MacOs,
            |_| None,
            |p| p == mac_resources,
            Some(&mac_exe),
            &[],
        );
        assert_eq!(found, Some(mac_resources));
    }

    #[test]
    fn update_data_dir_resolution_override_platform_fallbacks_and_indeterminate() {
        // Non-empty SCARPA_UPDATE_DATA_DIR wins on every platform; blank values are ignored.
        let win_override = env_from(&[
            ("SCARPA_UPDATE_DATA_DIR", "  E:/updates-state  "),
            ("LOCALAPPDATA", "C:/Local"),
        ]);
        assert_eq!(
            resolve_update_data_dir(Platform::Windows, win_override),
            Some(PathBuf::from("E:/updates-state"))
        );
        let blank_override = env_from(&[
            ("SCARPA_UPDATE_DATA_DIR", "   "),
            ("LOCALAPPDATA", "C:/Local"),
        ]);
        assert_eq!(
            resolve_update_data_dir(Platform::Windows, blank_override),
            Some(PathBuf::from("C:/Local").join("Scarpa").join("updates"))
        );
        // Windows: LOCALAPPDATA, then USERPROFILE\AppData\Local\Scarpa\updates.
        let win_profile = env_from(&[("USERPROFILE", "C:/Users/ana"), ("LOCALAPPDATA", " ")] );
        assert_eq!(
            resolve_update_data_dir(Platform::Windows, win_profile),
            Some(
                PathBuf::from("C:/Users/ana")
                    .join("AppData")
                    .join("Local")
                    .join("Scarpa")
                    .join("updates")
            )
        );
        assert_eq!(resolve_update_data_dir(Platform::Windows, env_from(&[])), None);
        // macOS: ~/Library/Application Support/Scarpa/updates; indeterminate without HOME.
        let mac = env_from(&[("HOME", "/Users/ana")]);
        assert_eq!(
            resolve_update_data_dir(Platform::MacOs, mac),
            Some(
                PathBuf::from("/Users/ana")
                    .join("Library")
                    .join("Application Support")
                    .join("Scarpa")
                    .join("updates")
            )
        );
        assert_eq!(resolve_update_data_dir(Platform::MacOs, env_from(&[])), None);
        // Linux: XDG_DATA_HOME, then ~/.local/share/scarpa/updates; indeterminate otherwise.
        let linux_xdg = env_from(&[("XDG_DATA_HOME", "/home/ana/.xdg-data"), ("HOME", "/home/ana")]);
        assert_eq!(
            resolve_update_data_dir(Platform::Linux, linux_xdg),
            Some(PathBuf::from("/home/ana/.xdg-data").join("scarpa").join("updates"))
        );
        let linux_home = env_from(&[("XDG_DATA_HOME", ""), ("HOME", "/home/ana")]);
        assert_eq!(
            resolve_update_data_dir(Platform::Linux, linux_home),
            Some(
                PathBuf::from("/home/ana")
                    .join(".local")
                    .join("share")
                    .join("scarpa")
                    .join("updates")
            )
        );
        assert_eq!(resolve_update_data_dir(Platform::Linux, env_from(&[])), None);
    }

    #[test]
    fn boot_ok_json_and_utc_timestamp_are_exact() {
        assert_eq!(
            boot_ok_json("0.1.0", "2027-01-01T12:00:00Z"),
            r#"{"schema":"scarpa.update.boot-ok/1","version":"0.1.0","at":"2027-01-01T12:00:00Z"}"#
        );
        // Version/at values are JSON-escaped if they ever contain special characters.
        assert_eq!(
            boot_ok_json("1.0 \"beta\"", "2027-01-01T12:00:00Z"),
            r#"{"schema":"scarpa.update.boot-ok/1","version":"1.0 \"beta\"","at":"2027-01-01T12:00:00Z"}"#
        );
        assert_eq!(format_utc_iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc_iso8601(1_798_761_600), "2027-01-01T00:00:00Z");
        assert_eq!(format_utc_iso8601(1_700_000_000), "2023-11-14T22:13:20Z");
        let now = now_utc_iso8601();
        assert_eq!(now.len(), 20, "{now}");
        assert!(now.ends_with('Z') && now.as_bytes()[10] == b'T', "{now}");
    }
}
