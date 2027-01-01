//! Subprocess bridge to the Blood authority (`scarpa-loop`, `scarpa-sense`, `scarpa-trace`).
//!
//! Every plan read/write goes through the typed command envelope:
//! - previews run `scarpa-loop exec ... --preview` (zero side effects);
//! - batches run `scarpa-loop exec-batch ... --preview` or `--out`;
//! - commits are written to a scratch output and moved over the plan atomically by the caller.

use crate::error::{codes, AgentError, AgentResult};
use crate::util::{sha256_hex, unique_suffix};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The command envelope actor. `kind` is `human|agent|script`; `id` is a plan token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Actor {
    pub kind: String,
    pub id: String,
}

impl Actor {
    pub fn agent(id: &str) -> Actor {
        Actor {
            kind: "agent".to_string(),
            id: id.to_string(),
        }
    }

    pub fn script(id: &str) -> Actor {
        Actor {
            kind: "script".to_string(),
            id: id.to_string(),
        }
    }
}

/// One command in a proposed batch (actor/mode are supplied by the gate at execution time).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BatchCommand {
    pub name: String,
    pub version: u32,
    pub args: Value,
}

/// How a subprocess ended.
#[derive(Debug, Clone)]
pub struct ProcOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Handle to the `scarpa-loop` executable with a timeout and an optional cancel flag.
#[derive(Debug, Clone)]
pub struct LoopCli {
    pub exe: PathBuf,
    pub timeout: Duration,
    pub cancel: Option<Arc<AtomicBool>>,
}

impl LoopCli {
    pub fn new(exe: PathBuf, timeout: Duration, cancel: Option<Arc<AtomicBool>>) -> Self {
        LoopCli {
            exe,
            timeout,
            cancel,
        }
    }

    /// Run `scarpa-loop` with arguments, polling for timeout and cancellation.
    pub fn run_loop(&self, args: &[String], cwd: Option<&Path>) -> AgentResult<ProcOutput> {
        run_process(&self.exe, args, cwd, self.timeout, self.cancel.as_deref())
    }

