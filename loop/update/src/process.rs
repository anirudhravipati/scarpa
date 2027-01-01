//! Process guards and spawning: UI-running detection (pid or process name),
//! bounded wait for UI exit, fake-process-friendly UI relaunch, detached worker spawn.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessStatus, ProcessesToUpdate, System};

use crate::error::{UpdateError, UpdateResult};
use crate::net::CancelToken;

pub const DEFAULT_UI_NAMES: [&str; 2] = ["scarpa-ui", "scarpa-ui.exe"];
pub const DEFAULT_UI_EXIT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_HEALTH_TIMEOUT: Duration = Duration::from_secs(20);
pub const DEFAULT_HEALTH_POLL: Duration = Duration::from_millis(50);

fn refresh_all() -> System {
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All);
    sys
}

fn normalize_name(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

fn name_matches(process_name: &str, wanted: &[String]) -> bool {
    let pn = normalize_name(process_name);
    wanted.iter().any(|w| normalize_name(w) == pn)
}

fn process_alive(proc_: &sysinfo::Process) -> bool {
    !matches!(
        proc_.status(),
        ProcessStatus::Zombie | ProcessStatus::Dead
    )
}

pub fn pid_alive(pid: u32) -> bool {
    let sys = refresh_all();
    sys.process(Pid::from_u32(pid))
        .map(process_alive)
        .unwrap_or(false)
}

/// Matching named processes, excluding the current process.
pub fn running_named(names: &[String]) -> Vec<(u32, String)> {
    let sys = refresh_all();
    let own = std::process::id();
    let mut out = Vec::new();
    for (pid, proc_) in sys.processes() {
        let p = pid.as_u32();
        if p == own || !process_alive(proc_) {
            continue;
        }
        let name = proc_.name().to_string_lossy().to_string();
        if name_matches(&name, names) {
            out.push((p, name));
        }
    }
    out.sort_by_key(|(p, _)| *p);
    out
}

/// Currently running UI processes for the guard: explicit pid if given, else by name.
pub fn running_ui(pid: Option<u32>, names: &[String]) -> Vec<(u32, String)> {
    match pid {
        Some(p) => {
            if p != std::process::id() && pid_alive(p) {
                vec![(p, format!("pid {p}"))]
            } else {
                Vec::new()
            }
        }
        None => running_named(names),
    }
}

/// Wait up to `timeout` for the UI process(es) to exit. Returns true if none are
/// running, false on timeout, typed Cancelled if the cancel token fires.
pub fn wait_for_ui_exit(
    pid: Option<u32>,
    names: &[String],
    timeout: Duration,
    cancel: &CancelToken,
) -> UpdateResult<bool> {
    let started = Instant::now();
    loop {
        if running_ui(pid, names).is_empty() {
            return Ok(true);
        }
        if cancel.is_cancelled() {
            return Err(UpdateError::Cancelled(
                "cancelled while waiting for the UI process to exit".to_string(),
            ));
        }
        let elapsed = started.elapsed();
        if elapsed >= timeout {
            return Ok(false);
        }
        let remaining = timeout - elapsed;
        thread::sleep(remaining.min(Duration::from_millis(50)));
    }
}

/// If this process's parent is the Scarpa UI (e.g. `scarpa-update install` invoked
/// from Preferences), return its pid so the worker waits for that specific process.
pub fn current_parent_ui_pid(names: &[String]) -> Option<u32> {
    let sys = refresh_all();
    let own = Pid::from_u32(std::process::id());
    let parent_pid = sys.process(own)?.parent()?;
    let parent = sys.process(parent_pid)?;
    let name = parent.name().to_string_lossy().to_string();
    if name_matches(&name, names) {
        Some(parent_pid.as_u32())
    } else {
        None
    }
}

/// Spawn the UI binary. Fixture scripts (.cmd/.bat on Windows, .sh on Unix) are run
/// through the platform shell; real binaries are executed directly. The child always
/// receives `SCARPA_UPDATE_DATA_DIR=<data_dir>` (made absolute) so its `boot-ok.json`
/// lands in the same resolved data dir the apply worker uses, even for a custom
/// `--data-dir`.
pub fn spawn_ui(path: &Path, data_dir: &Path) -> UpdateResult<Child> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| UpdateError::io(path, &e))?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err(UpdateError::Process(format!(
            "UI binary {} is not a regular file",
            path.display()
        )));
    }
    let abs_data_dir = if data_dir.is_absolute() {
        data_dir.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(data_dir))
            .unwrap_or_else(|_| data_dir.to_path_buf())
    };
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let mut cmd = if cfg!(windows) && (ext == "cmd" || ext == "bat") {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(path);
        c
    } else if !cfg!(windows) && ext == "sh" {
        let mut c = Command::new("/bin/sh");
        c.arg(path);
        c
    } else {
        Command::new(path)
    };
    cmd.env(crate::state::DATA_DIR_ENV, &abs_data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn()
        .map_err(|e| UpdateError::Process(format!("failed to launch {}: {e}", path.display())))
}

/// Spawn the detached apply worker (no inherited stdio, new session/process group).
pub fn spawn_detached_worker(
    exe: &Path,
    args: &[String],
    envs: &[(String, String)],
) -> UpdateResult<u32> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                // New session so the worker outlives the caller's terminal/process group.
                let _ = libc_setsid();
                Ok(())
            });
        }
    }
    let child = cmd
        .spawn()
        .map_err(|e| UpdateError::Process(format!("failed to spawn apply worker: {e}")))?;
    Ok(child.id())
}

#[cfg(unix)]
unsafe fn libc_setsid() -> i32 {
    extern "C" {
        fn setsid() -> i32;
    }
    setsid()
}
