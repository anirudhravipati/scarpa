//! Linux freedesktop integration: pure desktop/MIME text generation (tested on
//! every host) and file/symlink integration (compiled on Linux).
//!
//! Contract note: `docs/paper-loop/installer.md` names the MIME type
//! `application/x-scarpa-plan`, while the existing `packaging/linux/scarpa.xml`,
//! `scarpa.desktop` and `.deb` all use `application/x-scarpa`. This module uses
//! the existing shared type `application/x-scarpa` so the Rust installer and the
//! packaged `.deb` agree; the discrepancy is recorded in
//! `docs/research/installer-build.md`.

use std::path::{Path, PathBuf};

pub const MIME_TYPE: &str = "application/x-scarpa";
pub const DESKTOP_FILE_NAME: &str = "scarpa.desktop";
pub const MIME_FILE_NAME: &str = "scarpa.xml";

/// Quote one executable path for a freedesktop `Exec=` key.
pub fn desktop_exec_quote(path: &str) -> String {
    let needs_quote = path.bytes().any(|b| {
        !(b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b'+' | b':' | b'%'))
    });
    let mut escaped = String::new();
    for ch in path.chars() {
        match ch {
            '%' => escaped.push_str("%%"),
            '"' | '\\' | '`' | '$' if needs_quote => {
                escaped.push('\\');
                escaped.push(ch);
            }
            _ => escaped.push(ch),
        }
    }
    if needs_quote {
        format!("\"{escaped}\"")
    } else {
        escaped
    }
}

/// Contents of `$XDG_DATA_HOME/applications/scarpa.desktop`.
pub fn linux_desktop_entry(root: &Path) -> String {
    let exec = desktop_exec_quote(&crate::target::ui_binary(root, crate::target::Layout::FlatBin).display().to_string());
    format!(
        "[Desktop Entry]\n\
Type=Application\n\
Name=Scarpa\n\
GenericName=Drafting shell\n\
Comment=Paper-loop 2D drafting shell\n\
Exec={exec} %F\n\
Icon=scarpa\n\
Terminal=false\n\
Categories=Graphics;Engineering;2DGraphics;\n\
MimeType={MIME_TYPE};\n\
StartupWMClass=scarpa-ui\n"
    )
}

/// Contents of `$XDG_DATA_HOME/mime/packages/scarpa.xml`.
pub fn linux_mime_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n  <mime-type type=\"{MIME_TYPE}\">\n    <comment>Scarpa plan</comment>\n    <glob pattern=\"*.scarpa\"/>\n    <magic priority=\"50\">\n      <match value=\"SCMB\" type=\"string\" offset=\"0\"/>\n    </magic>\n  </mime-type>\n</mime-info>\n"
    )
}

pub fn desktop_file_path(xdg_data_home: &Path) -> PathBuf {
    xdg_data_home.join("applications").join(DESKTOP_FILE_NAME)
}

pub fn mime_file_path(xdg_data_home: &Path) -> PathBuf {
    xdg_data_home.join("mime").join("packages").join(MIME_FILE_NAME)
}

pub fn bin_link_path(home: &Path) -> PathBuf {
    home.join(".local").join("bin").join("scarpa-ui")
}

pub fn bin_link_target(root: &Path) -> PathBuf {
    crate::target::ui_binary(root, crate::target::Layout::FlatBin)
}

/// Parse the executable from a desktop-entry `Exec=` value (first token,
/// honoring quotes/backslash escapes and `%%`).
pub fn desktop_exec_program(exec_value: &str) -> Option<String> {
    let value = exec_value.trim();
    if value.is_empty() {
        return None;
    }
    if let Some(rest) = value.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    if let Some(n) = chars.next() {
                        out.push(n);
                    }
                }
                '"' => {
                    return Some(out.replace("%%", "%"));
                }
                other => out.push(other),
            }
        }
        None
    } else {
        let first = value.split_whitespace().next().unwrap_or("");
        if first.is_empty() {
            None
        } else {
            Some(first.replace("%%", "%"))
        }
    }
}

/// Does this desktop file's `Exec=` point at the UI binary of `root`?
pub fn desktop_entry_matches_root(content: &str, root: &Path) -> bool {
    let expected = bin_link_target(root);
    content.lines().any(|line| {
        line.strip_prefix("Exec=")
            .and_then(desktop_exec_program)
            .map(|prog| prog == expected.display().to_string())
            .unwrap_or(false)
    })
}

/// Should `~/.local/bin/scarpa-ui` be created automatically or skipped?
/// The optional link is created when the flag is passed or `~/.local/bin`
/// already exists as a directory.
pub fn should_create_bin_link(bin_link_flag: bool, local_bin_exists_as_dir: bool) -> bool {
    bin_link_flag || local_bin_exists_as_dir
}

/// Decide whether writing `link` is safe: absent → create; symlink already
/// pointing at `target` → idempotent ok; anything else → refuse (never clobber
/// a user's file or another install's link).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkAction {
    Create,
    AlreadyOurs,
    Conflict,
}