    fn work_dir(&self, workspace: &Path) -> AgentResult<PathBuf> {
        let dir = workspace.join(".scarpa-agent").join("work");
        fs::create_dir_all(&dir).map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("cannot create workspace work directory '{}': {e}", dir.display()),
            )
        })?;
        Ok(dir)
    }

    /// Preview one command through the typed envelope (`exec --preview`). Zero side effects.
    pub fn exec_preview(
        &self,
        workspace: &Path,
        plan: &Path,
        name: &str,
        args: &Value,
        actor: &Actor,
    ) -> AgentResult<Value> {
        let base = crate::util::sha256_file(plan)?;
        let envelope = json!({
            "schema": "scarpa.command/1",
            "actor": actor,
            "mode": "preview",
            "name": name,
            "version": 1,
            "args": args,
            "base_sha256": base,
        });
        let dir = self.work_dir(workspace)?;
        let cmd_path = dir.join(format!("cmd-{}.json", unique_suffix()));
        let bytes = serde_json::to_vec_pretty(&envelope)
            .map_err(|e| AgentError::new(codes::IO, format!("cannot encode envelope: {e}")))?;
        fs::write(&cmd_path, bytes).map_err(|e| {
            AgentError::new(codes::IO, format!("cannot write '{}': {e}", cmd_path.display()))
        })?;
        let out = self.run_loop(
            &[
                "exec".to_string(),
                plan.display().to_string(),
                cmd_path.display().to_string(),
                "--preview".to_string(),
            ],
            Some(workspace),
        );
        let _ = fs::remove_file(&cmd_path);
        let out = out?;
        if out.exit_code == Some(0) {
            serde_json::from_str(&out.stdout).map_err(|e| {
                AgentError::new(
                    codes::LOOP_FAILED,
                    format!("scarpa-loop exec --preview printed invalid JSON: {e}"),
                )
            })
        } else {
            Err(loop_error("scarpa-loop", &out))
        }
    }

    fn write_batch(
        &self,
        _workspace: &Path,
        out_path: &Path,
        commands: &[BatchCommand],
        actor: &Actor,
        base_sha256: Option<&str>,
    ) -> AgentResult<()> {
        let mut cmds = Vec::with_capacity(commands.len());
        for c in commands {
            cmds.push(json!({
                "actor": actor,
                "mode": "commit",
                "name": c.name,
                "version": c.version,
                "args": c.args,
            }));
        }
        let mut batch = json!({
            "schema": "scarpa.command.batch/1",
            "commands": cmds,
        });
        if let Some(base) = base_sha256 {
            batch["base_sha256"] = Value::String(base.to_string());
        }
        let bytes = serde_json::to_vec_pretty(&batch)
            .map_err(|e| AgentError::new(codes::IO, format!("cannot encode batch: {e}")))?;
        fs::write(out_path, bytes).map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("cannot write batch '{}': {e}", out_path.display()),
            )
        })
    }

    /// Preview a batch of commands atomically in memory (`exec-batch --preview`).
    pub fn exec_batch_preview(
        &self,
        workspace: &Path,
        plan: &Path,
        commands: &[BatchCommand],
        actor: &Actor,
    ) -> AgentResult<Value> {
        let base = crate::util::sha256_file(plan)?;
        let dir = self.work_dir(workspace)?;
        let batch_path = dir.join(format!("batch-{}.json", unique_suffix()));
        let write_res = self.write_batch(workspace, &batch_path, commands, actor, Some(&base));
        if let Err(e) = write_res {
            let _ = fs::remove_file(&batch_path);
            return Err(e);
        }
        let out = self.run_loop(
            &[
                "exec-batch".to_string(),
                plan.display().to_string(),
                batch_path.display().to_string(),
                "--preview".to_string(),
            ],
            Some(workspace),
        );
        let _ = fs::remove_file(&batch_path);
        let out = out?;
        if out.exit_code == Some(0) {
            serde_json::from_str(&out.stdout).map_err(|e| {
                AgentError::new(
                    codes::LOOP_FAILED,
                    format!("scarpa-loop exec-batch --preview printed invalid JSON: {e}"),
                )
            })
        } else {
            Err(loop_error("scarpa-loop", &out))
        }
    }

    /// Commit a batch to `out_path` (caller moves it over the plan atomically on success).
    pub fn exec_batch_commit(
        &self,
        workspace: &Path,
        plan: &Path,
        out_path: &Path,
        commands: &[BatchCommand],
        actor: &Actor,
        base_sha256: Option<&str>,
    ) -> AgentResult<Value> {
        let dir = self.work_dir(workspace)?;
        let batch_path = dir.join(format!("batch-{}.json", unique_suffix()));
        let write_res = self.write_batch(workspace, &batch_path, commands, actor, base_sha256);
        if let Err(e) = write_res {
            let _ = fs::remove_file(&batch_path);
            return Err(e);
        }
        let out = self.run_loop(
            &[
                "exec-batch".to_string(),
                plan.display().to_string(),
                batch_path.display().to_string(),
                "--out".to_string(),
                out_path.display().to_string(),
            ],
            Some(workspace),
        );
        let _ = fs::remove_file(&batch_path);
        let out = out?;
        if out.exit_code == Some(0) {
            serde_json::from_str(&out.stdout).map_err(|e| {
                AgentError::new(
                    codes::LOOP_FAILED,
                    format!("scarpa-loop exec-batch printed invalid JSON: {e}"),
                )
            })
        } else {
            Err(loop_error("scarpa-loop", &out))
        }
    }

    /// Run `scarpa-loop report` and return its deterministic text output.
    pub fn report(&self, plan: &Path) -> AgentResult<String> {
        let out = self.run_loop(
            &["report".to_string(), plan.display().to_string()],
            plan.parent(),
        )?;
        if out.exit_code == Some(0) {
            Ok(out.stdout)
        } else {
            Err(loop_error("scarpa-loop", &out))
        }
    }

    /// Run `scarpa-loop export-json` into a scratch file and parse it.
    pub fn export_json(&self, workspace: &Path, plan: &Path) -> AgentResult<Value> {
        let dir = self.work_dir(workspace)?;
        let json_path = dir.join(format!("export-{}.json", unique_suffix()));
        let out = self.run_loop(
            &[
                "export-json".to_string(),
                plan.display().to_string(),
                json_path.display().to_string(),
            ],
            Some(workspace),
        );
        let out = match out {
            Ok(o) => o,
            Err(e) => {
                let _ = fs::remove_file(&json_path);
                return Err(e);
            }
        };
        if out.exit_code != Some(0) {
            let _ = fs::remove_file(&json_path);
            return Err(loop_error("scarpa-loop", &out));
        }
        let text = fs::read_to_string(&json_path).map_err(|e| {
            AgentError::new(
                codes::LOOP_FAILED,
                format!("cannot read export-json output '{}': {e}", json_path.display()),
            )
        })?;
        let _ = fs::remove_file(&json_path);
        serde_json::from_str(&text).map_err(|e| {
            AgentError::new(
                codes::LOOP_FAILED,
                format!("scarpa-loop export-json wrote invalid JSON: {e}"),
            )
        })
    }

    /// Atomically replace the plan with a committed output file (same directory rename).
    pub fn replace_plan_with(&self, plan: &Path, committed_out: &Path) -> AgentResult<()> {
        fs::rename(committed_out, plan).map_err(|e| {
            let _ = fs::remove_file(committed_out);
            AgentError::new(
                codes::IO,
                format!(
                    "cannot replace plan '{}' with committed output: {e}",
                    plan.display()
                ),
            )
        })
    }
}

