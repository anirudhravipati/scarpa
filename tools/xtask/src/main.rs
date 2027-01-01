//! `cargo xtask` — Scarpa cross-platform build, test, packaging, manifest and
//! release-signing task runner.
//!
//! Commands:
//!   ci             Blood check/test/build + cargo test + build + eval harness + version smoke
//!   build          generate blood build info, build Blood core + all Rust crates into build/
//!   package        build + stage payload (examples + gallery.json) + platform packaging script
//!   setup          build loop/install stub + append zstd payload → native self-extracting setup
//!   manifest       write dist/scarpa-update.json and dist/SHA256SUMS.txt from packaged artifacts
//!   sign-manifest  Ed25519-sign scarpa-update.json with SCARPA_UPDATE_SIGNING_KEY (env only)
//!
//! This is repository tooling, not a shipped Scarpa product binary.

use std::env;
use std::fmt;
use std::fs;
use std::io::{Read, Write};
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
    "sense", "eval", "trace", "ui", "relay", "agent", "speech", "bridge", "update", "install",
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
    (
        "linux-arm64",
        "aarch64-unknown-linux-gnu",
        "blood-0.0.23-linux-arm64.tar.gz",
        "d91624e00ac7560d213b17b6e0e44bd147710971a15a4fbd6985bf6efb506d7e",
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
        "setup" => cmd_setup(rest),
        "manifest" => cmd_manifest(rest),
        "sign-manifest" => cmd_sign_manifest(rest),
        "verify-manifest" => cmd_verify_manifest(rest),
        "version" => cmd_version(rest),
        "release-notes" => cmd_release_notes(rest),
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
  cargo xtask setup [--target TARGET] [--dist DIR] [--skip-build]
  cargo xtask manifest [--dist DIR] [--version VER] [--channel CH]
                       [--published-at RFC3339] [--notes-url URL] [--base-url URL]
  cargo xtask sign-manifest [--manifest FILE] [--out FILE]
  cargo xtask verify-manifest [--manifest FILE] [--sig FILE] [--pubkey KEY]
  cargo xtask version [show]
  cargo xtask version check [--tag TAG]
  cargo xtask version bump <major|minor|patch>
  cargo xtask version bump pre <alpha|beta|rc>
  cargo xtask release-notes [--version VER] [--out FILE]

`setup` builds the bare `scarpa-install` release stub for the host, stages the same flat
payload as `package` (7 shipped binaries + examples/ + gallery.json), appends the zstd
payload archive + SCARPA-SETUP/1 footer via the `scarpa_install` library, verifies the
written file by reading footer + both SHA-256 digests back, and writes
`Scarpa-Setup-<version>-<target>[.exe]` into dist. `--target` must match the host target
(installer stubs are native, not cross-compiled); `--skip-build` reuses `build/`.

VERSION: repository-root VERSION is the single product version source, SemVer
MAJOR.MINOR.PATCH with optional -(alpha|beta|rc).N (N >= 1, no leading zeros; build
metadata is never used). `version check` validates that shape and the CHANGELOG.md
section (`## [<version>]` when releasing with --tag; on main an untagged check also
accepts `## [Unreleased]`). `version bump` rewrites VERSION atomically via a same-dir
temp file and prints the old → new version plus the changelog and tag reminder.
`release-notes` extracts the CHANGELOG.md section body for a version for the GitHub
Release notes file.

`verify-manifest` verifies dist/scarpa-update.json against its detached signature using
the committed default update public key parsed from loop/update/build.rs (fixed fallback
2ce8823d… when the source is unreadable; --pubkey overrides for tests/dev). The release
workflow runs it after signing so a mismatched SCARPA_UPDATE_SIGNING_KEY fails before
publishing.

Blood {BLOOD_VERSION} archives are pinned by SHA-256 in .github/actions/setup-scarpa and
in this tool (SUPPORTED_TARGETS). Release signing reads SCARPA_UPDATE_SIGNING_KEY from the
environment only; no private key is ever read from repository files.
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

// ---------------------------------------------------------------------------
// Product versioning (VERSION + CHANGELOG.md)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreChannel {
    Alpha,
    Beta,
    Rc,
}

impl PreChannel {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "alpha" => Some(PreChannel::Alpha),
            "beta" => Some(PreChannel::Beta),
            "rc" => Some(PreChannel::Rc),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            PreChannel::Alpha => "alpha",
            PreChannel::Beta => "beta",
            PreChannel::Rc => "rc",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PreRelease {
    channel: PreChannel,
    number: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<PreRelease>,
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = self.pre {
            write!(f, "-{}.{}", pre.channel.as_str(), pre.number)?;
        }
        Ok(())
    }
}

fn parse_numeric_id(part: &str, what: &str) -> Result<u64, String> {
    if part.is_empty() {
        return Err(format!("{what} is empty"));
    }
    if !part.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("{what} '{part}' is not a number"));
    }
    if part.len() > 1 && part.starts_with('0') {
        return Err(format!("{what} '{part}' has a leading zero"));
    }
    part.parse::<u64>()
        .map_err(|_| format!("{what} '{part}' is out of range"))
}