pub fn bin_link_action(existing_target: Option<&Path>, symlink_is_symlink: bool, our_target: &Path) -> LinkAction {
    match existing_target {
        None => LinkAction::Create,
        Some(t) if symlink_is_symlink && t == our_target => LinkAction::AlreadyOurs,
        Some(_) => LinkAction::Conflict,
    }
}

#[cfg(target_os = "linux")]
pub fn apply_linux_integration(
    root: &Path,
    bin_link: bool,
) -> crate::error::InstallResult<crate::shell::IntegrationReport> {
    use crate::error::{InstallError, InstallResult};
    use crate::shell::IntegrationReport;
    use crate::target::{home_dir, xdg_data_home};
    use crate::util::atomic_write_bytes;
    use std::fs;
    use std::os::unix::fs::symlink;

    let mut actions = Vec::new();
    let xdg = xdg_data_home()?;
    let desktop = desktop_file_path(&xdg);
    let mime = mime_file_path(&xdg);
    atomic_write_bytes(&desktop, linux_desktop_entry(root).as_bytes())?;
    actions.push(format!("wrote {}", desktop.display()));
    atomic_write_bytes(&mime, linux_mime_xml().as_bytes())?;
    actions.push(format!("wrote {}", mime.display()));

    let home = home_dir()?;
    let local_bin = home.join(".local").join("bin");
    let local_bin_is_dir = fs::metadata(&local_bin).map(|m| m.is_dir()).unwrap_or(false);
    if should_create_bin_link(bin_link, local_bin_is_dir) {
        if bin_link {
            fs::create_dir_all(&local_bin).map_err(|e| InstallError::io(&local_bin, &e))?;
        }
        let link = bin_link_path(&home);
        let our_target = bin_link_target(root);
        let existing = match fs::symlink_metadata(&link) {
            Ok(m) => {
                let is_symlink = m.file_type().is_symlink();
                let target = fs::read_link(&link).ok();
                Some((is_symlink, target))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(InstallError::io(&link, &e)),
        };
        match existing {
            None => {
                symlink(&our_target, &link).map_err(|e| InstallError::io(&link, &e))?;
                actions.push(format!("linked {} -> {}", link.display(), our_target.display()));
            }
            Some((is_symlink, Some(t))) => match bin_link_action(Some(t.as_path()), is_symlink, &our_target) {
                LinkAction::AlreadyOurs => {
                    actions.push(format!("kept {} -> {}", link.display(), t.display()));
                }
                _ => {
                    return Err(InstallError::shell(
                        link.display().to_string(),
                        format!(
                            "existing path is not a symlink to {}; refusing to overwrite it",
                            our_target.display()
                        ),
                    ))
                }
            },
            Some(_) => {
                return Err(InstallError::shell(
                    link.display().to_string(),
                    format!(
                        "existing non-symlink file is in the way of the link to {}",
                        our_target.display()
                    ),
                ))
            }
        }
    }

    run_database_refresh(&xdg);
    Ok(IntegrationReport { actions })
}

#[cfg(target_os = "linux")]
pub fn remove_linux_integration(
    root: &Path,
) -> crate::error::InstallResult<crate::shell::IntegrationReport> {
    use crate::error::{InstallError, InstallResult};
    use crate::shell::IntegrationReport;
    use crate::target::{home_dir, xdg_data_home};
    use crate::util::remove_file_if_exists;
    use std::fs;

    let mut actions = Vec::new();
    let xdg = xdg_data_home()?;
    let desktop = desktop_file_path(&xdg);
    let mime = mime_file_path(&xdg);
    let desktop_matches = fs::read_to_string(&desktop)
        .map(|content| desktop_entry_matches_root(&content, root))
        .unwrap_or(false);
    if desktop_matches {
        remove_file_if_exists(&desktop)?;
        actions.push(format!("removed {}", desktop.display()));
    }
    let mime_is_ours = fs::read_to_string(&mime)
        .map(|content| content == linux_mime_xml())
        .unwrap_or(false);
    if mime_is_ours {
        remove_file_if_exists(&mime)?;
        actions.push(format!("removed {}", mime.display()));
    }
    if let Ok(home) = home_dir() {
        let link = bin_link_path(&home);
        let our_target = bin_link_target(root);
        if let Ok(m) = fs::symlink_metadata(&link) {
            if m.file_type().is_symlink() {
                if let Ok(target) = fs::read_link(&link) {
                    if target == our_target {
                        fs::remove_file(&link).map_err(|e| InstallError::io(&link, &e))?;
                        actions.push(format!("removed link {}", link.display()));
                    }
                }
            }
        }
    }
    run_database_refresh(&xdg);
    Ok(IntegrationReport { actions })
}

#[cfg(target_os = "linux")]
fn find_in_path(name: &str) -> Option<std::path::PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn run_database_refresh(xdg: &std::path::Path) {
    use std::process::{Command, Stdio};
    // Best-effort only: run only when the tool is already installed, never
    // require it, and never block on output.
    if let Some(tool) = find_in_path("update-desktop-database") {
        let apps = xdg.join("applications");
        if apps.is_dir() {
            let _ = Command::new(tool)
                .arg(&apps)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    if let Some(tool) = find_in_path("update-mime-database") {
        let mime = xdg.join("mime");
        if mime.is_dir() {
            let _ = Command::new(tool)
                .arg(&mime)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_has_expected_exec_mime_and_icon() {
        let root = Path::new("/home/a/.local/share/scarpa");
        let text = linux_desktop_entry(root);
        let ui = crate::target::ui_binary(root, crate::target::Layout::FlatBin);
        let expected_exec = format!(
            "Exec={} %F",
            desktop_exec_quote(&ui.display().to_string())
        );
        assert!(text.starts_with("[Desktop Entry]\n"));
        assert!(text.contains("Type=Application\n"));
        assert!(
            text.contains(&format!("{expected_exec}\n")),
            "desktop entry was: {text:?}"
        );
        assert!(text.contains("MimeType=application/x-scarpa;\n"));
        assert!(text.contains("Icon=scarpa\n"));
        assert!(text.contains("StartupWMClass=scarpa-ui\n"));
        assert!(desktop_entry_matches_root(&text, root));
        assert!(!desktop_entry_matches_root(
            &text,
            Path::new("/opt/scarpa")
        ));
    }

    #[test]
    fn exec_quoting_handles_spaces_and_reserved_characters() {
        assert_eq!(
            desktop_exec_quote("/opt/scarpa/bin/scarpa-ui"),
            "/opt/scarpa/bin/scarpa-ui"
        );
        assert_eq!(
            desktop_exec_quote("/home/a b/Scarpa/bin/scarpa-ui"),
            "\"/home/a b/Scarpa/bin/scarpa-ui\""
        );
        assert_eq!(
            desktop_exec_quote("/home/a\"b$c/Scarpa"),
            "\"/home/a\\\"b\\$c/Scarpa\""
        );
        assert_eq!(
            desktop_exec_quote("/home/100%/scarpa"),
            "/home/100%%/scarpa"
        );
        let root = Path::new("/home/a b/Scarpa");
        let ui = crate::target::ui_binary(root, crate::target::Layout::FlatBin);
        let text = linux_desktop_entry(root);
        let expected = format!(
            "Exec={} %F\n",
            desktop_exec_quote(&ui.display().to_string())
        );
        assert!(text.contains(&expected), "desktop entry was: {text:?}");
        assert!(desktop_entry_matches_root(&text, root));
        assert_eq!(
            desktop_exec_program("\"/home/a b/Scarpa/bin/scarpa-ui\""),
            Some("/home/a b/Scarpa/bin/scarpa-ui".to_string())
        );
        assert_eq!(
            desktop_exec_program("/opt/scarpa/bin/scarpa-ui %F"),
            Some("/opt/scarpa/bin/scarpa-ui".to_string())
        );
        assert_eq!(desktop_exec_program(""), None);
        assert_eq!(desktop_exec_program("\"unterminated"), None);
    }

    #[test]
    fn mime_xml_matches_the_packaging_definition() {
        let xml = linux_mime_xml();
        assert!(xml.contains("<mime-type type=\"application/x-scarpa\">"));
        assert!(xml.contains("<glob pattern=\"*.scarpa\"/>"));
        assert!(xml.contains("<match value=\"SCMB\" type=\"string\" offset=\"0\"/>"));
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("packaging")
            .join("linux")
            .join("scarpa.xml");
        if let Ok(on_disk) = std::fs::read_to_string(&path) {
            assert_eq!(xml.replace("\r\n", "\n"), on_disk.replace("\r\n", "\n"));
        }
    }

    #[test]
    fn link_helpers_cover_create_keep_and_conflict() {
        let home = Path::new("/home/a");
        assert_eq!(
            bin_link_path(home),
            home.join(".local").join("bin").join("scarpa-ui")
        );
        let target = Path::new("/home/a/.local/share/scarpa/bin/scarpa-ui");
        assert_eq!(bin_link_action(None, false, target), LinkAction::Create);
        assert_eq!(
            bin_link_action(Some(target), true, target),
            LinkAction::AlreadyOurs
        );
        assert_eq!(
            bin_link_action(Some(Path::new("/other/scarpa-ui")), true, target),
            LinkAction::Conflict
        );
        assert_eq!(
            bin_link_action(Some(target), false, target),
            LinkAction::Conflict
        );
        assert!(should_create_bin_link(false, true));
        assert!(should_create_bin_link(true, false));
        assert!(!should_create_bin_link(false, false));
        let xdg = Path::new("/data/xdg");
        assert_eq!(
            desktop_file_path(xdg),
            xdg.join("applications").join("scarpa.desktop")
        );
        assert_eq!(
            mime_file_path(xdg),
            xdg.join("mime").join("packages").join("scarpa.xml")
        );
    }
}
