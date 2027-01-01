//! `cargo xtask` — Scarpa cross-platform build, test, packaging, manifest and
//! release-signing task runner.
//!
//! Commands:
//!   ci             Blood check/test/build + cargo test + build + eval harness + version smoke
//!   build          generate blood build info, build Blood core + all Rust crates into build/
//!   package        build + stage payload (examples + gallery.json) + platform packaging script
//!   manifest       write dist/scarpa-update.json and dist/SHA256SUMS.txt from packaged artifacts
//!   sign-manifest  Ed25519-sign scarpa-update.json with SCARPA_UPDATE_SIGNING_KEY (env only)
//!
//! This is repository tooling, not a shipped Scarpa product binary.

use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use base64::Engine as _;
use sha2::{Digest, Sha256};

/// Shipped binaries (flat in one directory; `.exe` suffix handled by `bin_name`).
const SHIPPED_BINS: &[&str] = &[
    "scarpa-ui",
    "scarpa-loop",
    "scarpa-speech",
    "scarpa-bridge",
    "scarpa-relay",
    "scarpa-agent",
    "scarpa-update",
];

/// Rust crates under `loop/` (Blood core is built separately).
const CRATES: &[&str] = &[
    "sense", "eval", "trace", "ui", "relay", "agent", "speech", "bridge", "update",
];

const BLOOD_VERSION: &str = "0.0.23";

const REPO_URL: &str = "https://github.com/anirudhravipati/scarpa";

const SUPPORTED_TARGETS: &[(&str, &str, &str, &str)] = &[
    // (target id, rust/blood triple, blood archive, blood sha256)
    (
        "windows-x64",
        "x86_64-pc-windows-msvc",
        "blood-0.0.23-windows-x86_64.zip",
        "5db3eb5c56217271f373b0000e5e6f8943a2eb22bf043af9d9da8aa95a2869dc",
    ),
    (
        "macos-arm64",
        "aarch64-apple-darwin",
        "blood-0.0.23-macos-arm64.tar.gz",
        "f211878a859e2c230a952092a10b07979783afc18d68ab321f4ea927c3e34355",
    ),
    (
        "linux-x64",
        "x86_64-unknown-linux-gnu",
        "blood-0.0.23-linux-x86_64.tar.gz",
        "22bc7b4896607dfc0d69dab91db54416b94367b81646e77d12054f682866ec9a",
    ),
];

struct ExampleSpec {
    source: &'static str,
    file: &'static str,
    title: &'static str,
    subtitle: &'static str,
    description: &'static str,
    badge: &'static str,
}

