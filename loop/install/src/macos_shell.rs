//! macOS integration: bundle version reading and the optional
//! `/usr/local/bin/scarpa-ui` symlink (`--bin-link`).

use std::path::{Path, PathBuf};

pub const DEFAULT_BIN_LINK_DIR: &str = "/usr/local/bin";
pub const BIN_LINK_NAME: &str = "scarpa-ui";

/// Path of the optional CLI symlink (only created with `--bin-link`).
pub fn macos_bin_link_path() -> PathBuf {
    Path::new(DEFAULT_BIN_LINK_DIR).join(BIN_LINK_NAME)
}

/// Target of the optional CLI symlink for an install root.
pub fn macos_bin_link_target(root: &Path) -> PathBuf {
    crate::target::ui_binary(root, crate::target::Layout::MacApp)
}

/// Path of `Scarpa.app/Contents/Info.plist` for an install root.
pub fn macos_info_plist_path(root: &Path) -> PathBuf {
    root.join("Scarpa.app").join("Contents").join("Info.plist")
}

/// Extract `CFBundleShortVersionString` from a plist XML document (simple,
/// dependency-free scan of the next `<string>` after the key).
pub fn parse_plist_version(plist: &str) -> Option<String> {
    let key = "<key>CFBundleShortVersionString</key>";
    let idx = plist.find(key)?;
    let rest = &plist[idx + key.len()..];
    let start = rest.find("<string>")? + "<string>".len();
    let after = &rest[start..];
    let end = after.find("</string>")?;
    let value = after[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// Installed bundle version read from `<root>/Scarpa.app/Contents/Info.plist`.
pub fn macos_installed_version(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(macos_info_plist_path(root)).ok()?;
    parse_plist_version(&text)
}

#[cfg(target_os = "macos")]
pub fn apply_macos_integration(
    root: &Path,
    bin_link: bool,
) -> crate::error::InstallResult<crate::shell::IntegrationReport> {
    use crate::error::{InstallError, InstallResult};
    use crate::shell::IntegrationReport;
    use std::fs;
    use std::os::unix::fs::symlink;

    let mut actions = Vec::new();
    if bin_link {
        let link = macos_bin_link_path();
        let target = macos_bin_link_target(root);
        if let Some(parent) = link.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                InstallError::shell(
                    link.display().to_string(),
                    format!(
                        "cannot create {} (permission denied?): {e}; omit --bin-link to skip the symlink",
                        parent.display()
                    ),
                )
            })?;
        }
        match fs::symlink_metadata(&link) {
            Ok(m) if m.file_type().is_symlink() => {
                let existing = fs::read_link(&link).ok();
                if existing.as_deref() == Some(target.as_path()) {
                    actions.push(format!("kept {} -> {}", link.display(), target.display()));
                } else {
                    return Err(InstallError::shell(
                        link.display().to_string(),
                        format!(
                            "existing symlink does not point to {}; refusing to overwrite it",
                            target.display()
                        ),
                    ));
                }
            }
            Ok(_) => {
                return Err(InstallError::shell(
                    link.display().to_string(),
                    format!(
                        "existing file is in the way of the link to {}; refusing to overwrite it",
                        target.display()
                    ),
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                symlink(&target, &link).map_err(|e| {
                    InstallError::shell(
                        link.display().to_string(),
                        format!(
                            "cannot create symlink (permission denied?): {e}; omit --bin-link to skip it"
                        ),
                    )
                })?;
                actions.push(format!("linked {} -> {}", link.display(), target.display()));
            }
            Err(e) => return Err(InstallError::io(&link, &e)),
        }
    }
    Ok(IntegrationReport { actions })
}

#[cfg(target_os = "macos")]
pub fn remove_macos_integration(
    root: &Path,
) -> crate::error::InstallResult<crate::shell::IntegrationReport> {
    use crate::error::{InstallError, InstallResult};
    use crate::shell::IntegrationReport;
    use std::fs;

    let mut actions = Vec::new();
    let link = macos_bin_link_path();
    let target = macos_bin_link_target(root);
    if let Ok(m) = fs::symlink_metadata(&link) {
        if m.file_type().is_symlink() {
            if let Ok(existing) = fs::read_link(&link) {
                if existing == target {
                    fs::remove_file(&link).map_err(|e| InstallError::io(&link, &e))?;
                    actions.push(format!("removed link {}", link.display()));
                }
            }
        }
    }
    Ok(IntegrationReport { actions })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bundle_version_from_info_plist() {
        let plist = r#"<plist version="1.0"><dict>
            <key>CFBundleName</key><string>Scarpa</string>
            <key>CFBundleShortVersionString</key>
            <string>0.2.0-beta.1</string>
            <key>CFBundleVersion</key><string>0.2.0-beta.1</string>
        </dict></plist>"#;
        assert_eq!(
            parse_plist_version(plist),
            Some("0.2.0-beta.1".to_string())
        );
        assert_eq!(parse_plist_version("<plist><dict></dict></plist>"), None);
        assert_eq!(
            parse_plist_version("<key>CFBundleShortVersionString</key><string>  </string>"),
            None
        );
        let generated = String::from_utf8(crate::payload::info_plist_bytes("0.3.0")).unwrap();
        assert_eq!(parse_plist_version(&generated), Some("0.3.0".to_string()));
    }

    #[test]
    fn paths_match_macapp_layout() {
        let root = Path::new("/Users/a/Applications");
        assert_eq!(
            macos_info_plist_path(root),
            root.join("Scarpa.app").join("Contents").join("Info.plist")
        );
        assert_eq!(
            macos_bin_link_target(root),
            root.join("Scarpa.app")
                .join("Contents")
                .join("MacOS")
                .join("scarpa-ui")
        );
        assert_eq!(
            macos_bin_link_path(),
            PathBuf::from("/usr/local/bin/scarpa-ui")
        );
    }
}