/// Run a subprocess with timeout and optional cancellation; captures stdout/stderr.
pub fn run_process(
    exe: &Path,
    args: &[String],
    cwd: Option<&Path>,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> AgentResult<ProcOutput> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        if dir.is_dir() {
            cmd.current_dir(dir);
        }
    }
    let mut child = cmd.spawn().map_err(|e| {
        AgentError::new(
            codes::LOOP_UNAVAILABLE,
            format!("cannot spawn '{}': {e}", exe.display()),
        )
    })?;
    // Drain pipes on helper threads so a chatty child cannot deadlock on a full pipe.
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(p) = stdout_pipe.as_mut() {
            let mut bytes = Vec::new();
            let _ = p.read_to_end(&mut bytes);
            buf = String::from_utf8_lossy(&bytes).into_owned();
        }
        buf
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(p) = stderr_pipe.as_mut() {
            let mut bytes = Vec::new();
            let _ = p.read_to_end(&mut bytes);
            buf = String::from_utf8_lossy(&bytes).into_owned();
        }
        buf
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AgentError::new(
                    codes::LOOP_FAILED,
                    format!("cannot wait for '{}': {e}", exe.display()),
                ));
            }
        }
        if let Some(flag) = cancel {
            if flag.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AgentError::new(codes::CANCELLED, "run cancelled"));
            }
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(AgentError::new(
                codes::TIMEOUT,
                format!(
                    "'{}' exceeded the time budget ({} ms)",
                    exe.display(),
                    timeout.as_millis()
                ),
            ));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();
    Ok(ProcOutput {
        exit_code: status.and_then(|s| s.code()),
        stdout,
        stderr,
    })
}

/// Extract the reason from `scarpa-loop for <path>: <reason>` and classify it.
pub fn loop_error(program: &str, out: &ProcOutput) -> AgentError {
    let stderr = out.stderr.trim();
    let line = stderr
        .lines()
        .find(|l| l.starts_with(program))
        .unwrap_or(stderr);
    let marker = format!("{program} for ");
    let reason = if let Some(rest) = line.strip_prefix(&marker) {
        match rest.find(": ") {
            Some(idx) => rest[idx + 2..].to_string(),
            None => rest.to_string(),
        }
    } else {
        line.to_string()
    };
    let reason = if reason.is_empty() {
        format!("scarpa-loop exited with {:?}", out.exit_code)
    } else {
        reason
    };
    let lower = reason.to_ascii_lowercase();
    let code = if lower.contains("stale base") {
        codes::STALE_BASE
    } else if lower.contains("unknown command") {
        codes::UNKNOWN_COMMAND
    } else if lower.contains("missing arg") || lower.contains("unknown arg") || lower.contains("unknown field") {
        codes::INVALID_ARGS
    } else {
        codes::LOOP_FAILED
    };
    AgentError::new(code, reason)
}

/// Compute the SHA-256 of a file, mapping failure to a typed error naming the file.
pub fn file_sha256(path: &Path) -> AgentResult<String> {
    crate::util::sha256_file(path)
}

/// Convenience: hash bytes (re-exported for tests).
pub fn bytes_sha256(bytes: &[u8]) -> String {
    sha256_hex(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_loop_error_reason() {
        let out = ProcOutput {
            exit_code: Some(1),
            stdout: String::new(),
            stderr: "scarpa-loop for C:\\x\\cmd.json: unknown command 'drawing.bogus'\n".to_string(),
        };
        let err = loop_error("scarpa-loop", &out);
        assert_eq!(err.code, codes::UNKNOWN_COMMAND);
        assert_eq!(err.message, "unknown command 'drawing.bogus'");

        let out = ProcOutput {
            exit_code: Some(1),
            stdout: String::new(),
            stderr: "scarpa-loop for plan.scarpa: stale base revision\n".to_string(),
        };
        let err = loop_error("scarpa-loop", &out);
        assert_eq!(err.code, codes::STALE_BASE);
        assert_eq!(err.message, "stale base revision");
    }
}
