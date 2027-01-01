//! Command-line entry points for `scarpa-install` and `scarpa-uninstall`.
//!
//! Exit codes: 0 success, 1 typed runtime error
//! (`scarpa-install for <subject>: <reason>` / `scarpa-uninstall for ...` on
//! stderr), 2 usage (`<prog> for usage: <reason>`). With `--json`, a successful
//! run prints exactly one compact JSON result object on stdout; failures keep
//! stdout empty and print the typed line on stderr (same convention as
//! `scarpa-update`).

use std::ffi::OsString;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::time::Duration;

use crate::error::{InstallError, InstallResult};
use crate::install::{self, InstallOptions};
use crate::target::{resolve_install_root, TARGET_TRIPLE, VERSION};
use crate::uninstall::{self, resolve_uninstall_root, UninstallOptions};

pub const MAX_WAIT_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramMode {
    Installer,
    Uninstaller,
}

impl ProgramMode {
    pub fn program_name(self) -> &'static str {
        match self {
            ProgramMode::Installer => "scarpa-install",
            ProgramMode::Uninstaller => "scarpa-uninstall",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    Install(InstallCli),
    Uninstall(UninstallCli),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct InstallCli {
    dir: Option<PathBuf>,
    yes: bool,
    launch: bool,
    no_shell_integration: bool,
    force: bool,
    json: bool,
    quiet: bool,
    bin_link: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct UninstallCli {
    dir: Option<PathBuf>,
    yes: bool,
    json: bool,
    quiet: bool,
    no_shell_integration: bool,
    wait_ms: u64,
}

fn help_text(mode: ProgramMode) -> String {
    match mode {
        ProgramMode::Installer => format!(
            "scarpa-install {VERSION} — native Scarpa installer\n\
\n\
USAGE:\n\
  scarpa-install [--dir DIR] [--yes] [--launch] [--no-shell-integration] [--force]\n\
                 [--json] [--quiet] [--bin-link]\n\
  scarpa-install --uninstall [--dir DIR] [--yes] [--json] [--quiet] [--no-shell-integration]\n\
\n\
OPTIONS:\n\
  --dir DIR                 install root (default: platform per-user root)\n\
  --yes                     non-interactive; do not prompt for confirmation\n\
  --launch                  launch scarpa-ui after a successful install\n\
  --no-shell-integration    skip shortcut/registry/desktop/MIME/link writes\n\
  --force                   replace an existing install at the same or newer version\n\
  --bin-link                also create the optional CLI symlink (Linux/macOS)\n\
  --json                    print one machine-readable result object on stdout\n\
  --quiet                   suppress progress output on stderr\n\
  --uninstall               uninstall instead of installing (alias of scarpa-uninstall)\n\
  --version                 print `scarpa-install <version> (<target-triple>)`\n\
  --help                    print this help\n\
\n\
The self-extracting setup executable reads its appended SCARPA-SETUP/1 payload,\n\
validates bounds and SHA-256 before writing anything, extracts to a sibling\n\
staging directory and swaps atomically. No network access, no admin elevation.\n"
        ),
        ProgramMode::Uninstaller => format!(
            "scarpa-uninstall {VERSION} — Scarpa uninstaller\n\
\n\
USAGE:\n\
  scarpa-uninstall [--dir DIR] [--yes] [--json] [--quiet] [--no-shell-integration]\n\
                   [--wait-ms N]\n\
\n\
OPTIONS:\n\
  --dir DIR                 install root (default: install root containing this\n\
                            uninstaller, else the platform default root)\n\
  --yes                     non-interactive; do not prompt for confirmation\n\
  --no-shell-integration    skip shortcut/registry/desktop/MIME/link removal\n\
  --wait-ms N               bounded wait (0..={MAX_WAIT_MS} ms) for processes from this\n\
                            install to exit before refusing (default 3000)\n\
  --json                    print one machine-readable result object on stdout\n\
  --quiet                   suppress progress output on stderr\n\
  --version                 print `scarpa-uninstall <version> (<target-triple>)`\n\
  --help                    print this help\n\
\n\
Removes only the payload (bin/ or Scarpa.app), installed uninstaller, install\n\
manifest and shell integration that belong to this install. Never touches plans,\n\
settings, models, audit directories or updater state.\n"
        ),
    }
}

fn version_line(mode: ProgramMode) -> String {
    format!("{} {VERSION} ({TARGET_TRIPLE})", mode.program_name())
}

fn take_value(
    args: &mut impl Iterator<Item = OsString>,
    inline: Option<&str>,
    flag: &str,
) -> InstallResult<OsString> {
    if let Some(v) = inline {
        if v.is_empty() {
            return Err(InstallError::usage(format!("{flag} requires a non-empty value")));
        }
        return Ok(OsString::from(v));
    }
    args.next()
        .ok_or_else(|| InstallError::usage(format!("{flag} requires a value")))
}

fn parse_install_args(args: Vec<OsString>, allow_uninstall_alias: bool) -> InstallResult<Command> {
    let mut cli = InstallCli::default();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let s = arg.to_string_lossy();
        if s == "--help" || s == "-h" {
            return Ok(Command::Help);
        } else if s == "--version" || s == "-V" {
            return Ok(Command::Version);
        } else if s == "--yes" {
            cli.yes = true;
        } else if s == "--launch" {
            cli.launch = true;
        } else if s == "--no-shell-integration" {
            cli.no_shell_integration = true;
        } else if s == "--force" {
            cli.force = true;
        } else if s == "--json" {
            cli.json = true;
        } else if s == "--quiet" {
            cli.quiet = true;
        } else if s == "--bin-link" {
            cli.bin_link = true;
        } else if s == "--uninstall" {
            if !allow_uninstall_alias {
                return Err(InstallError::usage(
                    "--uninstall is not an option of scarpa-uninstall",
                ));
            }
            // Handled by the pre-scan; seeing it again is harmless.
        } else if s == "--dir" || s.starts_with("--dir=") {
            let inline = s.strip_prefix("--dir=");
            let value = take_value(&mut it, inline, "--dir")?;
            cli.dir = Some(PathBuf::from(value));
        } else if s.starts_with('-') {
            return Err(InstallError::usage(format!("unknown option {s}")));
        } else {
            return Err(InstallError::usage(format!(
                "unexpected argument {s:?} (this program takes options only)"
            )));
        }
    }
    Ok(Command::Install(cli))
}

fn parse_uninstall_args(args: Vec<OsString>) -> InstallResult<Command> {
    let mut cli = UninstallCli {
        dir: None,
        yes: false,
        json: false,
        quiet: false,
        no_shell_integration: false,
        wait_ms: 3000,
    };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let s = arg.to_string_lossy();
        if s == "--help" || s == "-h" {
            return Ok(Command::Help);
        } else if s == "--version" || s == "-V" {
            return Ok(Command::Version);
        } else if s == "--yes" {
            cli.yes = true;
        } else if s == "--json" {
            cli.json = true;
        } else if s == "--quiet" {
            cli.quiet = true;
        } else if s == "--no-shell-integration" {
            cli.no_shell_integration = true;
        } else if s == "--dir" || s.starts_with("--dir=") {
            let inline = s.strip_prefix("--dir=");
            let value = take_value(&mut it, inline, "--dir")?;
            cli.dir = Some(PathBuf::from(value));
        } else if s == "--wait-ms" || s.starts_with("--wait-ms=") {
            let inline = s.strip_prefix("--wait-ms=");
            let value = take_value(&mut it, inline, "--wait-ms")?;
            let text = value.to_string_lossy();
            let ms: u64 = text.parse().map_err(|_| {
                InstallError::usage(format!("--wait-ms expects an integer, got {text:?}"))
            })?;
            if ms > MAX_WAIT_MS {
                return Err(InstallError::usage(format!(
                    "--wait-ms must be 0..={MAX_WAIT_MS}, got {ms}"
                )));
            }
            cli.wait_ms = ms;
        } else if s.starts_with('-') {
            return Err(InstallError::usage(format!("unknown option {s}")));
        } else {
            return Err(InstallError::usage(format!(
                "unexpected argument {s:?} (this program takes options only)"
            )));
        }
    }
    Ok(Command::Uninstall(cli))
}

fn parse(mode: ProgramMode, args: Vec<OsString>) -> InstallResult<Command> {
    match mode {
        ProgramMode::Installer => {
            let uninstall = args.iter().any(|a| a == "--uninstall");
            if uninstall {
                let rest: Vec<OsString> = args
                    .into_iter()
                    .filter(|a| a != "--uninstall")
                    .collect();
                parse_uninstall_args(rest)
            } else {
                parse_install_args(args, true)
            }
        }
        ProgramMode::Uninstaller => parse_uninstall_args(args),
    }
}

fn confirm(prompt: &str, assume_yes: bool, json: bool, quiet: bool) -> InstallResult<()> {
    // Non-interactive contexts (scripts, CI, double-click launched uninstaller)
    // proceed; an interactive terminal without --yes gets one confirmation.
    if assume_yes || json || quiet || !std::io::stdin().is_terminal() {
        return Ok(());
    }
    eprint!("{prompt} [Y/n] ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|e| InstallError::io_reason("stdin", format!("cannot read confirmation: {e}")))?;
    let answer = line.trim().to_ascii_lowercase();
    if answer.is_empty() || answer == "y" || answer == "yes" {
        Ok(())
    } else {
        Err(InstallError::Cancelled(
            "cancelled at the confirmation prompt (pass --yes for non-interactive use)"
                .to_string(),
        ))
    }
}

fn progress_printer(quiet: bool, json: bool, prog: &'static str) -> impl FnMut(&str) {
    move |msg: &str| {
        if !quiet && !json {
            eprintln!("{prog}: {msg}");
        }
    }
}

fn print_json<T: serde::Serialize>(value: &T) -> InstallResult<()> {
    let text = serde_json::to_string(value)
        .map_err(|e| InstallError::io_reason("stdout", format!("cannot serialize result: {e}")))?;
    println!("{text}");
    Ok(())
}

fn run_install(cli: InstallCli) -> InstallResult<()> {
    let root = resolve_install_root(cli.dir.as_deref())?;
    confirm(
        &format!("Install Scarpa to {}?", root.display()),
        cli.yes,
        cli.json,
        cli.quiet,
    )?;
    let opts = InstallOptions {
        dir: cli.dir,
        launch: cli.launch,
        no_shell_integration: cli.no_shell_integration,
        force: cli.force,
        bin_link: cli.bin_link,
    };
    let mut progress = progress_printer(cli.quiet, cli.json, "scarpa-install");
    let report = install::install_self(&opts, &mut progress)?;
    if cli.json {
        print_json(&report)?;
    } else if !cli.quiet {
        println!(
            "installed Scarpa {} to {} ({} files, {} bytes, {} ms)",
            report.version, report.root, report.files, report.bytes, report.elapsed_ms
        );
    }
    Ok(())
}

fn run_uninstall(cli: UninstallCli) -> InstallResult<()> {
    let current_exe = std::env::current_exe().ok();
    let root = resolve_uninstall_root(cli.dir.as_deref(), current_exe.as_deref())?;
    confirm(
        &format!("Uninstall Scarpa from {}?", root.display()),
        cli.yes,
        cli.json,
        cli.quiet,
    )?;
    let opts = UninstallOptions {
        dir: cli.dir,
        no_shell_integration: cli.no_shell_integration,
        wait: Duration::from_millis(cli.wait_ms),
    };
    let mut progress = progress_printer(cli.quiet, cli.json, "scarpa-uninstall");
    let report = uninstall::uninstall(&opts, &mut progress)?;
    if cli.json {
        print_json(&report)?;
    } else if !cli.quiet {
        println!(
            "uninstalled Scarpa from {} ({} ms)",
            report.root, report.elapsed_ms
        );
    }
    Ok(())
}

/// Run the CLI and return the process exit code.
pub fn run(mode: ProgramMode, args: Vec<OsString>) -> i32 {
    let prog = match mode {
        ProgramMode::Installer => "scarpa-install",
        ProgramMode::Uninstaller => "scarpa-uninstall",
    };
    let command = match parse(mode, args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{}", e.render(prog));
            return e.exit_code();
        }
    };
    match command {
        Command::Help => {
            print!("{}", help_text(mode));
            0
        }
        Command::Version => {
            println!("{}", version_line(mode));
            0
        }
        Command::Install(cli) => match run_install(cli) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{}", e.render(prog));
                e.exit_code()
            }
        },
        Command::Uninstall(cli) => match run_uninstall(cli) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{}", e.render(prog));
                e.exit_code()
            }
        },
    }
}

