//! Process guard: find processes running from an installed payload directory
//! (UI / relay / agent / any payload binary) and wait bounded for them to exit.
//!
//! Direct OS APIs only: Toolhelp + `QueryFullProcessImageNameW` on Windows,
//! `/proc` on Linux, libproc `proc_listallpids`/`proc_pidpath` on macOS. No
//! `tasklist`/`ps` shelling out.

use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

pub const DEFAULT_PROCESS_WAIT: Duration = Duration::from_millis(3000);
pub const PROCESS_POLL_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningProcess {
    pub pid: u32,
    pub name: String,
    pub exe: PathBuf,
}

/// Is `exe` located inside `payload_dir`? Windows comparison is
/// case-insensitive and slash-normalized; Unix comparison is component-wise.
pub fn path_within_dir(exe: &Path, payload_dir: &Path) -> bool {
    if cfg!(windows) {
        let norm = |p: &Path| -> String {
            let replaced = p.to_string_lossy().replace('/', "\\");
            let mut s = replaced.as_str();
            while s.len() > 3 && s.ends_with('\\') {
                s = &s[..s.len() - 1];
            }
            s.to_ascii_lowercase()
        };
        let dir = norm(payload_dir);
        let file = norm(exe);
        let prefix = format!("{dir}\\");
        file.starts_with(&prefix)
    } else {
        let dir = payload_dir
            .canonicalize()
            .unwrap_or_else(|_| payload_dir.to_path_buf());
        let file = exe.canonicalize().unwrap_or_else(|_| exe.to_path_buf());
        file != dir && file.starts_with(&dir)
    }
}

/// Bounded human message naming at most 8 processes and truncating long text.
pub fn format_running_processes(processes: &[RunningProcess]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for p in processes.iter().take(8) {
        parts.push(format!("{} (pid {})", p.name, p.pid));
    }
    let mut text = parts.join(", ");
    if processes.len() > 8 {
        text.push_str(&format!(", and {} more", processes.len() - 8));
    }
    if text.len() > 512 {
        let mut cut = 509;
        while cut > 0 && !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        text.push_str("...");
    }
    text
}

/// Processes whose executable lives inside `payload_dir`, excluding this
/// process.
pub fn running_installed_processes(payload_dir: &Path) -> Vec<RunningProcess> {
    let mut list = running_processes_raw(payload_dir);
    list.sort_by_key(|p| p.pid);
    list
}

/// Poll until no process from `payload_dir` is running or `timeout` elapses.
/// Returns the remaining processes (empty on success).
pub fn wait_for_installed_processes(
    payload_dir: &Path,
    timeout: Duration,
) -> Vec<RunningProcess> {
    let started = Instant::now();
    loop {
        let running = running_installed_processes(payload_dir);
        if running.is_empty() {
            return running;
        }
        let elapsed = started.elapsed();
        if elapsed >= timeout {
            return running;
        }
        let remaining = timeout - elapsed;
        thread::sleep(remaining.min(PROCESS_POLL_INTERVAL));
    }
}

#[cfg(windows)]
fn running_processes_raw(payload_dir: &Path) -> Vec<RunningProcess> {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let mut out = Vec::new();
    let own = std::process::id();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry) != 0;
        while ok {
            let pid = entry.th32ProcessID;
            if pid != 0 && pid != own {
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if !handle.is_null() {
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    let got = QueryFullProcessImageNameW(
                        handle,
                        PROCESS_NAME_WIN32,
                        buf.as_mut_ptr(),
                        &mut len,
                    );
                    if got != 0 && len > 0 {
                        let exe = PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
                        if path_within_dir(&exe, payload_dir) {
                            let name = exe
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| "scarpa".to_string());
                            out.push(RunningProcess { pid, name, exe });
                        }
                    }
                    CloseHandle(handle);
                }
            }
            ok = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
    }
    out
}

#[cfg(target_os = "linux")]
fn running_processes_raw(payload_dir: &Path) -> Vec<RunningProcess> {
    use std::fs;
    let mut out = Vec::new();
    let own = std::process::id();
    let Ok(entries) = fs::read_dir("/proc") else {
        return out;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(name_s) = name.to_str() else { continue };
        let Ok(pid) = name_s.parse::<u32>() else { continue };
        if pid == own {
            continue;
        }
        let exe = match fs::read_link(e.path().join("exe")) {
            Ok(p) => p,
            Err(_) => continue,
        };
        if path_within_dir(&exe, payload_dir) {
            let comm = fs::read_to_string(e.path().join("comm"))
                .map(|s| s.trim().to_string())
                .ok()
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    exe.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                })
                .unwrap_or_else(|| "scarpa".to_string());
            out.push(RunningProcess {
                pid,
                name: comm,
                exe,
            });
        }
    }
    out
}

