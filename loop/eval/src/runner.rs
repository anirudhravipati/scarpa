//! Process execution, binary discovery/build, and typed-failure checks.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

pub const LOOP_BIN: &str = "scarpa-loop";
pub const SENSE_BIN: &str = "scarpa-sense";

#[derive(Debug, Clone)]
pub struct CmdOutput {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
}

impl CmdOutput {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }

    pub fn exit_description(&self) -> String {
        match self.code {
            Some(c) => format!("exit {}", c),
            None => "terminated without an exit code".to_string(),
        }
    }
}

pub fn one_line_preview(text: &str) -> String {
    let cleaned = text
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    if cleaned.chars().count() > 400 {
        let mut s: String = cleaned.chars().take(400).collect();
        s.push('…');
        s
    } else {
        cleaned
    }
}

pub fn combined_output(out: &CmdOutput) -> String {
    let mut s = String::new();
    if !out.stdout.trim().is_empty() {
        s.push_str("--- stdout ---\n");
        s.push_str(&out.stdout);
        if !out.stdout.ends_with('\n') {
            s.push('\n');
        }
    }
    if !out.stderr.trim().is_empty() {
        s.push_str("--- stderr ---\n");
        s.push_str(&out.stderr);
        if !out.stderr.ends_with('\n') {
            s.push('\n');
        }
    }
    s
}

/// Run `exe args...` in `cwd`, capturing stdout/stderr/exit code and wall time.
/// Never uses a shell. Returns Err only when the process cannot be spawned.
pub fn run_command(exe: &Path, args: &[&str], cwd: &Path) -> Result<CmdOutput, String> {
    let started = Instant::now();
    let output = Command::new(exe)
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|e| format!("cannot run `{}`: {}", exe.display(), e))?;
    let duration_ms = started.elapsed().as_millis() as u64;
    Ok(CmdOutput {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        duration_ms,
    })
}

pub fn exe_file_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{}.exe", base)
    } else {
        base.to_string()
    }
}

pub fn default_sense_cache_dir() -> PathBuf {
    PathBuf::from("E:\\Projects\\.scarpa-cache\\cargo-target")
}

#[derive(Debug, Clone)]
pub struct Binaries {
    pub loop_exe: Result<PathBuf, String>,
    pub sense_exe: Result<PathBuf, String>,
}

impl Binaries {
    pub fn loop_path(&self) -> Result<&PathBuf, String> {
        self.loop_exe.as_ref().map_err(|e| e.clone())
    }

    pub fn sense_path(&self) -> Result<&PathBuf, String> {
        self.sense_exe.as_ref().map_err(|e| e.clone())
    }
}

fn locate_one(
    name: &str,
    env_key: &str,
    env: &dyn Fn(&str) -> Option<String>,
    candidates: Vec<PathBuf>,
) -> Result<PathBuf, String> {
    if let Some(val) = env(env_key) {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Ok(p);
            }
            return Err(format!(
                "missing binary {}: {} points to `{}` which does not exist",
                name,
                env_key,
                p.display()
            ));
        }
    }
    for c in &candidates {
        if c.is_file() {
            return Ok(c.clone());
        }
    }
    let searched = candidates
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "missing binary {}: set {} or build one of [{}] (run `scarpa-eval --build`)",
        name, env_key, searched
    ))
}

