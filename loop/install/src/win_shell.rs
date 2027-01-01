//! Windows shell integration: pure plan/model (tested on every host) and
//! direct Win32 implementation (COM `IShellLinkW` + `IPersistFile`, HKCU
//! registry, no PowerShell/cmd/reg.exe scripts).
//!
//! Contract note: `docs/paper-loop/installer.md` writes the plan file
//! extension as `.scarra`, but the product format, `install-update.md`, the
//! macOS `Info.plist`, the Linux MIME glob and the existing NSIS installer all
//! use `.scarpa`. This module registers the real extension `.scarpa` and records
//! the discrepancy in `docs/research/installer-build.md`.

use std::path::{Path, PathBuf};

fn windows_ui_binary(root: &Path) -> PathBuf {
    root.join("bin").join("scarpa-ui.exe")
}

fn windows_uninstaller_binary(root: &Path) -> PathBuf {
    root.join("scarpa-uninstall.exe")
}

pub const REG_SOFTWARE_SCARPA: &str = r"Software\Scarpa";
pub const REG_UNINSTALL_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Scarpa";
pub const REG_PROGID_KEY: &str = r"Software\Classes\Scarpa.Plan";
pub const REG_ASSOC_COMMAND_KEY: &str = r"Software\Classes\Scarpa.Plan\shell\open\command";
pub const REG_ASSOC_ICON_KEY: &str = r"Software\Classes\Scarpa.Plan\DefaultIcon";
pub const REG_EXT_KEY: &str = r"Software\Classes\.scarpa";
pub const PROGID: &str = "Scarpa.Plan";
pub const DISPLAY_NAME: &str = "Scarpa";
pub const PUBLISHER: &str = "Scarpa";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegValue {
    Sz(String),
    Dword(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegWrite {
    /// HKCU-relative key path.
    pub key: &'static str,
    /// Value name; empty string means the key's default value.
    pub value: String,
    pub data: RegValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsShellPlan {
    pub shortcut_path: PathBuf,
    pub shortcut_target: PathBuf,
    pub shortcut_working_dir: PathBuf,
    pub shortcut_description: String,
    pub uninstaller_path: PathBuf,
    pub writes: Vec<RegWrite>,
}

/// `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Scarpa.lnk`.
pub fn start_menu_shortcut_path(appdata: &Path) -> PathBuf {
    appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Scarpa.lnk")
}

/// `"<root>\bin\scarpa-ui.exe" "%1"` (open command).
pub fn assoc_open_command(root: &Path) -> String {
    format!(
        "\"{}\" \"%1\"",
        windows_ui_binary(root).display()
    )
}

/// `"<root>\scarpa-uninstall.exe"`.
pub fn uninstall_string(root: &Path) -> String {
    format!(
        "\"{}\"",
        windows_uninstaller_binary(root).display()
    )
}

/// `"<root>\bin\scarpa-ui.exe",0`.
pub fn icon_location(root: &Path) -> String {
    format!("{},0", windows_ui_binary(root).display())
}

/// Pure construction of every shell-integration write for an install root.
pub fn windows_shell_plan(root: &Path, version: &str, appdata: &Path) -> WindowsShellPlan {
    let root_s = root.display().to_string();
    let ui = windows_ui_binary(root);
    let ui_s = ui.display().to_string();
    let uninstaller = windows_uninstaller_binary(root);
    let entry = |value: &str| RegValue::Sz(value.to_string());
    let mut writes = vec![
        RegWrite {
            key: REG_SOFTWARE_SCARPA,
            value: "InstallDir".to_string(),
            data: entry(&root_s),
        },
        RegWrite {
            key: REG_SOFTWARE_SCARPA,
            value: "Version".to_string(),
            data: entry(version),
        },
        RegWrite {
            key: REG_UNINSTALL_KEY,
            value: "DisplayName".to_string(),
            data: entry(DISPLAY_NAME),
        },
        RegWrite {
            key: REG_UNINSTALL_KEY,
            value: "DisplayVersion".to_string(),
            data: entry(version),
        },
        RegWrite {
            key: REG_UNINSTALL_KEY,
            value: "Publisher".to_string(),
            data: entry(PUBLISHER),
        },
        RegWrite {
            key: REG_UNINSTALL_KEY,
            value: "InstallLocation".to_string(),
            data: entry(&root_s),
        },
        RegWrite {
            key: REG_UNINSTALL_KEY,
            value: "DisplayIcon".to_string(),
            data: entry(&ui_s),
        },
        RegWrite {
            key: REG_UNINSTALL_KEY,
            value: "UninstallString".to_string(),
            data: entry(&uninstall_string(root)),
        },
        RegWrite {
            key: REG_UNINSTALL_KEY,
            value: "NoModify".to_string(),
            data: RegValue::Dword(1),
        },
        RegWrite {
            key: REG_UNINSTALL_KEY,
            value: "NoRepair".to_string(),
            data: RegValue::Dword(1),
        },
        RegWrite {
            key: REG_PROGID_KEY,
            value: String::new(),
            data: entry("Scarpa Plan"),
        },
        RegWrite {
            key: REG_ASSOC_ICON_KEY,
            value: String::new(),
            data: entry(&icon_location(root)),
        },
        RegWrite {
            key: REG_ASSOC_COMMAND_KEY,
            value: String::new(),
            data: entry(&assoc_open_command(root)),
        },
        RegWrite {
            key: REG_EXT_KEY,
            value: String::new(),
            data: entry(PROGID),
        },
    ];
    // Keep the closure's borrow simple; `entry` is only used above.
    let _ = &mut writes;
    WindowsShellPlan {
        shortcut_path: start_menu_shortcut_path(appdata),
        shortcut_target: ui,
        shortcut_working_dir: root.join("bin"),
        shortcut_description: DISPLAY_NAME.to_string(),
        uninstaller_path: uninstaller,
        writes,
    }
}

fn normalize_windows_path(text: &str) -> String {
    let replaced = text.replace('/', "\\");
    // Shell APIs may return extended-length (`\\?\C:\...`) or UNC (`\\?\UNC\server\share`)
    // paths; compare them as ordinary paths.
    let mut normalized = if let Some(rest) = replaced.strip_prefix("\\\\?\\UNC\\") {
        format!("\\\\{rest}")
    } else if let Some(rest) = replaced.strip_prefix("\\\\?\\") {
        rest.to_string()
    } else {
        replaced
    };
    while normalized.len() > 3 && normalized.ends_with('\\') {
        normalized.pop();
    }
    normalized.to_ascii_lowercase()
}

/// Case-insensitive Windows path comparison tolerant of `/` vs `\`, extended-length
/// prefixes, 8.3 short names and directory aliases (canonicalizes when both paths exist).
pub fn same_windows_path(a: &Path, b: &Path) -> bool {
    if normalize_windows_path(&a.to_string_lossy()) == normalize_windows_path(&b.to_string_lossy()) {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => {
            normalize_windows_path(&ca.to_string_lossy())
                == normalize_windows_path(&cb.to_string_lossy())
        }
        _ => false,
    }
}

/// Extract the executable path from a shell command line (`"C:\path\app.exe" "%1"`
/// or an unquoted first token).
pub fn parse_quoted_command_exe(command: &str) -> Option<String> {
    let t = command.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(rest) = t.strip_prefix('"') {
        let end = rest.find('"')?;
        let exe = &rest[..end];
        if exe.is_empty() {
            None
        } else {
            Some(exe.to_string())
        }
    } else {
        let end = t.find(char::is_whitespace).unwrap_or(t.len());
        let exe = &t[..end];
        if exe.is_empty() {
            None
        } else {
            Some(exe.to_string())
        }
    }
}

/// Does the association open command belong to this install root?
pub fn assoc_command_matches_root(root: &Path, open_command: &str) -> bool {
    match parse_quoted_command_exe(open_command) {
        Some(exe) => same_windows_path(Path::new(&exe), &windows_ui_binary(root)),
        None => false,
    }
}

/// Does `HKCU\Software\Scarpa\InstallDir` belong to this install root?
pub fn install_dir_matches_root(root: &Path, install_dir: Option<&str>) -> bool {
    match install_dir {
        Some(dir) if !dir.trim().is_empty() => same_windows_path(Path::new(dir), root),
        _ => false,
    }
}

/// Should the Uninstall key be removed for this root? Prefer InstallLocation;
/// fall back to parsing the UninstallString executable when it is absent.
pub fn uninstall_key_matches_root(
    root: &Path,
    install_location: Option<&str>,
    uninstall_command: Option<&str>,
) -> bool {
    if let Some(loc) = install_location.filter(|l| !l.trim().is_empty()) {
        if same_windows_path(Path::new(loc), root) {
            return true;
        }
    }
    if let Some(cmd) = uninstall_command {
        if let Some(exe) = parse_quoted_command_exe(cmd) {
            if same_windows_path(Path::new(&exe), &windows_uninstaller_binary(root)) {
                return true;
            }
        }
    }
    false
}

/// Is this shortcut target the UI binary of this install root?
pub fn shortcut_target_matches_root(root: &Path, target: &str) -> bool {
    same_windows_path(Path::new(target), &windows_ui_binary(root))
}

/// Should `.scarpa` be deleted? Only when it still points at our ProgID and the
/// ProgID's open command belonged to this root.
pub fn should_remove_extension_key(ext_default_value: Option<&str>, progid_matched_root: bool) -> bool {
    progid_matched_root && ext_default_value == Some(PROGID)
}

/// Create the Start Menu shortcut and write HKCU registry values. Any failure
/// is a typed `Shell` error; the caller rolls back.
#[cfg(windows)]
pub fn apply_windows_integration(
    root: &Path,
    version: &str,
) -> crate::error::InstallResult<crate::shell::IntegrationReport> {
    use crate::error::InstallError;
    use crate::shell::IntegrationReport;
    imp::apply(root, version)
        .map_err(|(subject, reason)| InstallError::shell(subject, reason))
        .map(|actions| IntegrationReport { actions })
}

/// Remove the shortcut and HKCU values that belong to this install root.
#[cfg(windows)]
pub fn remove_windows_integration(
    root: &Path,
) -> crate::error::InstallResult<crate::shell::IntegrationReport> {
    use crate::error::InstallError;
    use crate::shell::IntegrationReport;
    imp::remove(root)
        .map_err(|(subject, reason)| InstallError::shell(subject, reason))
        .map(|actions| IntegrationReport { actions })
}

/// Installed version recorded in HKCU for this root, if any (fallback when
/// `install.json` is absent, e.g. installed by an older tool).
#[cfg(windows)]
pub fn registry_version_for_root(root: &Path) -> Option<String> {
    let dir = imp::reg_query_string(REG_SOFTWARE_SCARPA, "InstallDir")?;
    if !install_dir_matches_root(root, Some(&dir)) {
        return None;
    }
    imp::reg_query_string(REG_SOFTWARE_SCARPA, "Version")
}

/// Non-Windows hosts have no HKCU registry fallback.
#[cfg(not(windows))]
pub fn registry_version_for_root(_root: &Path) -> Option<String> {
    None
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::ptr::null_mut;

    use windows_sys::core::{GUID, HRESULT};
    use windows_sys::Win32::Foundation::{
        ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, RPC_E_CHANGED_MODE, S_FALSE, S_OK,
    };
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    use super::{
        assoc_command_matches_root, install_dir_matches_root, should_remove_extension_key,
        shortcut_target_matches_root, start_menu_shortcut_path, uninstall_key_matches_root,
        windows_shell_plan, RegValue, REG_ASSOC_COMMAND_KEY, REG_EXT_KEY, REG_PROGID_KEY,
        REG_SOFTWARE_SCARPA, REG_UNINSTALL_KEY,
    };

    const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    const IID_ISHELL_LINK_W: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
    const IID_IPERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn from_wide(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    // ---- Registry wrappers -------------------------------------------------

    /// Test/dev-only registry isolation: when `SCARPA_INSTALL_TEST_REGISTRY_ROOT`
    /// names `Software\ScarpaInstallTest[\<safe-segment>]`, every HKCU key this
    /// module reads or writes is prefixed with it. Nothing else is accepted.
    fn registry_prefix() -> String {
        let Ok(raw) = std::env::var("SCARPA_INSTALL_TEST_REGISTRY_ROOT") else {
            return String::new();
        };
        let trimmed = raw.trim().trim_end_matches('\\');
        let base = r"Software\ScarpaInstallTest";
        let ok = if trimmed == base {
            true
        } else if let Some(rest) = trimmed.strip_prefix(&format!("{base}\\")) {
            !rest.is_empty()
                && rest.split('\\').all(|seg| {
                    !seg.is_empty()
                        && seg
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                })
        } else {
            false
        };
        if ok {
            format!("{trimmed}\\")
        } else {
            String::new()
        }
    }

    fn reg_subkey(subkey: &str) -> String {
        format!("{}{}", registry_prefix(), subkey)
    }

    fn open_key(subkey: &str) -> Result<Option<HKEY>, u32> {
        let full = reg_subkey(subkey);
        let sub = wide(&full);
        let mut hkey: HKEY = null_mut();
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                0,
                KEY_READ,
                &mut hkey,
            )
        };
        if rc == ERROR_SUCCESS {
            Ok(Some(hkey))
        } else if rc == ERROR_FILE_NOT_FOUND {
            Ok(None)
        } else {
            Err(rc)
        }
    }

    pub fn reg_query_string(subkey: &str, value: &str) -> Option<String> {
        let hkey = open_key(subkey).ok()??;
        let name = wide(value);
        let mut ty: u32 = 0;
        let mut size: u32 = 0;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                name.as_ptr(),
                null_mut(),
                &mut ty,
                null_mut(),
                &mut size,
            )
        };
        if rc != ERROR_SUCCESS || size == 0 || ty != REG_SZ {
            unsafe { RegCloseKey(hkey) };
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let mut got = size;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                name.as_ptr(),
                null_mut(),
                &mut ty,
                buf.as_mut_ptr(),
                &mut got,
            )
        };
        unsafe { RegCloseKey(hkey) };
        if rc != ERROR_SUCCESS || ty != REG_SZ {
            return None;
        }
        let u16_len = (got as usize) / 2;
        let mut u16s = Vec::with_capacity(u16_len);
        for i in 0..u16_len {
            u16s.push(u16::from_le_bytes([buf[i * 2], buf[i * 2 + 1]]));
        }
        Some(from_wide(&u16s))
    }

    fn reg_set(subkey: &str, value: &str, data: &RegValue) -> Result<(), (String, String)> {
        let subject = format!("HKCU\\{}", reg_subkey(subkey));
        let sub = wide(&reg_subkey(subkey));
        let mut hkey: HKEY = null_mut();
        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                0,
                null_mut(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                null_mut(),
                &mut hkey,
                null_mut(),
            )
        };
        if rc != ERROR_SUCCESS {
            return Err((subject, format!("RegCreateKeyExW failed (code {rc})")));
        }
        let name = wide(value);
        let res = match data {
            RegValue::Sz(text) => {
                let w = wide(text);
                let bytes = w.len() * 2;
                let rc = unsafe {
                    RegSetValueExW(
                        hkey,
                        name.as_ptr(),
                        0,
                        REG_SZ,
                        w.as_ptr() as *const u8,
                        bytes as u32,
                    )
                };
                if rc == ERROR_SUCCESS {
                    Ok(())
                } else {
                    Err((subject.clone(), format!("RegSetValueExW({value:?}) failed (code {rc})")))
                }
            }
            RegValue::Dword(v) => {
                let bytes = v.to_le_bytes();
                let rc = unsafe {
                    RegSetValueExW(
                        hkey,
                        name.as_ptr(),
                        0,
                        REG_DWORD,
                        bytes.as_ptr(),
                        bytes.len() as u32,
                    )
                };
                if rc == ERROR_SUCCESS {
                    Ok(())
                } else {
                    Err((subject.clone(), format!("RegSetValueExW({value:?}) failed (code {rc})")))
                }
            }
        };
        unsafe { RegCloseKey(hkey) };
        res
    }

    fn reg_delete_tree(subkey: &str) -> Result<(), (String, String)> {
        let full = reg_subkey(subkey);
        let subject = format!("HKCU\\{full}");
        let sub = wide(&full);
        let rc = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, sub.as_ptr()) };
        if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err((subject, format!("RegDeleteTreeW failed (code {rc})")))
        }
    }

    // ---- COM IShellLinkW / IPersistFile -----------------------------------

    unsafe fn vtable_fn<T: Copy>(obj: *mut c_void, index: usize) -> T {
        let vtbl = *(obj as *const *const *const c_void);
        let slot = *vtbl.add(index);
        std::mem::transmute_copy::<*const c_void, T>(&slot)
    }

    unsafe fn com_release(obj: *mut c_void) {
        if !obj.is_null() {
            type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
            let f: ReleaseFn = vtable_fn(obj, 2);
            f(obj);
        }
    }

    struct ComGuard {
        uninit: bool,
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.uninit {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn com_init() -> Result<ComGuard, String> {
        let hr: HRESULT = unsafe {
            CoInitializeEx(
                null_mut(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            )
        };
        if hr == S_OK || hr == S_FALSE {
            Ok(ComGuard { uninit: true })
        } else if hr == RPC_E_CHANGED_MODE {
            // COM is already initialized on this thread with another model;
            // ShellLink can still be created, and we must not uninitialize.
            Ok(ComGuard { uninit: false })
        } else {
            Err(format!("CoInitializeEx failed: HRESULT {hr:#010x}"))
        }
    }

    unsafe fn create_shell_link() -> Result<*mut c_void, String> {
        let mut link: *mut c_void = null_mut();
        let hr: HRESULT = CoCreateInstance(
            &CLSID_SHELL_LINK,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ISHELL_LINK_W,
            &mut link,
        );
        if hr < 0 || link.is_null() {
            return Err(format!(
                "CoCreateInstance(CLSID_ShellLink) failed: HRESULT {hr:#010x}"
            ));
        }
        Ok(link)
    }

    fn hresult_err(what: &str, hr: HRESULT) -> String {
        format!("{what} failed: HRESULT {hr:#010x}")
    }

    unsafe fn create_shortcut(
        link_path: &Path,
        target: &Path,
        workdir: &Path,
        description: &str,
    ) -> Result<(), String> {
        let _com = com_init()?;
        let link = create_shell_link()?;
        let result = (|| -> Result<(), String> {
            type SetPathFn = unsafe extern "system" fn(*mut c_void, *const u16) -> HRESULT;
            type SetDescriptionFn = unsafe extern "system" fn(*mut c_void, *const u16) -> HRESULT;
            type SetIconLocationFn =
                unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HRESULT;
            type QueryInterfaceFn =
                unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
            type SaveFn = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HRESULT;

            let w_target = wide(&target.to_string_lossy());
            let f_set_path: SetPathFn = vtable_fn(link, 20);
            let hr = f_set_path(link, w_target.as_ptr());
            if hr < 0 {
                return Err(hresult_err("IShellLinkW::SetPath", hr));
            }
            let w_work = wide(&workdir.to_string_lossy());
            let f_set_work: SetPathFn = vtable_fn(link, 9);
            let hr = f_set_work(link, w_work.as_ptr());
            if hr < 0 {
                return Err(hresult_err("IShellLinkW::SetWorkingDirectory", hr));
            }
            let w_desc = wide(description);
            let f_set_desc: SetDescriptionFn = vtable_fn(link, 7);
            let hr = f_set_desc(link, w_desc.as_ptr());
            if hr < 0 {
                return Err(hresult_err("IShellLinkW::SetDescription", hr));
            }
            let f_set_icon: SetIconLocationFn = vtable_fn(link, 17);
            let hr = f_set_icon(link, w_target.as_ptr(), 0);
            if hr < 0 {
                return Err(hresult_err("IShellLinkW::SetIconLocation", hr));
            }
            let mut persist: *mut c_void = null_mut();
            let f_qi: QueryInterfaceFn = vtable_fn(link, 0);
            let hr = f_qi(link, &IID_IPERSIST_FILE, &mut persist);
            if hr < 0 || persist.is_null() {
                return Err(format!(
                    "QueryInterface(IPersistFile) failed: HRESULT {hr:#010x}"
                ));
            }
            let w_link = wide(&link_path.to_string_lossy());
            let f_save: SaveFn = vtable_fn(persist, 6);
            let hr = f_save(persist, w_link.as_ptr(), 1);
            com_release(persist);
            if hr < 0 {
                return Err(hresult_err("IPersistFile::Save", hr));
            }
            Ok(())
        })();
        com_release(link);
        result
    }

    unsafe fn read_shortcut_target(link_path: &Path) -> Result<PathBuf, String> {
        let _com = com_init()?;
        let link = create_shell_link()?;
        let result = (|| -> Result<PathBuf, String> {
            type QueryInterfaceFn =
                unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
            type LoadFn = unsafe extern "system" fn(*mut c_void, *const u16, u32) -> HRESULT;
            type GetPathFn = unsafe extern "system" fn(
                *mut c_void,
                *mut u16,
                i32,
                *mut c_void,
                u32,
            ) -> HRESULT;
            let mut persist: *mut c_void = null_mut();
            let f_qi: QueryInterfaceFn = vtable_fn(link, 0);
            let hr = f_qi(link, &IID_IPERSIST_FILE, &mut persist);
            if hr < 0 || persist.is_null() {
                return Err(format!(
                    "QueryInterface(IPersistFile) failed: HRESULT {hr:#010x}"
                ));
            }
            let w_link = wide(&link_path.to_string_lossy());
            let f_load: LoadFn = vtable_fn(persist, 5);
            let hr = f_load(persist, w_link.as_ptr(), 0);
            if hr < 0 {
                com_release(persist);
                return Err(hresult_err("IPersistFile::Load", hr));
            }
            let mut buf = [0u16; 1024];
            let f_get_path: GetPathFn = vtable_fn(link, 3);
            let hr = f_get_path(link, buf.as_mut_ptr(), buf.len() as i32, null_mut(), 0);
            com_release(persist);
            if hr < 0 {
                return Err(hresult_err("IShellLinkW::GetPath", hr));
            }
            let target = from_wide(&buf);
            if target.is_empty() {
                return Err("shortcut has an empty target path".to_string());
            }
            Ok(PathBuf::from(target))
        })();
        com_release(link);
        result
    }

    // ---- Integration entry points -----------------------------------------

    #[cfg(test)]
    pub(super) fn test_shortcut_roundtrip(
        link_path: &Path,
        target: &Path,
        workdir: &Path,
    ) -> Result<PathBuf, String> {
        unsafe {
            create_shortcut(link_path, target, workdir, "Scarpa test")?;
            read_shortcut_target(link_path)
        }
    }

    pub fn apply(root: &Path, version: &str) -> Result<Vec<String>, (String, String)> {
        let appdata = std::env::var("APPDATA")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| {
                (
                    "shortcut".to_string(),
                    "cannot determine %APPDATA% for the Start Menu shortcut".to_string(),
                )
            })?;
        let plan = windows_shell_plan(root, version, &appdata);
        let mut actions = Vec::new();
        if let Some(parent) = plan.shortcut_path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                (
                    plan.shortcut_path.display().to_string(),
                    format!("cannot create Start Menu Programs directory: {e}"),
                )
            })?;
        }
        unsafe {
            create_shortcut(
                &plan.shortcut_path,
                &plan.shortcut_target,
                &plan.shortcut_working_dir,
                &plan.shortcut_description,
            )
            .map_err(|reason| (plan.shortcut_path.display().to_string(), reason))?;
        }
        actions.push(format!("shortcut {}", plan.shortcut_path.display()));
        for w in &plan.writes {
            reg_set(w.key, &w.value, &w.data)?;
        }
        actions.push(format!(
            "registry HKCU\\{REG_SOFTWARE_SCARPA}, HKCU\\{REG_UNINSTALL_KEY}, HKCU\\{} (extension .scarpa)",
            REG_PROGID_KEY
        ));
        Ok(actions)
    }

    pub fn remove(root: &Path) -> Result<Vec<String>, (String, String)> {
        let mut actions = Vec::new();
        let install_dir = reg_query_string(REG_SOFTWARE_SCARPA, "InstallDir");
        let uninstall_location = reg_query_string(REG_UNINSTALL_KEY, "InstallLocation");
        let uninstall_command = reg_query_string(REG_UNINSTALL_KEY, "UninstallString");
        let open_command =
            reg_query_string(REG_ASSOC_COMMAND_KEY, "").unwrap_or_default();
        let ext_value = reg_query_string(REG_EXT_KEY, "");
        let install_matches = install_dir_matches_root(root, install_dir.as_deref());

        // Shortcut: remove only when it points at this root (or, if reading
        // the link failed, when HKCU\Software\Scarpa\InstallDir matches root).
        if let Ok(appdata) = std::env::var("APPDATA") {
            let shortcut = start_menu_shortcut_path(Path::new(&appdata));
            if shortcut.exists() {
                let target = unsafe { read_shortcut_target(&shortcut) };
                let remove_shortcut = match &target {
                    Ok(t) => shortcut_target_matches_root(root, &t.to_string_lossy()),
                    Err(_) => install_matches,
                };
                if remove_shortcut {
                    fs::remove_file(&shortcut).map_err(|e| {
                        (
                            shortcut.display().to_string(),
                            format!("cannot remove Start Menu shortcut: {e}"),
                        )
                    })?;
                    actions.push(format!("removed shortcut {}", shortcut.display()));
                }
            }
        }

        if install_matches {
            reg_delete_tree(REG_SOFTWARE_SCARPA)?;
            actions.push(format!("removed HKCU\\{REG_SOFTWARE_SCARPA}"));
        }
        if uninstall_key_matches_root(
            root,
            uninstall_location.as_deref(),
            uninstall_command.as_deref(),
        ) {
            reg_delete_tree(REG_UNINSTALL_KEY)?;
            actions.push(format!("removed HKCU\\{REG_UNINSTALL_KEY}"));
        }
        let progid_matches = !open_command.is_empty()
            && assoc_command_matches_root(root, &open_command);
        if progid_matches {
            reg_delete_tree(REG_PROGID_KEY)?;
            actions.push(format!("removed HKCU\\{REG_PROGID_KEY}"));
            if should_remove_extension_key(ext_value.as_deref(), true) {
                reg_delete_tree(REG_EXT_KEY)?;
                actions.push(format!("removed HKCU\\{REG_EXT_KEY}"));
            }
        }
        Ok(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_writes_expected_shortcut_registry_and_association() {
        let root = Path::new(r"C:\Users\a\AppData\Local\Programs\Scarpa");
        let appdata = Path::new(r"C:\Users\a\AppData\Roaming");
        let plan = windows_shell_plan(root, "0.1.0", appdata);
        assert_eq!(
            plan.shortcut_path,
            appdata
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Scarpa.lnk")
        );
        assert_eq!(plan.shortcut_target, root.join("bin").join("scarpa-ui.exe"));
        assert_eq!(plan.shortcut_working_dir, root.join("bin"));
        assert_eq!(plan.shortcut_description, "Scarpa");
        assert_eq!(
            plan.uninstaller_path,
            root.join("scarpa-uninstall.exe")
        );
        let find = |key: &str, value: &str| {
            plan.writes
                .iter()
                .find(|w| w.key == key && w.value == value)
                .map(|w| w.data.clone())
        };
        assert_eq!(
            find(REG_SOFTWARE_SCARPA, "InstallDir"),
            Some(RegValue::Sz(root.display().to_string()))
        );
        assert_eq!(
            find(REG_SOFTWARE_SCARPA, "Version"),
            Some(RegValue::Sz("0.1.0".to_string()))
        );
        let expected_uninstall = format!("\"{}\"", root.join("scarpa-uninstall.exe").display());
        assert_eq!(
            find(REG_UNINSTALL_KEY, "UninstallString"),
            Some(RegValue::Sz(expected_uninstall))
        );
        assert_eq!(find(REG_UNINSTALL_KEY, "DisplayName"), Some(RegValue::Sz("Scarpa".into())));
        assert_eq!(find(REG_UNINSTALL_KEY, "DisplayVersion"), Some(RegValue::Sz("0.1.0".into())));
        assert_eq!(find(REG_UNINSTALL_KEY, "Publisher"), Some(RegValue::Sz("Scarpa".into())));
        assert_eq!(
            find(REG_UNINSTALL_KEY, "InstallLocation"),
            Some(RegValue::Sz(root.display().to_string()))
        );
        assert_eq!(
            find(REG_UNINSTALL_KEY, "DisplayIcon"),
            Some(RegValue::Sz(
                root.join("bin").join("scarpa-ui.exe").display().to_string()
            ))
        );
        assert_eq!(find(REG_UNINSTALL_KEY, "NoModify"), Some(RegValue::Dword(1)));
        assert_eq!(find(REG_UNINSTALL_KEY, "NoRepair"), Some(RegValue::Dword(1)));
        assert_eq!(
            find(REG_ASSOC_COMMAND_KEY, ""),
            Some(RegValue::Sz(format!(
                "\"{}\" \"%1\"",
                root.join("bin").join("scarpa-ui.exe").display()
            )))
        );
        assert_eq!(find(REG_PROGID_KEY, ""), Some(RegValue::Sz("Scarpa Plan".into())));
        assert_eq!(
            find(REG_ASSOC_ICON_KEY, ""),
            Some(RegValue::Sz(format!(
                "{},0",
                root.join("bin").join("scarpa-ui.exe").display()
            )))
        );
        assert_eq!(find(REG_EXT_KEY, ""), Some(RegValue::Sz("Scarpa.Plan".into())));
        assert_eq!(REG_EXT_KEY, r"Software\Classes\.scarpa");
    }

    #[cfg(windows)]
    #[test]
    fn com_shell_link_creates_real_lnk_and_reads_target_back() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("Scarpa.lnk");
        let target = dir.path().join("bin").join("scarpa-ui.exe");
        let workdir = dir.path().join("bin");
        let read = imp::test_shortcut_roundtrip(&link, &target, &workdir).unwrap();
        assert!(link.is_file(), "shortcut was not written");
        assert!(link.metadata().unwrap().len() > 0);
        assert!(
            same_windows_path(&read, &target),
            "read target {read:?}, expected {target:?}"
        );
    }

    #[test]
    fn command_and_path_matching_helpers() {
        assert_eq!(
            parse_quoted_command_exe(r#""C:\A B\scarpa.exe" "%1""#),
            Some(r"C:\A B\scarpa.exe".to_string())
        );
        assert_eq!(
            parse_quoted_command_exe("C:\\A\\app.exe %1"),
            Some("C:\\A\\app.exe".to_string())
        );
        assert_eq!(parse_quoted_command_exe(""), None);
        assert_eq!(parse_quoted_command_exe("\"\""), None);
        assert!(same_windows_path(
            Path::new(r"C:\Users\A\Programs\Scarpa\"),
            Path::new("c:/users/a/programs/Scarpa")
        ));
        assert!(!same_windows_path(
            Path::new(r"C:\Users\A\Programs\Scarpa"),
            Path::new(r"C:\Users\A\Programs\ScarpaOther")
        ));
        assert!(same_windows_path(
            Path::new(r"\\?\C:\Users\A\Programs\Scarpa\bin\scarpa-ui.exe"),
            Path::new(r"c:\users\a\programs\scarpa\bin\scarpa-ui.exe")
        ));
        assert!(same_windows_path(
            Path::new(r"\\?\UNC\server\share\Scarpa\bin\scarpa-ui.exe"),
            Path::new(r"\\server\share\scarpa\bin\scarpa-ui.exe")
        ));
        // Existing paths with a short/alias spelling canonicalize to the same file.
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real-dir");
        std::fs::create_dir_all(&real).unwrap();
        let file = real.join("scarpa-ui.exe");
        std::fs::write(&file, b"ui").unwrap();
        let canonical = std::fs::canonicalize(&file).unwrap();
        assert!(same_windows_path(&file, &canonical));
        let root = Path::new(r"C:\Users\A\Programs\Scarpa");
        let cmd = format!("\"{}\" \"%1\"", root.join("bin").join("scarpa-ui.exe").display());
        assert!(assoc_command_matches_root(root, &cmd));
        let other_cmd = r#""C:\Other\scarpa-ui.exe" "%1""#;
        assert!(!assoc_command_matches_root(root, other_cmd));
        assert!(install_dir_matches_root(root, Some(r"c:\users\a\programs\scarpa\")));
        assert!(!install_dir_matches_root(root, None));
        assert!(uninstall_key_matches_root(
            root,
            Some(&root.display().to_string()),
            None
        ));
        assert!(uninstall_key_matches_root(
            root,
            None,
            Some(&format!("\"{}\"", root.join("scarpa-uninstall.exe").display()))
        ));
        assert!(!uninstall_key_matches_root(root, Some(r"C:\Elsewhere"), None));
        let target = root.join("bin").join("scarpa-ui.exe");
        assert!(shortcut_target_matches_root(root, &target.display().to_string()));
        assert!(!shortcut_target_matches_root(root, r"C:\Other\scarpa-ui.exe"));
        assert!(should_remove_extension_key(Some("Scarpa.Plan"), true));
        assert!(!should_remove_extension_key(Some("Scarpa.Plan"), false));
        assert!(!should_remove_extension_key(Some("Other.App"), true));
        assert!(!should_remove_extension_key(None, true));
    }
}