#[cfg(target_os = "macos")]
#[link(name = "proc")]
extern "C" {
    fn proc_listallpids(buffer: *mut std::ffi::c_void, buffersize: std::ffi::c_int) -> std::ffi::c_int;
    fn proc_pidpath(
        pid: std::ffi::c_int,
        buffer: *mut std::ffi::c_void,
        buffersize: u32,
    ) -> std::ffi::c_int;
}

#[cfg(target_os = "macos")]
fn running_processes_raw(payload_dir: &Path) -> Vec<RunningProcess> {
    use std::ffi::{c_int, c_void};
    use std::ptr::null_mut;

    let mut out = Vec::new();
    let own = std::process::id();
    unsafe {
        let estimate = proc_listallpids(null_mut(), 0);
        if estimate <= 0 {
            return out;
        }
        let mut pids = vec![0i32; estimate as usize + 64];
        let got = proc_listallpids(
            pids.as_mut_ptr() as *mut c_void,
            (pids.len() * std::mem::size_of::<i32>()) as c_int,
        );
        if got <= 0 {
            return out;
        }
        pids.truncate(got as usize);
        for pid in pids {
            if pid <= 0 || pid as u32 == own {
                continue;
            }
            let mut buf = [0u8; 4096];
            let len = proc_pidpath(pid, buf.as_mut_ptr() as *mut c_void, buf.len() as u32);
            if len <= 0 {
                continue;
            }
            let end = (len as usize).min(buf.len());
            let bytes = &buf[..end];
            let bytes = match bytes.iter().position(|&b| b == 0) {
                Some(zero) => &bytes[..zero],
                None => bytes,
            };
            let Ok(path) = std::str::from_utf8(bytes) else {
                continue;
            };
            if path.is_empty() {
                continue;
            }
            let exe = PathBuf::from(path);
            if path_within_dir(&exe, payload_dir) {
                let name = exe
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "scarpa".to_string());
                out.push(RunningProcess {
                    pid: pid as u32,
                    name,
                    exe,
                });
            }
        }
    }
    out
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn running_processes_raw(_payload_dir: &Path) -> Vec<RunningProcess> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_within_dir_distinguishes_siblings_and_trailing_separators() {
        let base = if cfg!(windows) {
            PathBuf::from(r"C:\Users\a\AppData\Local\Programs\Scarpa\bin")
        } else {
            PathBuf::from("/home/a/.local/share/scarpa/bin")
        };
        let sep = if cfg!(windows) { "\\" } else { "/" };
        let inside = base.join("scarpa-ui.exe");
        let nested = base.join("examples").join("gallery.json");
        let sibling = if cfg!(windows) {
            PathBuf::from(r"C:\Users\a\AppData\Local\Programs\Scarpa\bin2\scarpa-ui.exe")
        } else {
            PathBuf::from("/home/a/.local/share/scarpa/bin2/scarpa-ui")
        };
        assert!(path_within_dir(&inside, &base));
        assert!(path_within_dir(&nested, &base));
        assert!(!path_within_dir(&sibling, &base));
        assert!(!path_within_dir(&base, &base));
        // Trailing separator on the directory still matches.
        let base_sep = PathBuf::from(format!("{}{}", base.display(), sep));
        assert!(path_within_dir(&inside, &base_sep));
        #[cfg(windows)]
        {
            let upper = PathBuf::from(inside.to_string_lossy().to_uppercase());
            assert!(path_within_dir(&upper, &base));
            let slashes = PathBuf::from(inside.to_string_lossy().replace('\\', "/"));
            assert!(path_within_dir(&slashes, &base));
        }
    }

    #[test]
    fn process_message_is_bounded_and_lists_names_and_pids() {
        let list: Vec<RunningProcess> = (0..12)
            .map(|i| RunningProcess {
                pid: 100 + i,
                name: "scarpa-ui".to_string(),
                exe: PathBuf::from("x"),
            })
            .collect();
        let msg = format_running_processes(&list);
        assert!(msg.contains("scarpa-ui (pid 100)"));
        assert!(msg.contains("and 4 more"));
        assert!(!msg.contains("pid 108"));
        let long: Vec<RunningProcess> = vec![RunningProcess {
            pid: 1,
            name: "x".repeat(1000),
            exe: PathBuf::from("x"),
        }];
        let msg = format_running_processes(&long);
        assert!(msg.len() <= 512);
        assert!(msg.ends_with("..."));
        assert_eq!(
            format_running_processes(&[RunningProcess {
                pid: 7,
                name: "scarpa-relay".into(),
                exe: PathBuf::from("x")
            }]),
            "scarpa-relay (pid 7)"
        );
    }

    #[test]
    fn wait_returns_quickly_when_no_matching_process_exists() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("bin");
        std::fs::create_dir_all(&payload).unwrap();
        let start = Instant::now();
        let running = wait_for_installed_processes(&payload, Duration::from_millis(0));
        assert!(running.is_empty());
        assert!(start.elapsed() < Duration::from_secs(1));
        // Our own test executable is not inside the temp payload dir.
        assert!(running_installed_processes(&payload).is_empty());
    }
}