/// The nine shipped starter plans (six architect studies + three UI-0 examples).
/// Packaging copies them flattened into `<install>/examples/` and always writes
/// a normalized `gallery.json` whose `file` matches the basenames.
const EXAMPLES: &[ExampleSpec] = &[
    ExampleSpec {
        source: "examples/architects/scarpa-jointed-threshold.scarpa",
        file: "scarpa-jointed-threshold.scarpa",
        title: "Scarpa — Jointed Threshold",
        subtitle: "Carlo Scarpa study",
        description: "Jointed thresholds, layered stone reveals, reflecting water channel and basin, off-axis entry on stepping stones. Original authored geometry, not a survey or the architect's drawing.",
        badge: "Architect study",
    },
    ExampleSpec {
        source: "examples/architects/wright-hearth-court.scarpa",
        file: "wright-hearth-court.scarpa",
        title: "Wright — Hearth Court",
        subtitle: "Frank Lloyd Wright study",
        description: "Cruciform prairie plan around a masonry hearth, long horizontal wings with ribbon windows, textile-block terrace and walled entry court. Original authored geometry, not a survey or the architect's drawing.",
        badge: "Architect study",
    },
    ExampleSpec {
        source: "examples/architects/kahn-served-servant-square.scarpa",
        file: "kahn-served-servant-square.scarpa",
        title: "Kahn — Served / Servant Square",
        subtitle: "Louis Kahn study",
        description: "Thick-wall square plan with four corner servant towers, deep circular openings, central piers and inlay, reflecting pool. Original authored geometry, not a survey or the architect's drawing.",
        badge: "Architect study",
    },
    ExampleSpec {
        source: "examples/architects/lecorbusier-free-plan-ramp.scarpa",
        file: "lecorbusier-free-plan-ramp.scarpa",
        title: "Le Corbusier — Free Plan + Ramp",
        subtitle: "Le Corbusier study",
        description: "Free plan on a pilotis grid: service pod, curved screen wall, ribbon openings, ramp and roof-terrace outline, reflecting pool. Original authored geometry, not a survey or the architect's drawing.",
        badge: "Architect study",
    },
    ExampleSpec {
        source: "examples/architects/aalto-fan-courtyard.scarpa",
        file: "aalto-fan-courtyard.scarpa",
        title: "Aalto — Fan Courtyard",
        subtitle: "Alvar Aalto study",
        description: "Fan-shaped hall with radiating seating, curved reading wing around a wedge courtyard with reflecting pool, circular entrance hub and roof light wells. Original authored geometry, not a survey or the architect's drawing.",
        badge: "Architect study",
    },
    ExampleSpec {
        source: "examples/architects/utzon-additive-courtyard.scarpa",
        file: "utzon-additive-courtyard.scarpa",
        title: "Utzon — Additive Courtyard",
        subtitle: "Jørn Utzon study",
        description: "Additive courtyard house on a 36 mm module: alternating rooms and walled courts, a clear phase-by-phase side-adjacency rule. Original authored geometry, not a survey or the architect's drawing.",
        badge: "Architect study",
    },
    ExampleSpec {
        source: "loop/ui/examples/ui0-curves.scarpa",
        file: "ui0-curves.scarpa",
        title: "UI-0 — Curves",
        subtitle: "Curve and profile drafting demo",
        description: "UI-0 example with lines, polylines, arcs, circles, ellipses, splines and text across curve and profile layers.",
        badge: "UI-0 example",
    },
    ExampleSpec {
        source: "loop/ui/examples/ui0-model-sheet.scarpa",
        file: "ui0-model-sheet.scarpa",
        title: "UI-0 — Model + Sheet",
        subtitle: "Model space and sheet layout demo",
        description: "UI-0 example with model-space geometry and a sheet layout viewport.",
        badge: "UI-0 example",
    },
    ExampleSpec {
        source: "loop/ui/examples/ui0-tabs-overflow.scarpa",
        file: "ui0-tabs-overflow.scarpa",
        title: "UI-0 — Tabs Overflow",
        subtitle: "Multiple sheet tabs demo",
        description: "UI-0 example with several sheets so the tab strip overflows.",
        badge: "UI-0 example",
    },
];

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }
    let command = args[0].as_str();
    let rest = &args[1..];
    let result = match command {
        "ci" => cmd_ci(rest),
        "build" => cmd_build(rest),
        "package" => cmd_package(rest),
        "manifest" => cmd_manifest(rest),
        "sign-manifest" => cmd_sign_manifest(rest),
        other => Err(format!("unknown command '{other}' (run `cargo xtask --help`)")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}

fn print_help() {
    println!(
        "\
cargo xtask — Scarpa build, test, packaging and release tooling

USAGE:
  cargo xtask ci [--skip-blood] [--skip-cargo] [--skip-eval]
  cargo xtask build [--skip-blood] [--skip-cargo]
  cargo xtask package [--skip-build] [--dist DIR]
  cargo xtask manifest [--dist DIR] [--version VER] [--channel CH]
                       [--published-at RFC3339] [--notes-url URL] [--base-url URL]
  cargo xtask sign-manifest [--manifest FILE] [--out FILE]

Blood {BLOOD_VERSION} archives are pinned by SHA-256 in .github/actions/setup-scarpa and
in this tool (SUPPORTED_TARGETS). Release signing reads SCARPA_UPDATE_SIGNING_KEY from the
environment only; no key is ever read from repository files.
"
    );
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn find_root() -> Result<PathBuf, String> {
    if let Ok(root) = env::var("SCARPA_ROOT") {
        let p = PathBuf::from(root);
        if p.join("loop/package.blood").is_file() {
            return Ok(p);
        }
        return Err(format!("SCARPA_ROOT='{}' is not a Scarpa checkout", p.display()));
    }
    let mut dir = env::current_dir().map_err(|e| format!("cannot read cwd: {e}"))?;
    loop {
        if dir.join("loop/package.blood").is_file() && dir.join("loop/src/main.blood").is_file() {
            return Ok(dir);
        }
        if !dir.pop() {
            break;
        }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(root) = manifest.parent().and_then(|p| p.parent()) {
        if root.join("loop/package.blood").is_file() {
            return Ok(root.to_path_buf());
        }
    }
    Err("cannot locate repository root (run from the Scarpa checkout)".to_string())
}

fn read_version(root: &Path) -> Result<String, String> {
    let path = root.join("VERSION");
    let text = fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let version = text.trim().to_string();
    if version.is_empty() || version.contains(char::is_whitespace) {
        return Err(format!("{} must contain one non-empty SemVer token", path.display()));
    }
    let core = version.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
        return Err(format!(
            "{} must be SemVer like 0.1.0, got '{version}'",
            path.display()
        ));
    }
    Ok(version)
}

fn exe_suffix() -> &'static str {
    env::consts::EXE_SUFFIX
}

fn bin_name(name: &str) -> String {
    format!("{name}{}", exe_suffix())
}

fn host_target() -> Result<(&'static str, &'static str), String> {
    let found = match (env::consts::OS, env::consts::ARCH) {
        ("windows", "x86_64") => Some(("windows-x64", "x86_64-pc-windows-msvc")),
        ("macos", "aarch64") => Some(("macos-arm64", "aarch64-apple-darwin")),
        ("linux", "x86_64") => Some(("linux-x64", "x86_64-unknown-linux-gnu")),
        _ => None,
    };
    found.ok_or_else(|| {
        format!(
            "unsupported host {}-{}; supported targets are windows-x64, macos-arm64, linux-x64",
            env::consts::OS,
            env::consts::ARCH
        )
    })
}

fn blood_command(root: &Path) -> Command {
    let blood = env::var("BLOOD").unwrap_or_else(|_| "blood".to_string());
    let mut cmd = Command::new(blood);
    if let Ok(db) = env::var("BLOOD_DB") {
        if !db.is_empty() {
            cmd.arg("--db").arg(db);
        }
    }
    cmd.current_dir(root.join("loop"));
    cmd
}

fn cargo_command() -> Command {
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    Command::new(cargo)
}

fn run_checked(mut cmd: Command, label: &str) -> Result<(), String> {
    let program = cmd.get_program().to_string_lossy().to_string();
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().to_string())
        .collect();
    println!("+ {label}: {program} {}", args.join(" "));
    let status = cmd
        .status()
        .map_err(|e| format!("cannot run {label} ({program}): {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "{label} failed with {}",
            status
                .code()
                .map(|c| format!("exit code {c}"))
                .unwrap_or_else(|| "termination by signal".to_string())
        ))
    }
}

