//! Shared test helpers: tiny fake "engine" scripts (Windows `.cmd` via cmd.exe, Unix `.sh`),
//! used to exercise timeouts, cancellation, bounded output capture and argv safety without
//! needing a real speech engine.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

#[cfg(windows)]
fn write_raw(dir: &Path, name: &str, content: &str) -> PathBuf {
    let path = dir.join(format!("{name}.cmd"));
    fs::write(&path, content).unwrap();
    path
}

#[cfg(not(windows))]
fn write_raw(dir: &Path, name: &str, content: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(format!("{name}.sh"));
    fs::write(&path, content).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// A fake engine that sleeps for `sleep_secs` seconds, then writes `done` to `marker`.
/// Used to prove a timed-out/cancelled child is killed before it can finish.
pub fn slow_script(dir: &Path, name: &str, sleep_secs: u32, marker: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        // ping waits ~1 s between replies; `>nul` keeps the child quiet. Use the full
        // System32 path: under `--features whisper` cargo prepends a >10 KB PATH (CMake
        // build dirs from whisper-rs-sys) which exceeds cmd.exe's PATH limit, so a bare
        // `ping` lookup would fail.
        let body = format!(
            "@echo off\r\n\"%SystemRoot%\\System32\\ping.exe\" -n {} 127.0.0.1 >nul\r\necho done>\"{}\"\r\nexit /b 0\r\n",
            sleep_secs + 1,
            marker.display()
        );
        write_raw(dir, name, &body)
    }
    #[cfg(not(windows))]
    {
        let body = format!(
            "#!/bin/sh\nsleep {sleep_secs}\nprintf done > '{}'\n",
            marker.display()
        );
        write_raw(dir, name, &body)
    }
}

/// A fake engine that prints an optional `text:` line, then streams `stdout_bytes` bytes
/// to stdout and `stderr_bytes` bytes to stderr (to test bounded capture and draining).
pub fn output_script(
    dir: &Path,
    name: &str,
    stdout_head: Option<&str>,
    stdout_bytes: usize,
    stderr_bytes: usize,
) -> PathBuf {
    let out_file = dir.join(format!("{name}.stdout.txt"));
    let err_file = dir.join(format!("{name}.stderr.txt"));
    if stdout_bytes > 0 {
        let line = format!("{}\n", "x".repeat(63));
        let count = stdout_bytes.div_ceil(line.len());
        fs::write(&out_file, line.repeat(count)).unwrap();
    }
    if stderr_bytes > 0 {
        let line = format!("{}\n", "e".repeat(63));
        let count = stderr_bytes.div_ceil(line.len());
        fs::write(&err_file, line.repeat(count)).unwrap();
    }
    #[cfg(windows)]
    {
        let mut body = String::from("@echo off\r\n");
        if let Some(head) = stdout_head {
            body.push_str(&format!("echo {head}\r\n"));
        }
        if stdout_bytes > 0 {
            body.push_str(&format!("type \"{}\"\r\n", out_file.display()));
        }
        if stderr_bytes > 0 {
            body.push_str(&format!("type \"{}\" 1>&2\r\n", err_file.display()));
        }
        body.push_str("exit /b 0\r\n");
        write_raw(dir, name, &body)
    }
    #[cfg(not(windows))]
    {
        let mut body = String::from("#!/bin/sh\n");
        if let Some(head) = stdout_head {
            body.push_str(&format!("printf '%s\\n' '{head}'\n"));
        }
        if stdout_bytes > 0 {
            body.push_str(&format!("cat '{}'\n", out_file.display()));
        }
        if stderr_bytes > 0 {
            body.push_str(&format!("cat '{}' >&2\n", err_file.display()));
        }
        write_raw(dir, name, &body)
    }
}

/// A fake engine that echoes its arguments on a `text: ARGS ...` line.
pub fn echo_args_script(dir: &Path, name: &str) -> PathBuf {
    #[cfg(windows)]
    {
        write_raw(
            dir,
            name,
            "@echo off\r\necho text: ARGS %*\r\nexit /b 0\r\n",
        )
    }
    #[cfg(not(windows))]
    {
        write_raw(dir, name, "#!/bin/sh\nprintf 'text: ARGS %s\\n' \"$*\"\n")
    }
}

/// A fake engine that prints `boom` on stderr and exits with code 3.
pub fn failing_script(dir: &Path, name: &str) -> PathBuf {
    #[cfg(windows)]
    {
        write_raw(
            dir,
            name,
            "@echo off\r\necho boom 1>&2\r\nexit /b 3\r\n",
        )
    }
    #[cfg(not(windows))]
    {
        write_raw(dir, name, "#!/bin/sh\necho boom >&2\nexit 3\n")
    }
}

/// Build a 16-bit PCM WAV byte buffer with an arbitrary sample rate (including implausible
/// ones for negative tests).
pub fn raw_wav_bytes(rate: u32, channels: u16, pcm: &[i16]) -> Vec<u8> {
    let data_bytes = pcm.len() * 2;
    let block_align = channels * 2;
    let byte_rate = rate * block_align as u32;
    let mut out = Vec::with_capacity(44 + data_bytes);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_bytes) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Names of `scarpa-speech-asr-*.wav` files currently in the OS temp directory.
pub fn temp_asr_files() -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir(std::env::temp_dir()) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("scarpa-speech-asr-") && name.ends_with(".wav") {
                names.push(name);
            }
        }
    }
    names
}

/// Files in `dir` whose name contains `contains` and ends with `.tmp`.
pub fn temp_sibling_files(dir: &Path, contains: &str) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.contains(contains) && name.ends_with(".tmp") {
                names.push(name);
            }
        }
    }
    names
}
