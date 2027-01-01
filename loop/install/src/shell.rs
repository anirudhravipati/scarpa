//! Shell integration dispatch and common report types.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{InstallError, InstallResult};
use crate::target::host_target;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct IntegrationReport {
    pub actions: Vec<String>,
}

/// Apply platform shell integration for `root` (no-op when disabled).
pub fn apply_integration(
    root: &Path,
    version: &str,
    no_shell_integration: bool,
    bin_link: bool,
) -> InstallResult<IntegrationReport> {
    if no_shell_integration {
        return Ok(IntegrationReport::default());
    }
    let target = host_target()?;
    match target {
        "windows-x64" => {
            #[cfg(windows)]
            {
                return crate::win_shell::apply_windows_integration(root, version);
            }
            #[cfg(not(windows))]
            {
                let _ = (root, version, bin_link);
                Err(InstallError::Unsupported(
                    "windows-x64 integration requires a Windows host".to_string(),
                ))
            }
        }
        "linux-x64" | "linux-arm64" => {
            #[cfg(target_os = "linux")]
            {
                return crate::linux_shell::apply_linux_integration(root, bin_link);
            }
            #[cfg(not(target_os = "linux"))]
            {
                let _ = (root, version, bin_link);
                Err(InstallError::Unsupported(
                    "linux integration requires a Linux host".to_string(),
                ))
            }
        }
        "macos-arm64" => {
            #[cfg(target_os = "macos")]
            {
                return crate::macos_shell::apply_macos_integration(root, bin_link);
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = (root, version, bin_link);
                Err(InstallError::Unsupported(
                    "macos integration requires a macOS host".to_string(),
                ))
            }
        }
        other => Err(InstallError::Unsupported(format!(
            "no shell integration for target {other:?}"
        ))),
    }
}

/// Remove platform shell integration for `root` (only entries that belong to
/// this root are removed).
pub fn remove_integration(
    root: &Path,
    no_shell_integration: bool,
) -> InstallResult<IntegrationReport> {
    if no_shell_integration {
        return Ok(IntegrationReport::default());
    }
    let target = host_target()?;
    match target {
        "windows-x64" => {
            #[cfg(windows)]
            {
                return crate::win_shell::remove_windows_integration(root);
            }
            #[cfg(not(windows))]
            {
                Err(InstallError::Unsupported(
                    "windows-x64 integration requires a Windows host".to_string(),
                ))
            }
        }
        "linux-x64" | "linux-arm64" => {
            #[cfg(target_os = "linux")]
            {
                return crate::linux_shell::remove_linux_integration(root);
            }
            #[cfg(not(target_os = "linux"))]
            {
                Err(InstallError::Unsupported(
                    "linux integration requires a Linux host".to_string(),
                ))
            }
        }
        "macos-arm64" => {
            #[cfg(target_os = "macos")]
            {
                return crate::macos_shell::remove_macos_integration(root);
            }
            #[cfg(not(target_os = "macos"))]
            {
                Err(InstallError::Unsupported(
                    "macos integration requires a macOS host".to_string(),
                ))
            }
        }
        other => Err(InstallError::Unsupported(format!(
            "no shell integration for target {other:?}"
        ))),
    }
}