fn chmod_exec(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(path)
            .map_err(|e| format!("metadata {}: {e}", path.display()))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms)
            .map_err(|e| format!("chmod {}: {e}", path.display()))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 1024 * 64];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

fn parse_hex(s: &str) -> Option<Vec<u8>> {
    if s.is_empty() || s.len() % 2 != 0 {
        return None;
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks(2) {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn option_value(args: &[String], name: &str) -> Result<Option<String>, String> {
    let mut found = None;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == name {
            if found.is_some() {
                return Err(format!("{name} given more than once"));
            }
            i += 1;
            let value = args
                .get(i)
                .ok_or_else(|| format!("{name} needs a value"))?;
            found = Some(value.clone());
            i += 1;
        } else if let Some(rest) = arg.strip_prefix(&format!("{name}=")) {
            if found.is_some() {
                return Err(format!("{name} given more than once"));
            }
            found = Some(rest.to_string());
            i += 1;
        } else {
            i += 1;
        }
    }
    Ok(found)
}

fn reject_unknown(args: &[String], allowed_flags: &[&str], valued: &[&str]) -> Result<(), String> {
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if allowed_flags.contains(&arg.as_str()) {
            i += 1;
            continue;
        }
        if valued.contains(&arg.as_str()) {
            if i + 1 >= args.len() {
                return Err(format!("{arg} needs a value"));
            }
            i += 2;
            continue;
        }
        let is_known_equals = valued
            .iter()
            .any(|name| arg.starts_with(&format!("{name}=")));
        if is_known_equals {
            i += 1;
            continue;
        }
        return Err(format!("unknown argument '{arg}'"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Blood build-info generation
// ---------------------------------------------------------------------------

fn write_blood_build_info(root: &Path) -> Result<(), String> {
    let version = read_version(root)?;
    let content = format!(
        "/// Build metadata for the shipped `scarpa-loop` binary.\n\
         ///\n\
         /// Generated from the repository-root `VERSION` file by `cargo xtask build` /\n\
         /// `cargo xtask ci` (matching the checked-in value so a plain `blood build`\n\
         /// still works). The target triple comes from the compile-time target.\n\
         namespace scarpa.loop.build_info\n\
         \n\
         pub const VERSION: str = \"{version}\"\n\
         \n\
         /// Target triple of the supported release matrix.\n\
         pub fn target_triple() -> str {{\n\
         \x20   match std.os.target() {{\n\
         \x20       .Windows => \"x86_64-pc-windows-msvc\",\n\
         \x20       .MacOs => \"aarch64-apple-darwin\",\n\
         \x20       .Linux => \"x86_64-unknown-linux-gnu\",\n\
         \x20       .Wasm => \"wasm32-unknown-unknown\",\n\
         \x20   }}\n\
         }}\n"
    );
    let path = root.join("loop/src/build_info.blood");
    let existing = fs::read_to_string(&path).unwrap_or_default();
    if existing != content {
        fs::write(&path, content)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        println!("generated {} (version {version})", display_rel(root, &path));
    }
    Ok(())
}

fn display_rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| path.display().to_string())
}

// ---------------------------------------------------------------------------
// ci / build
// ---------------------------------------------------------------------------

fn cmd_ci(args: &[String]) -> Result<(), String> {
    reject_unknown(
        args,
        &["--skip-blood", "--skip-cargo", "--skip-eval"],
        &[],
    )?;
    let root = find_root()?;
    write_blood_build_info(&root)?;

    if !has_flag(args, "--skip-blood") {
        blood_check(&root)?;
        blood_test(&root)?;
    }
    if !has_flag(args, "--skip-cargo") {
        cargo_tests(&root)?;
    }
    let mut build_args: Vec<String> = Vec::new();
    if has_flag(args, "--skip-blood") {
        build_args.push("--skip-blood".to_string());
    }
    if has_flag(args, "--skip-cargo") {
        build_args.push("--skip-cargo".to_string());
    }
    cmd_build(&build_args)?;
    if !has_flag(args, "--skip-eval") {
        run_eval(&root)?;
    }
    verify_versions(&root)?;
    println!("xtask ci: OK");
    Ok(())
}

fn blood_check(root: &Path) -> Result<(), String> {
    let mut cmd = blood_command(root);
    cmd.args(["check", "--all-errors"]);
    run_checked(cmd, "blood check")
}

fn blood_test(root: &Path) -> Result<(), String> {
    let mut cmd = blood_command(root);
    cmd.args(["test", "--engine", "native", "--timeout", "180"]);
    run_checked(cmd, "blood test")
}

fn cargo_tests(root: &Path) -> Result<(), String> {
    for crate_name in CRATES {
        let dir = root.join("loop").join(crate_name);
        if !dir.join("Cargo.toml").is_file() {
            println!("xtask: skip cargo test loop/{crate_name}: crate not present");
            continue;
        }
        #[cfg(target_os = "linux")]
        let use_xvfb = *crate_name == "ui" && xvfb_run_available();
        #[cfg(not(target_os = "linux"))]
        let use_xvfb = false;

        if use_xvfb {
            let mut cmd = Command::new("xvfb-run");
            cmd.arg("-a")
                .arg(env::var("CARGO").unwrap_or_else(|_| "cargo".to_string()))
                .arg("test")
                .current_dir(&dir);
            cmd.env("LIBGL_ALWAYS_SOFTWARE", "1");
            run_checked(cmd, &format!("cargo test loop/{crate_name} (xvfb-run)"))?;
        } else {
            let mut cmd = cargo_command();
            cmd.arg("test").current_dir(&dir);
            run_checked(cmd, &format!("cargo test loop/{crate_name}"))?;
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn xvfb_run_available() -> bool {
    Command::new("xvfb-run")
        .arg("--help")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

fn cmd_build(args: &[String]) -> Result<(), String> {
    reject_unknown(args, &["--skip-blood", "--skip-cargo"], &[])?;
    let root = find_root()?;
    write_blood_build_info(&root)?;
    let build_dir = root.join("build");
    fs::create_dir_all(&build_dir)
        .map_err(|e| format!("cannot create {}: {e}", build_dir.display()))?;

    if !has_flag(args, "--skip-blood") {
        let abs_out = abs_path(&build_dir)?.join(bin_name("scarpa-loop"));
        let mut cmd = blood_command(&root);
        cmd.arg("build").arg("-o").arg(&abs_out);
        run_checked(cmd, "blood build scarpa-loop")?;
    }

    if !has_flag(args, "--skip-cargo") {
        for crate_name in CRATES {
            let dir = root.join("loop").join(crate_name);
            if !dir.join("Cargo.toml").is_file() {
                println!("xtask: skip build loop/{crate_name}: crate not present");
                continue;
            }
            let mut cmd = cargo_command();
            cmd.args(["build", "--release"]).current_dir(&dir);
            run_checked(cmd, &format!("cargo build --release loop/{crate_name}"))?;
            let release_dir = crate_release_dir(&root, &dir, crate_name);
            let bin = release_dir.join(bin_name(&format!("scarpa-{crate_name}")));
            if bin.is_file() {
                let dest = build_dir.join(bin_name(&format!("scarpa-{crate_name}")));
                fs::copy(&bin, &dest)
                    .map_err(|e| format!("cannot copy {} to {}: {e}", bin.display(), dest.display()))?;
                chmod_exec(&dest)?;
            } else {
                println!(
                    "xtask: warning: loop/{crate_name} built no binary at {}",
                    bin.display()
                );
            }
        }
    }

    println!("build/ artifacts:");
    let mut names: Vec<String> = fs::read_dir(&build_dir)
        .map_err(|e| format!("cannot list {}: {e}", build_dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with("scarpa-") && (n.ends_with(".exe") || !n.contains('.')))
        .collect();
    names.sort();
    for name in names {
        let path = build_dir.join(&name);
        let len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        println!("  {name}  {len} bytes");
    }
    Ok(())
}

fn abs_path(path: &Path) -> Result<PathBuf, String> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(env::current_dir()
            .map_err(|e| format!("cwd: {e}"))?
            .join(path))
    }
}

fn crate_release_dir(root: &Path, crate_dir: &Path, crate_name: &str) -> PathBuf {
    if let Ok(target) = env::var("CARGO_TARGET_DIR") {
        if !target.is_empty() {
            let p = PathBuf::from(target);
            let base = if p.is_absolute() {
                p
            } else {
                root.join(crate_dir.strip_prefix(root).unwrap_or(Path::new(crate_name))).join(p)
            };
            return base.join("release");
        }
    }
    crate_dir.join("target").join("release")
}

fn run_eval(root: &Path) -> Result<(), String> {
    let eval = root.join("build").join(bin_name("scarpa-eval"));
    if !eval.is_file() {
        println!("xtask: skip eval harness: {} not built", eval.display());
        return Ok(());
    }
    let loop_bin = root.join("build").join(bin_name("scarpa-loop"));
    let sense_bin = root.join("build").join(bin_name("scarpa-sense"));
    let mut cmd = Command::new(&eval);
    cmd.current_dir(root);
    if loop_bin.is_file() {
        cmd.env("SCARPA_LOOP_EXE", &loop_bin);
    }
    if sense_bin.is_file() {
        cmd.env("SCARPA_SENSE_EXE", &sense_bin);
    }
    run_checked(cmd, "scarpa-eval")
}

fn verify_versions(root: &Path) -> Result<(), String> {
    let version = read_version(root)?;
    let (_, triple) = host_target()?;
    let build_dir = root.join("build");
    let mut failures: Vec<String> = Vec::new();
    for name in SHIPPED_BINS {
        let path = build_dir.join(bin_name(name));
        if !path.is_file() {
            println!("xtask: version check skips {name} (not built)");
            continue;
        }
        let out = Command::new(&path)
            .arg("--version")
            .output()
            .map_err(|e| format!("cannot run {} --version: {e}", path.display()))?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let expected = format!("{name} {version} ({triple})");
        let got = stdout.trim();
        if !out.status.success() || got != expected || !stderr.trim().is_empty() {
            failures.push(format!(
                "{name} --version: exit {:?}, stdout {got:?}, stderr {:?}; expected {expected:?}",
                out.status.code(),
                stderr.trim()
            ));
        } else {
            println!("xtask: version ok: {got}");
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("version check failed:\n  {}", failures.join("\n  ")))
    }
}

// ---------------------------------------------------------------------------
// package
// ---------------------------------------------------------------------------

fn cmd_package(args: &[String]) -> Result<(), String> {
    reject_unknown(args, &["--skip-build"], &["--dist"])?;
    let root = find_root()?;
    let version = read_version(&root)?;
    let (target_id, _triple) = host_target()?;
    let dist_dir = match option_value(args, "--dist")? {
        Some(d) => abs_path(Path::new(&d))?,
        None => root.join("dist"),
    };
    fs::create_dir_all(&dist_dir)
        .map_err(|e| format!("cannot create {}: {e}", dist_dir.display()))?;

    if !has_flag(args, "--skip-build") {
        cmd_build(&[])?;
    }

    let payload_dir = dist_dir.join("payload").join(target_id);
    stage_payload(&root, &root.join("build"), &payload_dir, &version)?;

    let env_set = |cmd: &mut Command| {
        cmd.env("SCARPA_ROOT", &root)
            .env("SCARPA_VERSION", &version)
            .env("SCARPA_TARGET_ID", target_id)
            .env("SCARPA_PAYLOAD_DIR", &payload_dir)
            .env("SCARPA_DIST_DIR", &dist_dir)
            .env("SCARPA_PACKAGING_DIR", root.join("packaging"))
            .env("SCARPA_TOOL_BLOOD_VERSION", BLOOD_VERSION)
            .current_dir(&root);
    };

    match target_id {
        "windows-x64" => {
            let script = root.join("packaging/windows/package.ps1");
            if !script.is_file() {
                return Err(format!("missing packaging script {}", script.display()));
            }
            let mut cmd = Command::new("powershell");
            cmd.arg("-NoProfile")
                .arg("-ExecutionPolicy")
                .arg("Bypass")
                .arg("-File")
                .arg(&script)
                .arg("-Version")
                .arg(&version)
                .arg("-PayloadDir")
                .arg(&payload_dir)
                .arg("-DistDir")
                .arg(&dist_dir);
            env_set(&mut cmd);
            run_checked(cmd, "package windows-x64")?;
        }
        "macos-arm64" => {
            let script = root.join("packaging/macos/package.sh");
            if !script.is_file() {
                return Err(format!("missing packaging script {}", script.display()));
            }
            let mut cmd = Command::new("bash");
            cmd.arg(&script)
                .arg(&version)
                .arg(&payload_dir)
                .arg(&dist_dir);
            env_set(&mut cmd);
            run_checked(cmd, "package macos-arm64")?;
        }
        "linux-x64" => {
            let script = root.join("packaging/linux/package.sh");
            if !script.is_file() {
                return Err(format!("missing packaging script {}", script.display()));
            }
            let mut cmd = Command::new("bash");
            cmd.arg(&script)
                .arg(&version)
                .arg(&payload_dir)
                .arg(&dist_dir);
            env_set(&mut cmd);
            run_checked(cmd, "package linux-x64")?;
        }
        other => return Err(format!("unsupported target id {other}")),
    }

    println!("package {target_id} artifacts in {}:", dist_dir.display());
    let mut entries: Vec<String> = fs::read_dir(&dist_dir)
        .map_err(|e| format!("cannot list {}: {e}", dist_dir.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    entries.sort();
    for name in entries {
        println!("  {name}");
    }
    Ok(())
}

fn stage_payload(root: &Path, build_dir: &Path, payload_dir: &Path, _version: &str) -> Result<(), String> {
    if payload_dir.exists() {
        fs::remove_dir_all(payload_dir)
            .map_err(|e| format!("cannot clean {}: {e}", payload_dir.display()))?;
    }
    let examples_dir = payload_dir.join("examples");
    fs::create_dir_all(&examples_dir)
        .map_err(|e| format!("cannot create {}: {e}", examples_dir.display()))?;

    let mut copied = 0usize;
    for name in SHIPPED_BINS {
        let src = build_dir.join(bin_name(name));
        if !src.is_file() {
            if env::var("SCARPA_REQUIRE_ALL_SHIPPED").ok().as_deref() == Some("1") {
                return Err(format!(
                    "required shipped binary {} is missing from {} (SCARPA_REQUIRE_ALL_SHIPPED=1)",
                    name,
                    build_dir.display()
                ));
            }
            println!("xtask: warning: shipped binary {name} not built; omitted from payload");
            continue;
        }
        let dest = payload_dir.join(bin_name(name));
        fs::copy(&src, &dest)
            .map_err(|e| format!("cannot copy {} to {}: {e}", src.display(), dest.display()))?;
        chmod_exec(&dest)?;
        copied += 1;
    }
    if copied == 0 {
        return Err("no shipped binaries found in build/ (run cargo xtask build)".to_string());
    }
    for required in ["scarpa-loop", "scarpa-ui"] {
        if !payload_dir.join(bin_name(required)).is_file() {
            return Err(format!(
                "required binary {required} is missing from build/ (run cargo xtask build)"
            ));
        }
    }

    stage_examples(root, &examples_dir)?;
    println!(
        "staged {} binaries + {} examples in {}",
        copied,
        EXAMPLES.len(),
        payload_dir.display()
    );
    Ok(())
}

fn json_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

fn stage_examples(root: &Path, examples_dir: &Path) -> Result<(), String> {
    // Optional repo-root gallery.json supplies titles/blurbs; the packaged manifest is
    // always regenerated with flattened `file` basenames and no `source_path`.
    let root_gallery: Option<serde_json::Value> = fs::read_to_string(root.join("examples/gallery.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());

    let mut manifest_entries: Vec<String> = Vec::new();
    for spec in EXAMPLES {
        let src = root.join(spec.source);
        if !src.is_file() {
            return Err(format!("example missing: {}", src.display()));
        }
        let dest = examples_dir.join(spec.file);
        fs::copy(&src, &dest)
            .map_err(|e| format!("cannot copy {} to {}: {e}", src.display(), dest.display()))?;

        let mut title = spec.title.to_string();
        let mut subtitle = spec.subtitle.to_string();
        let mut description = spec.description.to_string();
        let mut badge = spec.badge.to_string();
        if let Some(entries) = root_gallery
            .as_ref()
            .and_then(|g| g.get("examples"))
            .and_then(|e| e.as_array())
        {
            for entry in entries {
                let file_match = entry
                    .get("file")
                    .and_then(|v| v.as_str())
                    .map(|f| Path::new(f).file_name().and_then(|n| n.to_str()) == Some(spec.file))
                    .unwrap_or(false);
                let source_match = entry
                    .get("source_path")
                    .and_then(|v| v.as_str())
                    .map(|f| Path::new(f).file_name().and_then(|n| n.to_str()) == Some(spec.file))
                    .unwrap_or(false);
                if file_match || source_match {
                    if let Some(v) = entry.get("title").and_then(|v| v.as_str()) {
                        title = v.to_string();
                    }
                    if let Some(v) = entry.get("subtitle").and_then(|v| v.as_str()) {
                        subtitle = v.to_string();
                    }
                    if let Some(v) = entry.get("description").and_then(|v| v.as_str()) {
                        description = v.to_string();
                    }
                    if let Some(v) = entry.get("badge").and_then(|v| v.as_str()) {
                        badge = v.to_string();
                    }
                    break;
                }
            }
        }
        manifest_entries.push(format!(
            "    {{\n      \"file\": {},\n      \"title\": {},\n      \"subtitle\": {},\n      \"description\": {},\n      \"badge\": {}\n    }}",
            json_string(spec.file),
            json_string(&title),
            json_string(&subtitle),
            json_string(&description),
            json_string(&badge)
        ));
    }
    let honesty = root_gallery
        .as_ref()
        .and_then(|g| g.get("honesty"))
        .and_then(|v| v.as_str());
    let honesty_line = honesty
        .map(|h| format!("  \"honesty\": {},\n", json_string(h)))
        .unwrap_or_default();
    let manifest = format!(
        "{{\n  \"schema\": \"scarpa.gallery/1\",\n{}  \"examples\": [\n{}\n  ]\n}}\n",
        honesty_line,
        manifest_entries.join(",\n")
    );
    let gallery_path = examples_dir.join("gallery.json");
    fs::write(&gallery_path, manifest)
        .map_err(|e| format!("cannot write {}: {e}", gallery_path.display()))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// manifest / sign-manifest
// ---------------------------------------------------------------------------

fn artifact_name(target_id: &str, version: &str) -> Result<String, String> {
    match target_id {
        "windows-x64" => Ok(format!("scarpa-{version}-windows-x64.zip")),
        "macos-arm64" => Ok(format!("scarpa-{version}-macos-arm64.tar.gz")),
        "linux-x64" => Ok(format!("scarpa-{version}-linux-x64.tar.gz")),
        other => Err(format!("unknown target id {other}")),
    }
}

fn cmd_manifest(args: &[String]) -> Result<(), String> {
    reject_unknown(
        args,
        &[],
        &[
            "--dist",
            "--version",
            "--channel",
            "--published-at",
            "--notes-url",
            "--base-url",
        ],
    )?;
    let root = find_root()?;
    let version = match option_value(args, "--version")? {
        Some(v) => v,
        None => read_version(&root)?,
    };
    let channel = option_value(args, "--channel")?.unwrap_or_else(|| "stable".to_string());
    let published_at = match option_value(args, "--published-at")? {
        Some(v) => v,
        None => {
            let secs = match env::var("SOURCE_DATE_EPOCH") {
                Ok(v) if !v.trim().is_empty() => v
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| format!("SOURCE_DATE_EPOCH is not an integer: '{v}'"))?,
                _ => std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| format!("system clock before epoch: {e}"))?
                    .as_secs(),
            };
            rfc3339_utc(secs)
        }
    };
    if !published_at.ends_with('Z') || published_at.len() < 20 {
        return Err(format!(
            "--published-at must be an RFC 3339 UTC timestamp like 2027-01-01T00:00:00Z, got '{published_at}'"
        ));
    }
    let notes_url = option_value(args, "--notes-url")?
        .unwrap_or_else(|| format!("{REPO_URL}/releases/tag/v{version}"));
    let base_url = option_value(args, "--base-url")?
        .unwrap_or_else(|| format!("{REPO_URL}/releases/download/v{version}"));
    let base_url = base_url.trim_end_matches('/').to_string();
    let dist = match option_value(args, "--dist")? {
        Some(d) => abs_path(Path::new(&d))?,
        None => root.join("dist"),
    };
    fs::create_dir_all(&dist)
        .map_err(|e| format!("cannot create {}: {e}", dist.display()))?;

    let mut missing: Vec<String> = Vec::new();
    let mut targets: Vec<(&str, String, String, u64)> = Vec::new();
    for (target_id, _triple, _archive, _sha) in SUPPORTED_TARGETS {
        let name = artifact_name(target_id, &version)?;
        let path = dist.join(&name);
        if !path.is_file() {
            missing.push(name);
            continue;
        }
        let sha = sha256_file(&path)?;
        let size = fs::metadata(&path)
            .map_err(|e| format!("metadata {}: {e}", path.display()))?
            .len();
        targets.push((target_id, name, sha, size));
    }
    if !missing.is_empty() {
        return Err(format!(
            "cannot write scarpa-update.json: missing packaged artifact(s) in {}: {}",
            dist.display(),
            missing.join(", ")
        ));
    }

    let mut text = String::new();
    text.push_str("{\n");
    text.push_str("  \"schema\": \"scarpa.update/1\",\n");
    text.push_str(&format!("  \"version\": {},\n", json_string(&version)));
    text.push_str(&format!("  \"channel\": {},\n", json_string(&channel)));
    text.push_str(&format!(
        "  \"published_at\": {},\n",
        json_string(&published_at)
    ));
    text.push_str(&format!("  \"notes_url\": {},\n", json_string(&notes_url)));
    text.push_str("  \"targets\": {\n");
    for (i, (target_id, name, sha, size)) in targets.iter().enumerate() {
        let url = format!("{base_url}/{name}");
        text.push_str(&format!(
            "    {}: {{\"url\": {}, \"sha256\": {}, \"size\": {}}}{}\n",
            json_string(target_id),
            json_string(&url),
            json_string(sha),
            size,
            if i + 1 == targets.len() { "" } else { "," }
        ));
    }
    text.push_str("  }\n}\n");

    // Validate our own JSON before writing.
    let parsed: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("internal error: generated manifest is not valid JSON: {e}"))?;
    if parsed.get("schema").and_then(|v| v.as_str()) != Some("scarpa.update/1") {
        return Err("internal error: manifest schema mismatch".to_string());
    }
    let manifest_path = dist.join("scarpa-update.json");
    fs::write(&manifest_path, &text)
        .map_err(|e| format!("cannot write {}: {e}", manifest_path.display()))?;
    let sums = write_sha256sums(&dist)?;
    println!(
        "wrote {} (version {version}, channel {channel}, {} targets) and {}",
        manifest_path.display(),
        targets.len(),
        sums.display()
    );
    Ok(())
}

fn is_release_asset(name: &str) -> bool {
    if name == "SHA256SUMS.txt" {
        return false;
    }
    if name.starts_with("scarpa-") {
        return name.ends_with(".zip")
            || name.ends_with(".tar.gz")
            || name.ends_with(".deb")
            || name == "scarpa-update.json"
            || name == "scarpa-update.json.sig";
    }
    if name.starts_with("Scarpa-") {
        return name.ends_with(".exe") || name.ends_with(".dmg");
    }
    false
}

fn write_sha256sums(dist: &Path) -> Result<PathBuf, String> {
    let mut names: Vec<String> = fs::read_dir(dist)
        .map_err(|e| format!("cannot list {}: {e}", dist.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| is_release_asset(n))
        .collect();
    names.sort();
    let mut out = String::new();
    for name in names {
        let sha = sha256_file(&dist.join(&name))?;
        out.push_str(&format!("{sha}  {name}\n"));
    }
    let path = dist.join("SHA256SUMS.txt");
    fs::write(&path, out).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path)
}

fn cmd_sign_manifest(args: &[String]) -> Result<(), String> {
    reject_unknown(args, &[], &["--manifest", "--out"])?;
    let root = find_root()?;
    let manifest_path = match option_value(args, "--manifest")? {
        Some(p) => abs_path(Path::new(&p))?,
        None => root.join("dist/scarpa-update.json"),
    };
    let out_path = match option_value(args, "--out")? {
        Some(p) => abs_path(Path::new(&p))?,
        None => {
            let mut name = manifest_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "scarpa-update.json".to_string());
            name.push_str(".sig");
            manifest_path.with_file_name(name)
        }
    };
    let bytes = fs::read(&manifest_path)
        .map_err(|e| format!("cannot read manifest {}: {e}", manifest_path.display()))?;
    let key_raw = env::var("SCARPA_UPDATE_SIGNING_KEY").map_err(|_| {
        "SCARPA_UPDATE_SIGNING_KEY is not set: cannot sign scarpa-update.json \
         (release signing requires the Ed25519 private key in the environment)"
            .to_string()
    })?;
    let key_text: String = key_raw.chars().filter(|c| !c.is_whitespace()).collect();
    if key_text.is_empty() {
        return Err(
            "SCARPA_UPDATE_SIGNING_KEY is empty: cannot sign scarpa-update.json".to_string(),
        );
    }
    let key_bytes = if key_text.len() % 2 == 0 && key_text.bytes().all(|b| b.is_ascii_hexdigit()) {
        parse_hex(&key_text)
            .ok_or_else(|| "SCARPA_UPDATE_SIGNING_KEY is not valid hex".to_string())?
    } else {
        decode_base64_key(&key_text)?
    };
    let seed: [u8; 32] = match key_bytes.len() {
        32 => key_bytes.as_slice().try_into().unwrap(),
        64 => key_bytes[..32].try_into().unwrap(),
        n => {
            return Err(format!(
                "SCARPA_UPDATE_SIGNING_KEY must be a 32-byte Ed25519 seed (or 64-byte keypair), got {n} bytes"
            ))
        }
    };
    let keypair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| {
        "SCARPA_UPDATE_SIGNING_KEY is not a valid Ed25519 signing key".to_string()
    })?;
    let signature = keypair.sign(&bytes);
    let sig_hex = hex_lower(signature.as_ref());
    if sig_hex.len() != 128 {
        return Err("internal error: Ed25519 signature is not 64 bytes".to_string());
    }
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    // Exactly the lowercase hex signature over the manifest bytes (no trailing newline).
    fs::write(&out_path, sig_hex.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", out_path.display()))?;
    let mut msg = format!(
        "signed {} -> {} (Ed25519, {} hex chars)",
        manifest_path.display(),
        out_path.display(),
        sig_hex.len()
    );
    if let Some(dist) = out_path.parent() {
        if dist.join("scarpa-update.json").is_file() {
            match write_sha256sums(dist) {
                Ok(sums) => msg.push_str(&format!("; updated {}", sums.display())),
                Err(e) => msg.push_str(&format!("; warning: SHA256SUMS.txt not updated: {e}")),
            }
        }
    }
    println!("{msg}");
    Ok(())
}

fn decode_base64_key(text: &str) -> Result<Vec<u8>, String> {
    use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
    for engine in [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD] {
        if let Ok(bytes) = engine.decode(text) {
            return Ok(bytes);
        }
    }
    Err("SCARPA_UPDATE_SIGNING_KEY must be hex or base64 Ed25519 key bytes".to_string())
}

/// Convert Unix seconds to `YYYY-MM-DDTHH:MM:SSZ` (proleptic Gregorian UTC).
fn rfc3339_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}