/// Run using `std::env::args_os()`.
pub fn run_main(mode: ProgramMode) -> i32 {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    run(mode, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_install_flags_including_equals_forms() {
        let cmd = parse(
            ProgramMode::Installer,
            os(&[
                "--dir",
                "C:/tmp/Scarpa",
                "--yes",
                "--launch",
                "--no-shell-integration",
                "--force",
                "--json",
                "--quiet",
                "--bin-link",
            ]),
        )
        .unwrap();
        match cmd {
            Command::Install(c) => {
                assert_eq!(c.dir, Some(PathBuf::from("C:/tmp/Scarpa")));
                assert!(c.yes && c.launch && c.no_shell_integration && c.force && c.json && c.quiet && c.bin_link);
            }
            other => panic!("unexpected {other:?}"),
        }
        let cmd = parse(ProgramMode::Installer, os(&["--dir=/tmp/x"])).unwrap();
        match cmd {
            Command::Install(c) => assert_eq!(c.dir, Some(PathBuf::from("/tmp/x"))),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parses_uninstall_alias_and_rejects_install_only_flags() {
        let cmd = parse(
            ProgramMode::Installer,
            os(&["--uninstall", "--dir", "/tmp/x", "--yes", "--wait-ms=0"]),
        )
        .unwrap();
        match cmd {
            Command::Uninstall(c) => {
                assert_eq!(c.dir, Some(PathBuf::from("/tmp/x")));
                assert!(c.yes);
                assert_eq!(c.wait_ms, 0);
            }
            other => panic!("unexpected {other:?}"),
        }
        // Install-only flags are refused in uninstall mode.
        assert!(parse(ProgramMode::Installer, os(&["--uninstall", "--launch"])).is_err());
        assert!(parse(ProgramMode::Installer, os(&["--uninstall", "--bin-link"])).is_err());
        assert!(parse(ProgramMode::Uninstaller, os(&["--dir"])).is_err());
        assert!(parse(ProgramMode::Uninstaller, os(&["--wait-ms", "999999"])).is_err());
        assert!(parse(ProgramMode::Uninstaller, os(&["--wait-ms", "abc"])).is_err());
        assert!(parse(ProgramMode::Uninstaller, os(&["--uninstall"])).is_err());
        assert!(parse(ProgramMode::Uninstaller, os(&["--force"])).is_err());
        assert!(parse(ProgramMode::Installer, os(&["--bogus"])).is_err());
        assert!(parse(ProgramMode::Installer, os(&["positional"])).is_err());
        assert!(parse(ProgramMode::Installer, os(&["--dir="])).is_err());
    }

    #[test]
    fn help_and_version_parse_and_render() {
        for mode in [ProgramMode::Installer, ProgramMode::Uninstaller] {
            assert_eq!(parse(mode, os(&["--help"])).unwrap(), Command::Help);
            assert_eq!(parse(mode, os(&["-h"])).unwrap(), Command::Help);
            assert_eq!(parse(mode, os(&["--version"])).unwrap(), Command::Version);
            assert_eq!(parse(mode, os(&["-V"])).unwrap(), Command::Version);
            let help = help_text(mode);
            assert!(help.contains(mode.program_name()));
            assert!(help.contains("--dir DIR"));
        }
        assert!(version_line(ProgramMode::Installer).starts_with("scarpa-install "));
        assert!(version_line(ProgramMode::Uninstaller).starts_with("scarpa-uninstall "));
        assert!(version_line(ProgramMode::Installer).contains(TARGET_TRIPLE));
        let help_install = help_text(ProgramMode::Installer);
        for flag in [
            "--dir",
            "--yes",
            "--launch",
            "--no-shell-integration",
            "--force",
            "--json",
            "--quiet",
            "--uninstall",
        ] {
            assert!(help_install.contains(flag), "missing {flag}");
        }
        let help_uninstall = help_text(ProgramMode::Uninstaller);
        assert!(help_uninstall.contains("--wait-ms"));
    }

    #[test]
    fn usage_errors_render_with_exit_code_2_typed_with_1() {
        let u = InstallError::usage("bad flag");
        assert_eq!(u.exit_code(), 2);
        assert_eq!(u.render("scarpa-install"), "scarpa-install for usage: bad flag");
        let io = InstallError::io_reason("C:/x", "denied");
        assert_eq!(io.exit_code(), 1);
        assert_eq!(io.kind(), "io");
        assert_eq!(
            io.render("scarpa-uninstall"),
            "scarpa-uninstall for C:/x: denied"
        );
        let ai = InstallError::AlreadyInstalled {
            root: "C:/root".into(),
            installed: "0.2.0".into(),
            incoming: "0.1.0".into(),
        };
        let text = ai.render("scarpa-install");
        assert!(text.contains("scarpa-update"));
        assert!(text.contains("--force"));
        assert!(text.contains("0.2.0"));
        assert_eq!(ai.exit_code(), 1);
        let unk = InstallError::AlreadyInstalled {
            root: "C:/root".into(),
            installed: "unknown".into(),
            incoming: "0.1.0".into(),
        };
        assert!(unk.render("scarpa-install").contains("--force"));
    }
}