/// Locate `scarpa-loop` and `scarpa-sense`.
///
/// Precedence: env `SCARPA_LOOP_EXE`/`SCARPA_SENSE_EXE`; then
/// `<repo>/build/<bin>`; for the sensor also the cached release target dirs
/// (`E:\Projects\.scarpa-cache\cargo-target\release`, `$CARGO_TARGET_DIR/release`,
/// `loop/sense/target/release`).
pub fn locate_binaries_with(
    repo_root: &Path,
    sense_cache_target_dir: Option<&Path>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Binaries {
    let build = repo_root.join("build");
    let loop_candidates = vec![build.join(exe_file_name(LOOP_BIN))];
    let mut sense_candidates = vec![build.join(exe_file_name(SENSE_BIN))];
    if let Some(td) = sense_cache_target_dir {
        sense_candidates.push(td.join("release").join(exe_file_name(SENSE_BIN)));
    }
    if let Some(td) = env("CARGO_TARGET_DIR").filter(|s| !s.trim().is_empty()) {
        sense_candidates.push(
            PathBuf::from(td)
                .join("release")
                .join(exe_file_name(SENSE_BIN)),
        );
    }
    sense_candidates.push(
        repo_root
            .join("loop")
            .join("sense")
            .join("target")
            .join("release")
            .join(exe_file_name(SENSE_BIN)),
    );
    Binaries {
        loop_exe: locate_one(LOOP_BIN, "SCARPA_LOOP_EXE", env, loop_candidates),
        sense_exe: locate_one(SENSE_BIN, "SCARPA_SENSE_EXE", env, sense_candidates),
    }
}

pub fn locate_binaries(repo_root: &Path) -> Binaries {
    let cache = default_sense_cache_dir();
    locate_binaries_with(repo_root, Some(&cache), &|k| env::var(k).ok())
}

fn build_sense(repo_root: &Path) -> Result<(), String> {
    let dir = repo_root.join("loop").join("sense");
    if !dir.join("Cargo.toml").is_file() {
        println!(
            "scarpa-eval: --build: {} has no Cargo.toml yet; skipping scarpa-sense build",
            dir.display()
        );
        return Ok(());
    }
    println!("scarpa-eval: building scarpa-sense (cargo build --release)");
    let out = run_command(Path::new("cargo"), &["build", "--release"], &dir).map_err(|e| {
        format!(
            "scarpa-sense build: {} (is cargo on PATH? dot-source scripts/env.ps1)",
            e
        )
    })?;
    if !out.ok() {
        return Err(format!(
            "scarpa-sense build failed ({}):\n{}",
            out.exit_description(),
            combined_output(&out)
        ));
    }
    let target_dir = env::var("CARGO_TARGET_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.join("target"));
    let built = target_dir
        .join("release")
        .join(exe_file_name(SENSE_BIN));
    if !built.is_file() {
        return Err(format!(
            "cargo build --release succeeded but {} was not produced",
            built.display()
        ));
    }
    let dest = repo_root.join("build").join(exe_file_name(SENSE_BIN));
    fs::create_dir_all(dest.parent().unwrap())
        .map_err(|e| format!("cannot create {}: {}", dest.parent().unwrap().display(), e))?;
    fs::copy(&built, &dest).map_err(|e| {
        format!(
            "cannot copy {} to {}: {}",
            built.display(),
            dest.display(),
            e
        )
    })?;
    println!("scarpa-eval: built {}", dest.display());
    Ok(())
}

fn build_loop(repo_root: &Path) -> Result<(), String> {
    let dir = repo_root.join("loop");
    if !dir.join("package.blood").is_file() {
        println!(
            "scarpa-eval: --build: {} has no package.blood yet; skipping scarpa-loop build",
            dir.display()
        );
        return Ok(());
    }
    let dest = repo_root.join("build").join(exe_file_name(LOOP_BIN));
    fs::create_dir_all(dest.parent().unwrap())
        .map_err(|e| format!("cannot create {}: {}", dest.parent().unwrap().display(), e))?;
    let mut args: Vec<String> = Vec::new();
    if let Ok(db) = env::var("BLOOD_DB") {
        if !db.trim().is_empty() {
            args.push("--db".to_string());
            args.push(db);
        }
    }
    args.push("build".to_string());
    args.push("-o".to_string());
    args.push(dest.display().to_string());
    println!(
        "scarpa-eval: building scarpa-loop (blood build -o {})",
        dest.display()
    );
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let out = run_command(Path::new("blood"), &arg_refs, &dir).map_err(|e| {
        format!(
            "scarpa-loop build: {} (is blood on PATH? dot-source scripts/env.ps1)",
            e
        )
    })?;
    if !out.ok() {
        return Err(format!(
            "scarpa-loop build failed ({}):\n{}",
            out.exit_description(),
            combined_output(&out)
        ));
    }
    if !dest.is_file() {
        return Err(format!(
            "blood build reported success but {} was not produced",
            dest.display()
        ));
    }
    println!("scarpa-eval: built {}", dest.display());
    Ok(())
}

/// `--build`: build `scarpa-sense` with cargo (`loop/sense`) and `scarpa-loop`
/// with Blood (`loop/`, `blood --db $BLOOD_DB build -o build/scarpa-loop.exe`).
/// Missing source directories are skipped with a message.
pub fn build_binaries(repo_root: &Path) -> Result<(), String> {
    build_sense(repo_root)?;
    build_loop(repo_root)?;
    Ok(())
}

pub fn is_repo_root(dir: &Path) -> bool {
    let has_contract = dir
        .join("docs")
        .join("paper-loop")
        .join("v0-contract.md")
        .is_file()
        && dir.join("loop").is_dir();
    let has_eval = dir
        .join("loop")
        .join("eval")
        .join("Cargo.toml")
        .is_file()
        && dir.join("loop").join("src").is_dir();
    has_contract || has_eval
}

/// Find the worktree root from the current directory or the executable path.
pub fn find_repo_root() -> PathBuf {
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        starts.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(parent) = exe.parent() {
            starts.push(parent.to_path_buf());
        }
    }
    for start in &starts {
        for anc in start.ancestors() {
            if is_repo_root(anc) {
                return anc.to_path_buf();
            }
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Assert the contract's typed CLI failure: exit code 1, no output file
/// created, stderr contains `scarpa-loop for <path>: <non-empty reason>`.
pub fn check_typed_failure(
    out: &CmdOutput,
    tool: &str,
    path_hint: &str,
    output_path: &Path,
) -> Result<(), String> {
    if out.code != Some(1) {
        return Err(format!(
            "expected exit code 1 for rejected input ({}), got {}; stderr: {}; stdout: {}",
            path_hint,
            out.exit_description(),
            one_line_preview(&out.stderr),
            one_line_preview(&out.stdout)
        ));
    }
    if output_path.exists() {
        return Err(format!(
            "rejected input still produced output file `{}` (contract: no output on failure)",
            output_path.display()
        ));
    }
    let stderr = out.stderr.replace("\r\n", "\n");
    let typed = format!("{} for ", tool);
    let idx = stderr.find(&typed).ok_or_else(|| {
        format!(
            "stderr lacks typed diagnostic `{} for <path>: <reason>`; stderr: {}",
            tool,
            one_line_preview(&out.stderr)
        )
    })?;
    let after_tool = &stderr[idx + typed.len()..];
    let path_idx = after_tool.find(path_hint).ok_or_else(|| {
        format!(
            "typed diagnostic does not name `{}`; stderr: {}",
            path_hint,
            one_line_preview(&out.stderr)
        )
    })?;
    let after_path = after_tool[path_idx + path_hint.len()..].trim_start();
    let reason = after_path
        .strip_prefix(':')
        .ok_or_else(|| {
            format!(
                "typed diagnostic lacks `: <reason>` after `{}`; stderr: {}",
                path_hint,
                one_line_preview(&out.stderr)
            )
        })?
        .trim();
    if reason.is_empty() {
        return Err(format!(
            "typed diagnostic has an empty reason after `{}`: {}",
            path_hint,
            one_line_preview(&out.stderr)
        ));
    }
    Ok(())
}

/// Check a typed failure (exit 1, no output, `scarpa-loop for <path>: <reason>`)
/// whose reason must also mention `reason_fragment` (case-insensitive), e.g.
/// `not a plan file` for JSON/garbage plan inputs per the binary plan contract.
pub fn check_typed_failure_reason(
    out: &CmdOutput,
    tool: &str,
    path_hint: &str,
    output_path: &Path,
    reason_fragment: &str,
) -> Result<(), String> {
    check_typed_failure(out, tool, path_hint, output_path)?;
    let lower = out.stderr.to_ascii_lowercase();
    let needle = reason_fragment.to_ascii_lowercase();
    if !lower.contains(&needle) {
        return Err(format!(
            "typed diagnostic for `{}` does not mention `{}`; stderr: {}",
            path_hint,
            reason_fragment,
            one_line_preview(&out.stderr)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> TempDir {
            let n = COUNTER.fetch_add(1, Ordering::SeqCst);
            let p = env::temp_dir().join(format!(
                "scarpa-eval-test-{}-{}-{}",
                tag,
                std::process::id(),
                n
            ));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            TempDir(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"fake").unwrap();
    }

    #[test]
    fn env_override_wins_and_missing_env_target_is_typed() {
        let repo = TempDir::new("repo");
        let other = TempDir::new("other");
        let built = repo.path().join("build").join(exe_file_name(LOOP_BIN));
        let override_exe = other.path().join("custom-loop.exe");
        touch(&built);
        touch(&override_exe);
        let env_override = |k: &str| {
            if k == "SCARPA_LOOP_EXE" {
                Some(override_exe.display().to_string())
            } else {
                None
            }
        };
        let bins = locate_binaries_with(repo.path(), None, &env_override);
        assert_eq!(bins.loop_exe.unwrap(), override_exe);
        // Without env, the build directory is used.
        let none = |_: &str| None;
        let bins = locate_binaries_with(repo.path(), None, &none);
        assert_eq!(bins.loop_exe.unwrap(), built);
        // Env pointing at a missing file is a typed error, not a silent fallback.
        let bad_env = |k: &str| {
            if k == "SCARPA_LOOP_EXE" {
                Some(repo.path().join("nope.exe").display().to_string())
            } else {
                None
            }
        };
        let bins = locate_binaries_with(repo.path(), None, &bad_env);
        let err = bins.loop_exe.unwrap_err();
        assert!(err.contains("missing binary scarpa-loop"));
        assert!(err.contains("SCARPA_LOOP_EXE"));
    }

    #[test]
    fn sense_lookup_falls_back_to_cache_target_dir() {
        let repo = TempDir::new("repo2");
        let cache = TempDir::new("cache");
        let cached = cache.path().join("release").join(exe_file_name(SENSE_BIN));
        touch(&cached);
        let none = |_: &str| None;
        let bins = locate_binaries_with(repo.path(), Some(cache.path()), &none);
        assert_eq!(bins.sense_exe.unwrap(), cached);
        assert!(bins.loop_exe.is_err());
        // CARGO_TARGET_DIR also works without an explicit cache dir.
        let env_cargo = |k: &str| {
            if k == "CARGO_TARGET_DIR" {
                Some(cache.path().display().to_string())
            } else {
                None
            }
        };
        let bins = locate_binaries_with(repo.path(), None, &env_cargo);
        assert_eq!(bins.sense_exe.unwrap(), cached);
    }

    #[test]
    fn missing_binaries_produce_clear_typed_messages() {
        let repo = TempDir::new("repo3");
        let none = |_: &str| None;
        let bins = locate_binaries_with(repo.path(), None, &none);
        let e = bins.loop_exe.unwrap_err();
        assert!(e.contains("missing binary scarpa-loop"));
        assert!(e.contains("SCARPA_LOOP_EXE"));
        assert!(e.contains("--build"));
        let e = bins.sense_exe.unwrap_err();
        assert!(e.contains("missing binary scarpa-sense"));
        assert!(e.contains("SCARPA_SENSE_EXE"));
    }

    #[test]
    fn typed_failure_check_accepts_and_rejects_fake_outputs() {
        let dir = TempDir::new("typed");
        let out_path = dir.path().join("out.plan.json");
        let ok = CmdOutput {
            code: Some(1),
            stdout: String::new(),
            stderr: "scarpa-loop for malformed.json: invalid JSON at line 1\n".into(),
            duration_ms: 1,
        };
        check_typed_failure(&ok, "scarpa-loop", "malformed.json", &out_path).unwrap();

        let wrong_code = CmdOutput {
            code: Some(0),
            ..ok.clone()
        };
        assert!(check_typed_failure(&wrong_code, "scarpa-loop", "malformed.json", &out_path)
            .unwrap_err()
            .contains("expected exit code 1"));

        let no_prefix = CmdOutput {
            stderr: "error: invalid JSON\n".into(),
            ..ok.clone()
        };
        assert!(check_typed_failure(&no_prefix, "scarpa-loop", "malformed.json", &out_path)
            .unwrap_err()
            .contains("typed diagnostic"));

        let empty_reason = CmdOutput {
            stderr: "scarpa-loop for malformed.json:   \n".into(),
            ..ok.clone()
        };
        assert!(check_typed_failure(&empty_reason, "scarpa-loop", "malformed.json", &out_path)
            .unwrap_err()
            .contains("empty reason"));

        let wrong_path = CmdOutput {
            stderr: "scarpa-loop for other.json: bad\n".into(),
            ..ok.clone()
        };
        assert!(check_typed_failure(&wrong_path, "scarpa-loop", "malformed.json", &out_path)
            .unwrap_err()
            .contains("does not name"));

        fs::write(&out_path, b"partial").unwrap();
        assert!(check_typed_failure(&ok, "scarpa-loop", "malformed.json", &out_path)
            .unwrap_err()
            .contains("still produced output"));
    }

    #[test]
    fn typed_failure_reason_checks_contract_wording() {
        let dir = TempDir::new("typed-reason");
        let out_path = dir.path().join("out.scarpa");
        let json_plan = CmdOutput {
            code: Some(1),
            stdout: String::new(),
            stderr:
                "scarpa-loop for plan.json: not a plan file (binary .scarpa required)\n".into(),
            duration_ms: 1,
        };
        check_typed_failure_reason(
            &json_plan,
            "scarpa-loop",
            "plan.json",
            &out_path,
            "not a plan file",
        )
        .unwrap();
        // Case-insensitive fragment matching.
        check_typed_failure_reason(
            &json_plan,
            "scarpa-loop",
            "plan.json",
            &out_path,
            "NOT A PLAN FILE",
        )
        .unwrap();
        // Wrong wording fails even though the failure is otherwise typed.
        let other_reason = CmdOutput {
            stderr: "scarpa-loop for plan.json: invalid input\n".into(),
            ..json_plan.clone()
        };
        assert!(check_typed_failure_reason(
            &other_reason,
            "scarpa-loop",
            "plan.json",
            &out_path,
            "not a plan file"
        )
        .unwrap_err()
        .contains("does not mention"));
    }

    #[test]
    fn run_command_reports_exit_stdout_stderr_and_missing_exe() {
        // `cmd /C` is available on Windows; use current exe's directory check otherwise.
        #[cfg(windows)]
        {
            let dir = env::temp_dir();
            let out = run_command(Path::new("cmd"), &["/C", "echo hello"], &dir).unwrap();
            assert_eq!(out.code, Some(0));
            assert!(out.stdout.contains("hello"));
            let out = run_command(Path::new("cmd"), &["/C", "exit 3"], &dir).unwrap();
            assert_eq!(out.code, Some(3));
        }
        let dir = env::temp_dir();
        let err = run_command(Path::new("definitely-not-a-real-binary-xyz"), &[], &dir).unwrap_err();
        assert!(err.contains("cannot run"));
    }

    #[test]
    fn repo_root_marker_detection() {
        let dir = TempDir::new("root");
        assert!(!is_repo_root(dir.path()));
        fs::create_dir_all(dir.path().join("docs").join("paper-loop")).unwrap();
        fs::write(
            dir.path().join("docs").join("paper-loop").join("v0-contract.md"),
            b"x",
        )
        .unwrap();
        assert!(!is_repo_root(dir.path()));
        fs::create_dir_all(dir.path().join("loop")).unwrap();
        assert!(is_repo_root(dir.path()));
    }
}