/// Parse the contract shape `MAJOR.MINOR.PATCH(-(alpha|beta|rc).N)?`:
/// N >= 1, no leading zeros, no build metadata (`+...`).
fn parse_semver(text: &str) -> Result<SemVer, String> {
    if text.is_empty() {
        return Err("version is empty".to_string());
    }
    if text.chars().any(|c| c.is_whitespace()) {
        return Err(format!("version '{text}' contains whitespace"));
    }
    if text.contains('+') {
        return Err(format!(
            "version '{text}' uses build metadata (+...), which is never allowed in VERSION or manifests"
        ));
    }
    let (core, pre_text) = match text.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (text, None),
    };
    if pre_text.map(|pre| pre.contains('-')).unwrap_or(false) {
        return Err(format!(
            "version '{text}' has an invalid pre-release suffix (expected -(alpha|beta|rc).N)"
        ));
    }
    let core_parts: Vec<&str> = core.split('.').collect();
    if core_parts.len() != 3 {
        return Err(format!(
            "version '{text}' must be SemVer MAJOR.MINOR.PATCH(-(alpha|beta|rc).N)?"
        ));
    }
    let major = parse_numeric_id(core_parts[0], "major version")?;
    let minor = parse_numeric_id(core_parts[1], "minor version")?;
    let patch = parse_numeric_id(core_parts[2], "patch version")?;
    let pre = match pre_text {
        None => None,
        Some(pre) => {
            let pre_parts: Vec<&str> = pre.split('.').collect();
            if pre_parts.len() != 2 {
                return Err(format!(
                    "version '{text}' has an invalid pre-release suffix (expected -(alpha|beta|rc).N)"
                ));
            }
            let channel = PreChannel::parse(pre_parts[0]).ok_or_else(|| {
                format!(
                    "version '{text}' has unknown pre-release channel '{}' (expected alpha, beta or rc)",
                    pre_parts[0]
                )
            })?;
            let number = parse_numeric_id(pre_parts[1], "pre-release number")?;
            if number < 1 {
                return Err(format!(
                    "version '{text}' pre-release number must be at least 1"
                ));
            }
            Some(PreRelease { channel, number })
        }
    };
    Ok(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

fn bump_major(v: &SemVer) -> Result<SemVer, String> {
    Ok(SemVer {
        major: v
            .major
            .checked_add(1)
            .ok_or_else(|| "major version overflow".to_string())?,
        minor: 0,
        patch: 0,
        pre: None,
    })
}

fn bump_minor(v: &SemVer) -> Result<SemVer, String> {
    Ok(SemVer {
        major: v.major,
        minor: v
            .minor
            .checked_add(1)
            .ok_or_else(|| "minor version overflow".to_string())?,
        patch: 0,
        pre: None,
    })
}

fn bump_patch(v: &SemVer) -> Result<SemVer, String> {
    Ok(SemVer {
        major: v.major,
        minor: v.minor,
        patch: v
            .patch
            .checked_add(1)
            .ok_or_else(|| "patch version overflow".to_string())?,
        pre: None,
    })
}

/// `bump pre <channel>` keeps the base version and either increments the same
/// channel's numeric suffix (`-beta.2` -> `-beta.3`) or starts `-<channel>.1`
/// when coming from a stable version or another channel.
fn bump_pre(v: &SemVer, channel: PreChannel) -> Result<SemVer, String> {
    let number = match v.pre {
        Some(pre) if pre.channel == channel => pre
            .number
            .checked_add(1)
            .ok_or_else(|| "pre-release number overflow".to_string())?,
        _ => 1,
    };
    Ok(SemVer {
        major: v.major,
        minor: v.minor,
        patch: v.patch,
        pre: Some(PreRelease { channel, number }),
    })
}

fn read_version(root: &Path) -> Result<String, String> {
    let path = root.join("VERSION");
    let text = fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let parsed = parse_semver(text.trim())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(parsed.to_string())
}

/// Same-directory temp file + rename (atomic replacement on Unix; on Windows the
/// destination is removed first because std::fs::rename refuses an existing target).
fn write_version_atomic(root: &Path, version: &str) -> Result<(), String> {
    let path = root.join("VERSION");
    let tmp = root.join(format!(".VERSION.tmp-{}", std::process::id()));
    let content = format!("{version}\n");
    let result = (|| -> Result<(), String> {
        let mut file = fs::File::create(&tmp)
            .map_err(|e| format!("cannot create {}: {e}", tmp.display()))?;
        file.write_all(content.as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        file.sync_all()
            .map_err(|e| format!("cannot flush {}: {e}", tmp.display()))?;
        drop(file);
        #[cfg(windows)]
        {
            if path.exists() {
                fs::remove_file(&path)
                    .map_err(|e| format!("cannot replace {}: {e}", path.display()))?;
            }
        }
        fs::rename(&tmp, &path)
            .map_err(|e| format!("cannot replace {}: {e}", path.display()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn git_short_commit(root: &Path) -> Option<String> {
    let out = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn changelog_has_version_heading(text: &str, version: &str) -> bool {
    let prefix = format!("## [{version}]");
    text.lines().any(|line| line.trim_start().starts_with(&prefix))
}

fn changelog_has_unreleased_heading(text: &str) -> bool {
    text.lines()
        .any(|line| line.trim_start().starts_with("## [Unreleased]"))
}

fn is_changelog_link_reference(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('[') && t.contains("]:") && !t.starts_with("[ ")
}

/// Extract the body of the `## [<version>]` section: everything after the heading
/// until the next `## [` heading, trimmed of surrounding blank lines and trailing
/// Markdown link reference definitions (`[Unreleased]: https://...`).
fn extract_changelog_section(text: &str, version: &str) -> Result<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let prefix = format!("## [{version}]");
    let start = lines
        .iter()
        .position(|line| line.trim_start().starts_with(&prefix))
        .ok_or_else(|| format!("CHANGELOG.md has no '## [{version}]' heading"))?;
    let mut body: Vec<&str> = Vec::new();
    for line in &lines[start + 1..] {
        if line.trim_start().starts_with("## [") {
            break;
        }
        body.push(line);
    }
    while body
        .last()
        .map(|line| line.trim().is_empty() || is_changelog_link_reference(line))
        .unwrap_or(false)
    {
        body.pop();
    }
    while body
        .first()
        .map(|line| line.trim().is_empty())
        .unwrap_or(false)
    {
        body.remove(0);
    }
    Ok(body.join("\n"))
}

/// Validate VERSION and the CHANGELOG.md section. With `--tag`, the tag must equal
/// `v<version>` and the exact `## [<version>]` heading is required. Without a tag
/// (CI on main), an exact heading is preferred but `## [Unreleased]` is accepted
/// while the next release is still being prepared.
fn version_check(root: &Path, tag: Option<&str>) -> Result<String, String> {
    let version = read_version(root)?;
    let changelog_path = root.join("CHANGELOG.md");
    let changelog = fs::read_to_string(&changelog_path)
        .map_err(|e| format!("cannot read {}: {e}", changelog_path.display()))?;
    if let Some(tag) = tag {
        let expected = format!("v{version}");
        if tag != expected {
            return Err(format!(
                "version check failed: tag '{tag}' does not match VERSION {version} (expected {expected})"
            ));
        }
        if !changelog_has_version_heading(&changelog, &version) {
            return Err(format!(
                "version check failed: CHANGELOG.md has no '## [{version}]' heading (required for release tag {tag})"
            ));
        }
        return Ok(format!(
            "{version} (tag {tag}; CHANGELOG.md section present)"
        ));
    }
    if changelog_has_version_heading(&changelog, &version) {
        Ok(format!("{version} (CHANGELOG.md section present)"))
    } else if changelog_has_unreleased_heading(&changelog) {
        Ok(format!(
            "{version} (unreleased; CHANGELOG.md has '## [Unreleased]'; a release tag requires '## [{version}]')"
        ))
    } else {
        Err(format!(
            "version check failed: CHANGELOG.md has no '## [{version}]' heading (and no '## [Unreleased]' section)"
        ))
    }
}

fn show_version(root: &Path) -> Result<(), String> {
    let version = read_version(root)?;
    match git_short_commit(root) {
        Some(commit) => println!("{version} ({commit})"),
        None => println!("{version}"),
    }
    Ok(())
}

fn cmd_version(args: &[String]) -> Result<(), String> {
    let root = find_root()?;
    let Some(sub) = args.first().map(|s| s.as_str()) else {
        return show_version(&root);
    };
    let rest = &args[1..];
    match sub {
        "show" => {
            if !rest.is_empty() {
                return Err("version show takes no arguments".to_string());
            }
            show_version(&root)
        }
        "check" => {
            reject_unknown(rest, &[], &["--tag"])?;
            let tag = option_value(rest, "--tag")?;
            let message = version_check(&root, tag.as_deref())?;
            println!("version check: OK {message}");
            Ok(())
        }
        "bump" => cmd_version_bump(&root, rest),
        other => Err(format!(
            "unknown version subcommand '{other}' (expected show, check or bump)"
        )),
    }
}

fn cmd_version_bump(root: &Path, args: &[String]) -> Result<(), String> {
    let Some(kind) = args.first().map(|s| s.as_str()) else {
        return Err(
            "version bump needs major|minor|patch, or pre <alpha|beta|rc>".to_string(),
        );
    };
    let old_text = read_version(root)?;
    let old = parse_semver(&old_text)?;
    let new = match kind {
        "major" | "minor" | "patch" => {
            if args.len() != 1 {
                return Err(format!("version bump {kind} takes no extra arguments"));
            }
            match kind {
                "major" => bump_major(&old)?,
                "minor" => bump_minor(&old)?,
                _ => bump_patch(&old)?,
            }
        }
        "pre" => {
            if args.len() != 2 {
                return Err("version bump pre needs one channel: alpha, beta or rc".to_string());
            }
            let channel = PreChannel::parse(&args[1]).ok_or_else(|| {
                format!(
                    "unknown pre-release channel '{}' (expected alpha, beta or rc)",
                    args[1]
                )
            })?;
            bump_pre(&old, channel)?
        }
        other => {
            return Err(format!(
                "unknown bump '{other}' (expected major, minor, patch or pre <alpha|beta|rc>)"
            ))
        }
    };
    let new_text = new.to_string();
    write_version_atomic(root, &new_text)?;
    println!("{old_text} → {new_text}");
    println!(
        "next: update CHANGELOG.md (move '## [Unreleased]' entries under '## [{new_text}] - YYYY-MM-DD' and add a fresh '## [Unreleased]'), commit as 'Release v{new_text}', then create annotated tag v{new_text} and push the commit and tag"
    );
    Ok(())
}

fn cmd_release_notes(args: &[String]) -> Result<(), String> {
    reject_unknown(args, &[], &["--version", "--out"])?;
    let root = find_root()?;
    let version_text = match option_value(args, "--version")? {
        Some(value) => value,
        None => read_version(&root)?,
    };
    let version = parse_semver(&version_text)
        .map_err(|e| format!("release-notes --version: {e}"))?
        .to_string();
    let changelog_path = root.join("CHANGELOG.md");
    let changelog = fs::read_to_string(&changelog_path)
        .map_err(|e| format!("cannot read {}: {e}", changelog_path.display()))?;
    let notes = extract_changelog_section(&changelog, &version)?;
    match option_value(args, "--out")? {
        Some(out) => {
            let path = abs_path(Path::new(&out))?;
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
            }
            let mut content = notes.clone();
            if !content.is_empty() {
                content.push('\n');
            }
            fs::write(&path, content.as_bytes())
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            println!(
                "wrote release notes for {version} to {} ({} bytes)",
                path.display(),
                content.len()
            );
        }
        None => {
            if notes.is_empty() {
                println!();
            } else {
                println!("{notes}");
            }
        }
    }
    Ok(())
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
        ("linux", "aarch64") => Some(("linux-arm64", "aarch64-unknown-linux-gnu")),
        _ => None,
    };
    found.ok_or_else(|| {
        format!(
            "unsupported host {}-{}; supported targets are windows-x64, macos-arm64, linux-x64, linux-arm64",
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
    // Blood's std.os.target() distinguishes OS only (not CPU arch). On linux-arm64 the
    // generated module bakes the aarch64 triple literally so `scarpa-loop --version`
    // matches `cargo xtask verify_versions`; on the other supported hosts the generated
    // content is unchanged (keeps the checked-in Windows/Linux-x64/macOS copy stable).
    let triple_fn = if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "pub fn target_triple() -> str {\n    \"aarch64-unknown-linux-gnu\"\n}\n"
    } else {
        "pub fn target_triple() -> str {\n    match std.os.target() {\n        .Windows => \"x86_64-pc-windows-msvc\",\n        .MacOs => \"aarch64-apple-darwin\",\n        .Linux => \"x86_64-unknown-linux-gnu\",\n        .Wasm => \"wasm32-unknown-unknown\",\n    }\n}\n"
    };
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
         {triple_fn}"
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
        &[
            "--skip-blood",
            "--skip-cargo",
            "--skip-eval",
            "--release-tests",
        ],
        &[],
    )?;
    let root = find_root()?;
    let release_tests = has_flag(args, "--release-tests") || env_flag("SCARPA_CI_RELEASE_TESTS");
    let version_message = version_check(&root, None)?;
    println!("version check: {version_message}");
    write_blood_build_info(&root)?;

    if !has_flag(args, "--skip-blood") {
        blood_check(&root)?;
        blood_test(&root)?;
    }
    // Build the minimal helper binaries crate tests spawn from build/ (scarpa-loop,
    // scarpa-sense, scarpa-relay) before testing; a clean CI checkout has none of them.
    // The full release build happens after tests (and reuses these release artifacts).
    if !has_flag(args, "--skip-cargo") {
        prebuild_test_dependencies(&root, has_flag(args, "--skip-blood"))?;
        cargo_tests(&root, release_tests)?;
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

/// Build only the installed-layout helper binaries that Rust crate tests spawn from
/// `build/` on a clean checkout: the Blood core plus release `scarpa-sense` and
/// `scarpa-relay`. Full release builds of every crate happen later in `cmd_build`.
fn prebuild_test_dependencies(root: &Path, skip_blood: bool) -> Result<(), String> {
    let build_dir = root.join("build");
    fs::create_dir_all(&build_dir)
        .map_err(|e| format!("cannot create {}: {e}", build_dir.display()))?;
    if !skip_blood {
        let abs_out = abs_path(&build_dir)?.join(bin_name("scarpa-loop"));
        let mut cmd = blood_command(root);
        cmd.arg("build").arg("-o").arg(&abs_out);
        run_checked(cmd, "blood build scarpa-loop")?;
    }
    for crate_name in ["sense", "relay"] {
        let dir = root.join("loop").join(crate_name);
        if !dir.join("Cargo.toml").is_file() {
            continue;
        }
        let mut cmd = cargo_command();
        cmd.args(["build", "--release"]).current_dir(&dir);
        run_checked(
            cmd,
            &format!("cargo build --release loop/{crate_name} (test prerequisite)"),
        )?;
        let release_dir = crate_release_dir(root, &dir, crate_name);
        let bin = release_dir.join(bin_name(&format!("scarpa-{crate_name}")));
        if bin.is_file() {
            let dest = build_dir.join(bin_name(&format!("scarpa-{crate_name}")));
            fs::copy(&bin, &dest).map_err(|e| {
                format!("cannot copy {} to {}: {e}", bin.display(), dest.display())
            })?;
            chmod_exec(&dest)?;
        }
    }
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

fn cargo_tests(root: &Path, release: bool) -> Result<(), String> {
    let profile_flag = if release { Some("--release") } else { None };
    let profile_label = if release { " --release" } else { "" };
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
                .arg("test");
            if let Some(flag) = profile_flag {
                cmd.arg(flag);
            }
            cmd.current_dir(&dir);
            cmd.env("LIBGL_ALWAYS_SOFTWARE", "1");
            run_checked(
                cmd,
                &format!("cargo test loop/{crate_name}{profile_label} (xvfb-run)"),
            )?;
        } else {
            let mut cmd = cargo_command();
            cmd.arg("test");
            if let Some(flag) = profile_flag {
                cmd.arg(flag);
            }
            cmd.current_dir(&dir);
            run_checked(cmd, &format!("cargo test loop/{crate_name}{profile_label}"))?;
        }
    }
    Ok(())
}

fn env_flag(name: &str) -> bool {
    match env::var(name) {
        Ok(value) => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        Err(_) => false,
    }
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
        "linux-x64" | "linux-arm64" => {
            let script = root.join("packaging/linux/package.sh");
            if !script.is_file() {
                return Err(format!("missing packaging script {}", script.display()));
            }
            let mut cmd = Command::new("bash");
            cmd.arg(&script)
                .arg(&version)
                .arg(&payload_dir)
                .arg(&dist_dir)
                .arg(target_id);
            env_set(&mut cmd);
            run_checked(cmd, &format!("package {target_id}"))?;
        }
        other => return Err(format!("unsupported target id {other}")),
    }

    // Required release artifact for this host target (layout itself is checked by the
    // platform packaging script before it exits).
    let required = match target_id {
        "windows-x64" => vec![format!("scarpa-{version}-windows-x64.zip")],
        "macos-arm64" => vec![
            format!("scarpa-{version}-macos-arm64.tar.gz"),
            format!("Scarpa-{version}-macos-arm64.dmg"),
        ],
        "linux-x64" => vec![
            format!("scarpa-{version}-linux-x64.tar.gz"),
            format!("scarpa_{version}_amd64.deb"),
        ],
        "linux-arm64" => vec![
            format!("scarpa-{version}-linux-arm64.tar.gz"),
            format!("scarpa_{version}_arm64.deb"),
        ],
        other => return Err(format!("unsupported target id {other}")),
    };
    for name in &required {
        if !dist_dir.join(name).is_file() {
            return Err(format!(
                "package {target_id} did not produce required artifact {name} in {}",
                dist_dir.display()
            ));
        }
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

// ---------------------------------------------------------------------------
// setup (native Rust self-extracting installer)
// ---------------------------------------------------------------------------

fn supported_target_ids() -> String {
    SUPPORTED_TARGETS
        .iter()
        .map(|t| t.0)
        .collect::<Vec<_>>()
        .join(", ")
}

fn setup_file_name(version: &str, target: &str) -> Result<String, String> {
    if !SUPPORTED_TARGETS.iter().any(|t| t.0 == target) {
        return Err(format!(
            "unknown setup target '{target}' (expected one of {})",
            supported_target_ids()
        ));
    }
    let extension = if target == "windows-x64" { ".exe" } else { "" };
    Ok(format!("Scarpa-Setup-{version}-{target}{extension}"))
}

fn cmd_setup(args: &[String]) -> Result<(), String> {
    reject_unknown(args, &["--skip-build"], &["--target", "--dist"])?;
    let root = find_root()?;
    let version = read_version(&root)?;
    let (host_id, host_triple) = host_target()?;
    let target_id = match option_value(args, "--target")? {
        Some(t) => t,
        None => host_id.to_string(),
    };
    let setup_name = setup_file_name(&version, &target_id)?;
    if target_id != host_id {
        return Err(format!(
            "cargo xtask setup --target {target_id} cannot run on host {host_id} ({host_triple}): \
             the scarpa-install stub is built natively for the host target; run setup on the \
             {target_id} runner (supported targets: {})",
            supported_target_ids()
        ));
    }
    let dist_dir = match option_value(args, "--dist")? {
        Some(d) => abs_path(Path::new(&d))?,
        None => root.join("dist"),
    };
    fs::create_dir_all(&dist_dir)
        .map_err(|e| format!("cannot create {}: {e}", dist_dir.display()))?;

    if !has_flag(args, "--skip-build") {
        cmd_build(&[])?;
    }

    let install_dir = root.join("loop/install");
    if !install_dir.join("Cargo.toml").is_file() {
        return Err(format!(
            "missing installer crate at {}",
            install_dir.display()
        ));
    }
    let mut cmd = cargo_command();
    cmd.args(["build", "--release"]).current_dir(&install_dir);
    run_checked(cmd, "cargo build --release loop/install")?;
    let release_dir = crate_release_dir(&root, &install_dir, "install");
    let stub = release_dir.join(bin_name("scarpa-install"));
    if !stub.is_file() {
        return Err(format!(
            "scarpa-install release stub missing at {}",
            stub.display()
        ));
    }

    let payload_dir = dist_dir.join("payload").join(&target_id);
    stage_payload(&root, &root.join("build"), &payload_dir, &version)?;
    let output = dist_dir.join(&setup_name);
    let report = scarpa_install::append_setup(
        &stub,
        &payload_dir,
        &target_id,
        &version,
        scarpa_install::DEFAULT_COMPRESSION,
        &output,
    )
    .map_err(|e| format!("setup append failed: {e}"))?;
    if !report.verified {
        return Err(format!(
            "setup append did not report a verified output: {}",
            output.display()
        ));
    }

    // Independent readback verification through the installer's own reader:
    // footer magic/bounds plus payload and archive SHA-256 digests.
    let readback = scarpa_install::read_setup_payload(&output)
        .map_err(|e| format!("setup readback failed for {}: {e}", output.display()))?;
    let payload_sha = hex_lower(&readback.footer.payload_sha256);
    let archive_sha = hex_lower(&readback.footer.archive_sha256);
    if readback.footer.target != target_id
        || readback.footer.version != version
        || readback.footer.entry_count != report.entry_count
        || !payload_sha.eq_ignore_ascii_case(&report.payload_sha256)
        || !archive_sha.eq_ignore_ascii_case(&report.archive_sha256)
    {
        return Err(format!(
            "setup readback verification mismatch for {}: footer target/version/entry count or \
             payload/archive SHA-256 does not match the append report",
            output.display()
        ));
    }
    println!(
        "setup: {} ({} bytes; stub {} B; compressed {} B; archive {} B; {} files; {} compression)",
        output.display(),
        report.installer_bytes,
        report.stub_bytes,
        report.compressed_bytes,
        report.uncompressed_bytes,
        report.entry_count,
        report.compression
    );
    println!(
        "verified readback: {} footer + payload SHA-256 {} + archive SHA-256 {} OK",
        output.display(),
        payload_sha,
        archive_sha
    );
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
        "linux-arm64" => Ok(format!("scarpa-{version}-linux-arm64.tar.gz")),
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
    if name.starts_with("scarpa_") {
        return name.ends_with(".deb");
    }
    if name.starts_with("Scarpa-") {
        // NSIS installer / Rust setup on Windows, DMG, and extension-less Rust setup
        // helpers on Linux/macOS (Scarpa-Setup-<version>-<target>).
        return name.ends_with(".exe")
            || name.ends_with(".dmg")
            || name.starts_with("Scarpa-Setup-");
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
        "SCARPA_UPDATE_SIGNING_KEY is not set: cannot sign scarpa-update.json. \
         Configure the SCARPA_UPDATE_SIGNING_KEY repository secret (or environment variable) \
         with the Ed25519 signing seed (32 bytes, hex or base64) or a scarpa.update.key/1 key file JSON; \
         release builds cannot publish an unsigned manifest"
            .to_string()
    })?;
    let seed = parse_signing_key_secret(&key_raw)?;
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
    Err("SCARPA_UPDATE_SIGNING_KEY must be hex, base64 Ed25519 key bytes, or a scarpa.update.key/1 key file JSON".to_string())
}

/// Parse the `SCARPA_UPDATE_SIGNING_KEY` secret into a 32-byte Ed25519 seed.
/// Accepts the raw seed/keypair as hex or base64, or the full contents of a
/// `scarpa-update keygen` JSON key file (`scarpa.update.key/1`).
fn parse_signing_key_secret(raw: &str) -> Result<[u8; 32], String> {
    // The repository secret may carry a leading UTF-8 BOM (e.g. set from a
    // Windows editor/PowerShell pipeline); U+FEFF is not Unicode whitespace.
    let trimmed = raw.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err(
            "SCARPA_UPDATE_SIGNING_KEY is set but empty: cannot sign scarpa-update.json. \
             Configure the SCARPA_UPDATE_SIGNING_KEY repository secret (or environment variable) \
             with the Ed25519 signing seed (32 bytes, hex or base64) or key file JSON"
                .to_string(),
        );
    }
    if trimmed.starts_with('{') {
        use ring::signature::KeyPair as _;
        let file: serde_json::Value = serde_json::from_str(trimmed).map_err(|e| {
            format!("SCARPA_UPDATE_SIGNING_KEY looks like JSON but is not a valid key file: {e}")
        })?;
        let schema = file.get("schema").and_then(|v| v.as_str()).unwrap_or("");
        let algorithm = file.get("algorithm").and_then(|v| v.as_str()).unwrap_or("");
        if schema != "scarpa.update.key/1" || algorithm != "ed25519" {
            return Err(format!(
                "SCARPA_UPDATE_SIGNING_KEY key file schema/algorithm must be scarpa.update.key/1 + ed25519 (got {schema:?}/{algorithm:?})"
            ));
        }
        let private_key = file
            .get("private_key")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let private_text: String = private_key
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let bytes = parse_hex(&private_text)
            .ok_or_else(|| "SCARPA_UPDATE_SIGNING_KEY key file private_key is not valid hex".to_string())?;
        let seed: [u8; 32] = match bytes.len() {
            32 => bytes.as_slice().try_into().unwrap(),
            64 => bytes[..32].try_into().unwrap(),
            n => {
                return Err(format!(
                    "SCARPA_UPDATE_SIGNING_KEY key file private_key must be a 32-byte Ed25519 seed (or 64-byte keypair), got {n} bytes"
                ))
            }
        };
        let keypair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| {
            "SCARPA_UPDATE_SIGNING_KEY key file private_key is not a valid Ed25519 seed".to_string()
        })?;
        let derived_pub = hex_lower(keypair.public_key().as_ref());
        let public_key = file.get("public_key").and_then(|v| v.as_str()).unwrap_or("");
        let public_text = public_key.trim();
        let public_text = public_text.strip_prefix("0x").unwrap_or(public_text);
        if !public_text.is_empty() && !public_text.eq_ignore_ascii_case(&derived_pub) {
            return Err(
                "SCARPA_UPDATE_SIGNING_KEY key file public_key does not match private_key".to_string(),
            );
        }
        return Ok(seed);
    }
    let key_text: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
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
    let _ = ring::signature::Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| {
        "SCARPA_UPDATE_SIGNING_KEY is not a valid Ed25519 signing key".to_string()
    })?;
    Ok(seed)
}

/// Committed default update public key (matches `DEFAULT_PROJECT_PUBKEY` in
/// `loop/update/build.rs`). Used as the verification fallback when the source file
/// cannot be read or still carries the old placeholder.
const COMMITTED_UPDATE_PUBKEY: &str =
    "2ce8823d9b7788f191c3054ea9d5298befe05ac955ee545ffa7be06b5735fa92";

/// Extract `DEFAULT_PROJECT_PUBKEY` from `loop/update/build.rs` when present, so the
/// release verification tracks the committed default key without duplicating it by hand.
fn build_rs_default_pubkey(root: &Path) -> Option<String> {
    let text = fs::read_to_string(root.join("loop/update/build.rs")).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if !line.contains("DEFAULT_PROJECT_PUBKEY") {
            continue;
        }
        let mut chunk = String::new();
        for item in &lines[i..] {
            chunk.push_str(item);
            chunk.push('\n');
            if item.contains(';') {
                break;
            }
        }
        let start = chunk.find('"')?;
        let rest = &chunk[start + 1..];
        let end = rest.find('"')?;
        let value = rest[..end].trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

fn parse_update_pubkey(text: &str) -> Result<[u8; 32], String> {
    let trimmed = text.trim();
    let trimmed = trimmed.strip_prefix("0x").unwrap_or(trimmed);
    if trimmed.is_empty() {
        return Err("public key is empty".to_string());
    }
    let bytes = if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        parse_hex(trimmed).ok_or_else(|| "public key is not valid hex".to_string())?
    } else {
        decode_base64_key(trimmed).map_err(|_| {
            "public key must be 64-character hex or base64 Ed25519 public key bytes".to_string()
        })?
    };
    if bytes.len() != 32 {
        return Err(format!(
            "public key decodes to {} bytes, expected 32",
            bytes.len()
        ));
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes);
    Ok(key)
}

fn verify_ed25519_hex(pubkey_text: &str, message: &[u8], sig_text: &str) -> Result<(), String> {
    let sig_hex = sig_text.trim();
    let sig_bytes = parse_hex(sig_hex)
        .ok_or_else(|| "signature is not hexadecimal".to_string())?;
    if sig_bytes.len() != 64 {
        return Err(format!(
            "signature must be 64 bytes (128 hex characters), got {} bytes",
            sig_bytes.len()
        ));
    }
    let key_bytes = parse_update_pubkey(pubkey_text)?;
    let key = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, &key_bytes);
    key.verify(message, &sig_bytes)
        .map_err(|_| "Ed25519 verification failed (wrong key or tampered bytes)".to_string())
}

fn cmd_verify_manifest(args: &[String]) -> Result<(), String> {
    reject_unknown(args, &[], &["--manifest", "--sig", "--pubkey"])?;
    let root = find_root()?;
    let manifest_path = match option_value(args, "--manifest")? {
        Some(p) => abs_path(Path::new(&p))?,
        None => root.join("dist/scarpa-update.json"),
    };
    let sig_path = match option_value(args, "--sig")? {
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
    let manifest_bytes = fs::read(&manifest_path)
        .map_err(|e| format!("cannot read manifest {}: {e}", manifest_path.display()))?;
    let sig_text = fs::read_to_string(&sig_path)
        .map_err(|e| format!("cannot read signature {}: {e}", sig_path.display()))?;

    let candidates: Vec<(String, String)> = match option_value(args, "--pubkey")? {
        Some(key) => vec![("--pubkey".to_string(), key)],
        None => match build_rs_default_pubkey(&root) {
            Some(key) => vec![("loop/update/build.rs default".to_string(), key)],
            None => vec![(
                "committed default fallback".to_string(),
                COMMITTED_UPDATE_PUBKEY.to_string(),
            )],
        },
    };

    let mut errors: Vec<String> = Vec::new();
    for (label, key) in &candidates {
        match verify_ed25519_hex(key, &manifest_bytes, &sig_text) {
            Ok(()) => {
                println!(
                    "verified manifest signature: {} with {label} ({key})",
                    manifest_path.display()
                );
                return Ok(());
            }
            Err(e) => errors.push(format!("{label} {key}: {e}")),
        }
    }
    Err(format!(
        "manifest signature verification failed for {} with the committed default update public key: {}. \
         Check that SCARPA_UPDATE_SIGNING_KEY matches the committed default public key in \
         loop/update/build.rs and that the manifest was not modified",
        manifest_path.display(),
        errors.join("; ")
    ))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    fn temp_root(label: &str) -> PathBuf {
        let n = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let dir = env::temp_dir().join(format!(
            "scarpa-xtask-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_version_and_changelog(root: &Path, version: &str, changelog: &str) {
        fs::write(root.join("VERSION"), format!("{version}\n")).unwrap();
        fs::write(root.join("CHANGELOG.md"), changelog).unwrap();
    }

    #[test]
    fn semver_accepts_contract_shapes() {
        for text in [
            "0.0.0",
            "0.1.0",
            "1.2.3",
            "10.20.30",
            "0.2.0-alpha.1",
            "0.2.0-beta.12",
            "1.0.0-rc.1",
        ] {
            let parsed = parse_semver(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(parsed.to_string(), text, "{text}");
        }
    }

    #[test]
    fn semver_rejects_non_contract_shapes() {
        for text in [
            "",
            "0.1",
            "0.1.0.0",
            "v0.1.0",
            "01.2.3",
            "0.01.3",
            "0.1.03",
            "0.1.0+meta",
            "0.1.0-beta",
            "0.1.0-beta.0",
            "0.1.0-beta.01",
            "0.1.0-beta.1.2",
            "0.1.0-preview.1",
            "0.1.0-ALPHA.1",
            "0.1.0-beta.1-extra",
            "0.1.0--beta.1",
            "0.1.0 ",
            " 0.1.0",
            "0.1.0-beta.-1",
        ] {
            assert!(parse_semver(text).is_err(), "expected rejection: {text:?}");
        }
    }

    #[test]
    fn numeric_bumps_work_and_drop_prerelease() {
        let stable = parse_semver("0.1.0").unwrap();
        assert_eq!(bump_major(&stable).unwrap().to_string(), "1.0.0");
        assert_eq!(bump_minor(&stable).unwrap().to_string(), "0.2.0");
        assert_eq!(bump_patch(&stable).unwrap().to_string(), "0.1.1");

        let pre = parse_semver("0.2.0-beta.2").unwrap();
        assert_eq!(bump_major(&pre).unwrap().to_string(), "1.0.0");
        assert_eq!(bump_minor(&pre).unwrap().to_string(), "0.3.0");
        assert_eq!(bump_patch(&pre).unwrap().to_string(), "0.2.1");
    }

    #[test]
    fn pre_bumps_increment_same_channel_or_start_new_channel() {
        let stable = parse_semver("0.2.0").unwrap();
        assert_eq!(
            bump_pre(&stable, PreChannel::Alpha).unwrap().to_string(),
            "0.2.0-alpha.1"
        );
        assert_eq!(
            bump_pre(&stable, PreChannel::Beta).unwrap().to_string(),
            "0.2.0-beta.1"
        );
        assert_eq!(
            bump_pre(&stable, PreChannel::Rc).unwrap().to_string(),
            "0.2.0-rc.1"
        );

        let beta = parse_semver("0.2.0-beta.1").unwrap();
        assert_eq!(
            bump_pre(&beta, PreChannel::Beta).unwrap().to_string(),
            "0.2.0-beta.2"
        );
        assert_eq!(
            bump_pre(&beta, PreChannel::Rc).unwrap().to_string(),
            "0.2.0-rc.1"
        );
        assert_eq!(
            bump_pre(&beta, PreChannel::Alpha).unwrap().to_string(),
            "0.2.0-alpha.1"
        );
    }

    #[test]
    fn version_file_reads_and_rewrites_atomically_without_leftovers() {
        let root = temp_root("bump");
        write_version_and_changelog(&root, "0.1.0", "## [Unreleased]\n");
        assert_eq!(read_version(&root).unwrap(), "0.1.0");
        write_version_atomic(&root, "0.2.0-beta.1").unwrap();
        assert_eq!(read_version(&root).unwrap(), "0.2.0-beta.1");
        let raw = fs::read_to_string(root.join("VERSION")).unwrap();
        assert_eq!(raw, "0.2.0-beta.1\n");
        let leftovers: Vec<String> = fs::read_dir(&root)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|name| name.starts_with(".VERSION.tmp-"))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn version_check_tag_semver_and_changelog_rules() {
        let root = temp_root("check");
        write_version_and_changelog(
            &root,
            "0.2.0-beta.1",
            "# Changelog\n\n## [Unreleased]\n\n- pending\n",
        );
        // Untagged main check accepts Unreleased while the release is being prepared.
        let msg = version_check(&root, None).unwrap();
        assert!(msg.contains("unreleased"), "{msg}");
        // A release tag needs the exact version section and the matching tag.
        assert!(version_check(&root, Some("v0.2.0-beta.1")).is_err());
        assert!(version_check(&root, Some("v0.2.0")).is_err());

        write_version_and_changelog(
            &root,
            "0.2.0-beta.1",
            "# Changelog\n\n## [Unreleased]\n\n## [0.2.0-beta.1] - 2027-01-02\n\n### Added\n- thing\n",
        );
        assert!(version_check(&root, Some("v0.2.0-beta.1")).is_ok());
        assert!(version_check(&root, Some("0.2.0-beta.1")).is_err());
        assert!(version_check(&root, Some("v0.2.0-beta.2")).is_err());
        // Exact base version section does not satisfy a prerelease or vice versa.
        assert!(changelog_has_version_heading(
            "## [0.2.0] - 2027-01-02\n",
            "0.2.0"
        ));
        assert!(!changelog_has_version_heading(
            "## [0.2.0-beta.1] - 2027-01-02\n",
            "0.2.0"
        ));

        write_version_and_changelog(&root, "0.1.0", "# Changelog\n\nNo headings here.\n");
        assert!(version_check(&root, None).is_err());
        write_version_and_changelog(&root, "0.01.0", "## [Unreleased]\n");
        assert!(read_version(&root).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn changelog_section_extraction_stops_at_next_heading_and_footer() {
        let changelog = "\
# Changelog

Intro text.

## [Unreleased]

- pending item

## [0.2.0-beta.1] - 2027-01-02

### Added

- feature one
- feature two

### Fixed

- bug one

## [0.1.0] - 2026-12-31

### Added

- first release

[Unreleased]: https://github.com/anirudhravipati/scarpa/commits/main
[0.2.0-beta.1]: https://github.com/anirudhravipati/scarpa/releases/tag/v0.2.0-beta.1
[0.1.0]: https://github.com/anirudhravipati/scarpa/releases/tag/v0.1.0
";
        let notes = extract_changelog_section(changelog, "0.2.0-beta.1").unwrap();
        assert_eq!(
            notes,
            "### Added\n\n- feature one\n- feature two\n\n### Fixed\n\n- bug one"
        );
        let notes = extract_changelog_section(changelog, "0.1.0").unwrap();
        assert_eq!(notes, "### Added\n\n- first release");
        let notes = extract_changelog_section(changelog, "Unreleased").unwrap();
        assert_eq!(notes, "- pending item");
        assert!(extract_changelog_section(changelog, "9.9.9").is_err());
        assert!(!notes.contains("https://github.com"));
    }

    #[test]
    fn verify_manifest_signature_accepts_matching_key_and_rejects_tampering() {
        use ring::signature::KeyPair as _;
        let seed = [7u8; 32];
        let keypair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
        let pubkey_hex = hex_lower(keypair.public_key().as_ref());
        let pubkey_b64 = base64::engine::general_purpose::STANDARD.encode(keypair.public_key().as_ref());
        let message = b"{\"schema\":\"scarpa.update/1\",\"version\":\"0.1.0\"}";
        let sig_hex = hex_lower(keypair.sign(message).as_ref());
        verify_ed25519_hex(&pubkey_hex, message, &sig_hex).unwrap();
        verify_ed25519_hex(&pubkey_b64, message, &sig_hex).unwrap();
        assert!(verify_ed25519_hex(&pubkey_hex, b"tampered", &sig_hex).is_err());
        assert!(verify_ed25519_hex(COMMITTED_UPDATE_PUBKEY, message, &sig_hex).is_err());
        assert!(verify_ed25519_hex(&pubkey_hex, message, "zz").is_err());
    }

    #[test]
    fn signing_key_secret_accepts_raw_forms_and_key_file_json() {
        use ring::signature::KeyPair as _;
        let seed = [9u8; 32];
        let seed_hex = hex_lower(&seed);
        let keypair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
        let pub_hex = hex_lower(keypair.public_key().as_ref());
        assert_eq!(parse_signing_key_secret(&seed_hex).unwrap(), seed);
        assert_eq!(
            parse_signing_key_secret(&format!("\u{feff}{seed_hex}\n")).unwrap(),
            seed
        );
        let seed_b64 = base64::engine::general_purpose::STANDARD.encode(seed);
        assert_eq!(parse_signing_key_secret(&seed_b64).unwrap(), seed);
        let json = format!(
            "{{\n  \"schema\": \"scarpa.update.key/1\",\n  \"algorithm\": \"ed25519\",\n  \"public_key\": \"{pub_hex}\",\n  \"private_key\": \"{seed_hex}\"\n}}\n"
        );
        assert_eq!(parse_signing_key_secret(&json).unwrap(), seed);
        let wrong_pub = format!(
            "{{\"schema\":\"scarpa.update.key/1\",\"algorithm\":\"ed25519\",\"public_key\":\"{}\",\"private_key\":\"{seed_hex}\"}}",
            "00".repeat(32)
        );
        assert!(parse_signing_key_secret(&wrong_pub).is_err());
        let wrong_schema = format!(
            "{{\"schema\":\"scarpa.update.key/9\",\"algorithm\":\"ed25519\",\"public_key\":\"{pub_hex}\",\"private_key\":\"{seed_hex}\"}}"
        );
        assert!(parse_signing_key_secret(&wrong_schema).is_err());
        assert!(parse_signing_key_secret("   ").is_err());
    }

    #[test]
    fn build_rs_default_pubkey_parser_reads_multiline_constant() {
        let root = temp_root("pubkey");
        fs::create_dir_all(root.join("loop/update")).unwrap();
        fs::write(
            root.join("loop/update/build.rs"),
            format!(
                "const DEFAULT_PROJECT_PUBKEY: &str =\n    \"{COMMITTED_UPDATE_PUBKEY}\";\n"
            ),
        )
        .unwrap();
        assert_eq!(
            build_rs_default_pubkey(&root).as_deref(),
            Some(COMMITTED_UPDATE_PUBKEY)
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn packaging_layout_matches_updater_flatbin_and_macapp_contract() {
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .unwrap()
            .to_path_buf();
        let nsi = fs::read_to_string(repo.join("packaging/windows/installer.nsi")).unwrap();
        assert!(nsi.contains("SetOutPath \"$INSTDIR\\bin\""), "{nsi}");
        assert!(
            nsi.contains("CreateShortCut \"$SMPROGRAMS\\Scarpa\\Scarpa.lnk\" \"$INSTDIR\\bin\\scarpa-ui.exe\""),
            "{nsi}"
        );
        assert!(
            nsi.contains("\\DefaultIcon\" \"\" \"$INSTDIR\\bin\\scarpa-ui.exe,0\""),
            "{nsi}"
        );
        assert!(
            nsi.contains("'\"$INSTDIR\\bin\\scarpa-ui.exe\" \"%1\"'"),
            "{nsi}"
        );
        assert!(
            !nsi.contains("$INSTDIR\\scarpa-ui.exe"),
            "installer still references the flat root binary: {nsi}"
        );
        // Uninstaller must stay outside bin/ so updater swaps never move it.
        assert!(nsi.contains("WriteUninstaller \"$INSTDIR\\Uninstall.exe\""));
        assert!(nsi.contains("UninstallString\" '\"$INSTDIR\\Uninstall.exe\"'"));

        let desktop = fs::read_to_string(repo.join("packaging/linux/scarpa.desktop")).unwrap();
        assert!(desktop.contains("Exec=/usr/lib/scarpa/bin/scarpa-ui %F\n"), "{desktop}");
        let linux_pkg = fs::read_to_string(repo.join("packaging/linux/package.sh")).unwrap();
        assert!(linux_pkg.contains("\"$DEBROOT/usr/lib/scarpa/bin\""), "{linux_pkg}");
        assert!(linux_pkg.contains("../lib/scarpa/bin/$bin"), "{linux_pkg}");
        assert!(linux_pkg.contains("Exec=/usr/lib/scarpa/bin/scarpa-ui %F"), "{linux_pkg}");
        // linux-x64 (amd64) and linux-arm64 (arm64) parameterization.
        assert!(linux_pkg.contains("linux-x64|x64|amd64|x86_64)"), "{linux_pkg}");
        assert!(linux_pkg.contains("linux-arm64|arm64|aarch64)"), "{linux_pkg}");
        assert!(linux_pkg.contains("DEB_ARCH=\"amd64\""), "{linux_pkg}");
        assert!(linux_pkg.contains("DEB_ARCH=\"arm64\""), "{linux_pkg}");
        assert!(linux_pkg.contains("Architecture: ${DEB_ARCH}"), "{linux_pkg}");
        assert!(linux_pkg.contains("scarpa_${VERSION}_${DEB_ARCH}.deb"), "{linux_pkg}");
        assert!(linux_pkg.contains("scarpa-${VERSION}-${TARGET_ID}.tar.gz"), "{linux_pkg}");
        let appimage = fs::read_to_string(repo.join("packaging/linux/appimage.sh")).unwrap();
        assert!(appimage.contains("linux-arm64|arm64|aarch64)"), "{appimage}");
        assert!(appimage.contains("ARCH=\"${APPIMAGE_ARCH}\""), "{appimage}");
        assert!(appimage.contains("Scarpa-${VERSION}-${TARGET_ID}.AppImage"), "{appimage}");

        let mac_pkg = fs::read_to_string(repo.join("packaging/macos/package.sh")).unwrap();
        assert!(
            mac_pkg.contains("tar -C \"$STAGE\" -czf \"$TARBALL\" Scarpa.app"),
            "{mac_pkg}"
        );
        assert!(
            mac_pkg.contains("Scarpa.app/Contents/MacOS/scarpa-ui"),
            "{mac_pkg}"
        );
        // Optional 4th arg / SCARPA_MACOS_SETUP_HELPER adds the native setup helper to the DMG.
        assert!(mac_pkg.contains("SETUP_HELPER"), "{mac_pkg}");
        assert!(mac_pkg.contains("macOS DMG includes native setup helper"), "{mac_pkg}");
    }

    #[test]
    fn supported_targets_and_artifacts_cover_linux_arm64() {
        let ids: Vec<&str> = SUPPORTED_TARGETS.iter().map(|t| t.0).collect();
        assert_eq!(
            ids,
            vec!["windows-x64", "macos-arm64", "linux-x64", "linux-arm64"]
        );
        let arm = SUPPORTED_TARGETS
            .iter()
            .find(|t| t.0 == "linux-arm64")
            .expect("linux-arm64 in SUPPORTED_TARGETS");
        assert_eq!(arm.1, "aarch64-unknown-linux-gnu");
        assert_eq!(arm.2, "blood-0.0.23-linux-arm64.tar.gz");
        assert_eq!(
            arm.3,
            "d91624e00ac7560d213b17b6e0e44bd147710971a15a4fbd6985bf6efb506d7e"
        );
        assert_eq!(
            artifact_name("linux-arm64", "1.2.3").unwrap(),
            "scarpa-1.2.3-linux-arm64.tar.gz"
        );
        assert_eq!(
            artifact_name("linux-x64", "1.2.3").unwrap(),
            "scarpa-1.2.3-linux-x64.tar.gz"
        );
        assert_eq!(artifact_name("linux-arm64", "0.1.0").unwrap(), "scarpa-0.1.0-linux-arm64.tar.gz");
        assert_eq!(
            artifact_name("macos-arm64", "0.1.0").unwrap(),
            "scarpa-0.1.0-macos-arm64.tar.gz"
        );
    }

    #[test]
    fn setup_file_names_and_target_mapping() {
        assert_eq!(
            setup_file_name("0.1.0", "windows-x64").unwrap(),
            "Scarpa-Setup-0.1.0-windows-x64.exe"
        );
        for target in ["macos-arm64", "linux-x64", "linux-arm64"] {
            assert_eq!(
                setup_file_name("0.2.0-beta.1", target).unwrap(),
                format!("Scarpa-Setup-0.2.0-beta.1-{target}")
            );
        }
        assert!(setup_file_name("0.1.0", "windows-arm64").is_err());
        assert!(setup_file_name("0.1.0", "linux-x64").unwrap().ends_with("linux-x64"));
        let ids: Vec<&str> = SUPPORTED_TARGETS.iter().map(|t| t.0).collect();
        assert_eq!(
            ids,
            vec!["windows-x64", "macos-arm64", "linux-x64", "linux-arm64"]
        );
    }

    #[test]
    fn release_asset_list_includes_setup_helpers() {
        for name in [
            "Scarpa-Setup-0.1.0-windows-x64.exe",
            "Scarpa-Setup-0.1.0-macos-arm64",
            "Scarpa-Setup-0.1.0-linux-x64",
            "Scarpa-Setup-0.1.0-linux-arm64",
            "Scarpa-0.1.0-macos-arm64.dmg",
            "scarpa-0.1.0-linux-arm64.tar.gz",
            "scarpa_0.1.0_arm64.deb",
            "scarpa-update.json",
            "scarpa-update.json.sig",
        ] {
            assert!(is_release_asset(name), "{name} should be a release asset");
        }
        assert!(!is_release_asset("SHA256SUMS.txt"));
        assert!(!is_release_asset("release-notes.md"));
    }
}


