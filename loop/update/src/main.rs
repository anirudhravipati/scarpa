//! `scarpa-update` command line interface.
//!
//! Exit codes: 0 success; 1 typed failure (`scarpa-update for <path/url>: <reason>`
//! on stderr); 2 usage error (`scarpa-update for usage: <reason>`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use scarpa_update::apply::{
    apply_update, install_update, rollback_update, status_update, ApplyOptions, InstallOptions,
    RollbackOptions, StatusOptions,
};
use scarpa_update::error::{UpdateError, UpdateResult};
use scarpa_update::net::{
    CancelToken, NetworkOptions, DEFAULT_CONNECT_TIMEOUT, DEFAULT_IDLE_TIMEOUT,
    DEFAULT_RESPONSE_TIMEOUT, DEFAULT_TOTAL_TIMEOUT,
};
use scarpa_update::sign::{sign_file, write_key_file};
use scarpa_update::stage::{check_update, download_update, CheckOptions, DownloadOptions};


const HELP: &str = "\
scarpa-update — Scarpa signed on-demand updater (Ed25519 manifest signatures)

USAGE:
  scarpa-update --version
  scarpa-update check [--manifest URL|PATH] [--sig URL|PATH] [--current VER] [--target ID]
                      [--channel CH] [--json]
  scarpa-update download [--manifest URL|PATH] [--sig URL|PATH] [--target ID] [--channel CH]
                         [--current VER] [--data-dir DIR] [--install-dir DIR] [--json]
  scarpa-update install [--install-dir DIR] [--data-dir DIR] [--relaunch] [--version VER]
                        [--wait] [--json]
  scarpa-update rollback [--install-dir DIR] [--data-dir DIR] [--json]
  scarpa-update status [--install-dir DIR] [--data-dir DIR] [--json]
  scarpa-update keygen --out-key FILE [--force] [--json]
  scarpa-update sign FILE --key FILE [--out FILE] [--json]
  scarpa-update --help

COMMANDS:
  check      Fetch the manifest + detached signature, verify the Ed25519 signature BEFORE
             trusting content, compare SemVer with --current (default: the built version),
             and report up_to_date or available {version, notes_url, size, sha256}. Refuses
             downgrades, garbage, wrong schema/channel/target, and unsupported URLs.
  download   Download the target artifact with the 256 MiB cap, verify pinned size + SHA-256
             (manifest signature already verified), extract safely (no absolute/.. paths,
             no symlinks/hardlinks/special/duplicate entries; bounded entry count + bytes)
             into <data>/staged/<version>/, write staged.json + manifest copy atomically.
             Failures leave previous staged state intact and no partial files.
  install    Mark the highest staged version (or --version VER) pending and spawn a detached
             `apply` worker; --wait runs the worker in the foreground and reports its result.
             --relaunch asks the worker to start the new UI and wait for boot-ok.
  rollback   Swap back to the previous version (refuses while the UI process is running).
  status     Honest staged/pending/pending_boot/current/previous/boot-ok/last-rollback report.
  keygen     Write a new Ed25519 key file (JSON: public_key + private_key hex; mode 0600 on
             Unix). Release tooling; the private key never belongs in the repository.
  sign       Sign FILE's exact bytes; writes lowercase hex + newline to FILE.sig (or --out).

OPTIONS:
  --manifest URL|PATH  Manifest source (default: $SCARPA_UPDATE_MANIFEST, else
                       https://github.com/anirudhravipati/scarpa/releases/latest/download/scarpa-update.json)
  --sig URL|PATH       Detached signature source (default: <manifest>.sig)
  --current VER        Current version to compare (default: built version)
  --target ID          windows-x64 | macos-arm64 | linux-x64 | linux-arm64 (default: this host's target)
  --channel CH         Requested channel (default: stable); manifest channel must match.
                       stable refuses pre-release versions (-alpha/-beta/-rc); beta accepts
                       pre-release and stable versions
  --data-dir DIR       Updates cache/state dir (default: platform table; precedence:
                       --data-dir > non-empty $SCARPA_UPDATE_DATA_DIR > platform default)
  --install-dir DIR    Windows/Linux root containing bin/; macOS parent of Scarpa.app/
  --relaunch           Relaunch the new UI after swap and wait up to 20 s for boot-ok.json
  --json               Compact JSON on stdout for query commands
  --connect-timeout-ms N / --idle-timeout-ms N / --total-timeout-ms N
                       Bounded network timeouts (defaults 20000 / 30000 / 1800000 ms)

SAFETY:
  Network is used only by explicit check/download. The public key is resolved from
  $SCARPA_UPDATE_PUBKEY (tests/dev) else the committed project update public key
  embedded at build time (private half held only in CI secret SCARPA_UPDATE_SIGNING_KEY).
  Redirects are
  followed manually up to 5 times and never to a non-HTTPS URL (loopback HTTP is allowed
  for local fixtures). Manifests are capped at 256 KiB, artifacts at 256 MiB. Never swaps
  while the UI process runs; never touches user plans, settings, models or agent/bridge
  data; rollback is available after a successful swap.

EXIT CODES:
  0  success
  1  typed failure: stderr `scarpa-update for <path/url>: <reason>`
  2  usage error:    stderr `scarpa-update for usage: <reason>`
";

const APPLY_HELP: &str = "\
scarpa-update apply — internal apply worker (hidden from main help; documented for tests)

USAGE:
  scarpa-update apply [--install-dir DIR] [--data-dir DIR] [--relaunch|--no-relaunch]
                      [--ui-pid PID] [--ui-name NAME]... [--ui-exit-timeout-ms N]
                      [--health-timeout-ms N] [--ui-bin PATH] [--json]

The worker verifies the staged payload against its signed manifest, waits up to the short
UI-exit timeout (default 5000 ms) for the UI process to exit and aborts untouched if it does
not, copies the payload to a same-parent next sibling, swaps atomically, writes state.json
(current, previous, pending_boot), and with --relaunch starts the new UI and waits up to
20000 ms for <data-dir>/boot-ok.json (version matching the new version). If the new process
exits early or no marker appears it swaps back to previous, records rollback_reason and
last_rollback, relaunches the previous UI, cleans staging, and exits 1 with a typed error.
Without --relaunch it swaps and leaves pending_boot set (honest: not boot-confirmed); a
later `apply --relaunch` resumes the health check without re-swapping. Idempotent: nothing
pending is a success no-op.
";

fn usage_fail(reason: &str) -> i32 {
    eprintln!("scarpa-update for usage: {reason}");
    2
}

fn fail(err: &UpdateError, default_context: &str) -> i32 {
    eprintln!("{}", err.cli_line(default_context));
    err.exit_code()
}

fn split_flag(tok: &str) -> (&str, Option<&str>) {
    if let Some(eq) = tok.find('=') {
        (&tok[..eq], Some(&tok[eq + 1..]))
    } else {
        (tok, None)
    }
}

fn reject_inline(flag: &str, inline: Option<&str>) -> UpdateResult<()> {
    if inline.is_some() {
        Err(UpdateError::usage(format!(
            "{flag} does not take a value"
        )))
    } else {
        Ok(())
    }
}

fn take_value(
    args: &[String],
    i: &mut usize,
    inline: Option<&str>,
    flag: &str,
) -> UpdateResult<String> {
    if let Some(v) = inline {
        if v.is_empty() {
            return Err(UpdateError::usage(format!("{flag} requires a value")));
        }
        return Ok(v.to_string());
    }
    *i += 1;
    if *i >= args.len() {
        return Err(UpdateError::usage(format!("{flag} requires a value")));
    }
    Ok(args[*i].clone())
}

fn parse_u64(value: &str, flag: &str, positive: bool) -> UpdateResult<u64> {
    let n = value
        .parse::<u64>()
        .map_err(|_| UpdateError::usage(format!("{flag} expects an integer, got {value:?}")))?;
    if positive && n == 0 {
        return Err(UpdateError::usage(format!("{flag} must be greater than 0")));
    }
    Ok(n)
}

fn parse_u32(value: &str, flag: &str) -> UpdateResult<u32> {
    value
        .parse::<u32>()
        .map_err(|_| UpdateError::usage(format!("{flag} expects an integer, got {value:?}")))
}

fn parse_ms(value: &str, flag: &str) -> UpdateResult<Duration> {
    Ok(Duration::from_millis(parse_u64(value, flag, true)?))
}

fn install_ctrlc(cancel: &CancelToken) {
    let token = cancel.clone();
    let _ = ctrlc::set_handler(move || {
        token.cancel();
    });
}

fn default_network() -> NetworkOptions {
    NetworkOptions {
        connect_timeout: DEFAULT_CONNECT_TIMEOUT,
        response_timeout: DEFAULT_RESPONSE_TIMEOUT,
        idle_timeout: DEFAULT_IDLE_TIMEOUT,
        poll_interval: Duration::from_millis(100),
        total_timeout: Some(DEFAULT_TOTAL_TIMEOUT),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run(&args);
    std::process::exit(code);
}

fn run(args: &[String]) -> i32 {
    if args.is_empty() {
        return usage_fail(
            "missing command (expected check, download, install, rollback, status, keygen, sign, --version or --help)",
        );
    }
    match args[0].as_str() {
        "--help" | "-h" | "help" => {
            print!("{HELP}");
            0
        }
        "--version" | "-V" => {
            println!("{}", scarpa_update::version_line());
            0
        }
        "check" => {
            if args[1..].iter().any(|a| a == "--help" || a == "-h") {
                print!("{HELP}");
                return 0;
            }
            cmd_check(&args[1..])
        }
        "download" => {
            if args[1..].iter().any(|a| a == "--help" || a == "-h") {
                print!("{HELP}");
                return 0;
            }
            cmd_download(&args[1..])
        }
        "install" => {
            if args[1..].iter().any(|a| a == "--help" || a == "-h") {
                print!("{HELP}");
                return 0;
            }
            cmd_install(&args[1..])
        }
        "apply" => {
            if args[1..].iter().any(|a| a == "--help" || a == "-h") {
                print!("{APPLY_HELP}");
                return 0;
            }
            cmd_apply(&args[1..])
        }
        "rollback" => {
            if args[1..].iter().any(|a| a == "--help" || a == "-h") {
                print!("{HELP}");
                return 0;
            }
            cmd_rollback(&args[1..])
        }
        "status" => {
            if args[1..].iter().any(|a| a == "--help" || a == "-h") {
                print!("{HELP}");
                return 0;
            }
            cmd_status(&args[1..])
        }
        "keygen" => {
            if args[1..].iter().any(|a| a == "--help" || a == "-h") {
                print!("{HELP}");
                return 0;
            }
            cmd_keygen(&args[1..])
        }
        "sign" => {
            if args[1..].iter().any(|a| a == "--help" || a == "-h") {
                print!("{HELP}");
                return 0;
            }
            cmd_sign(&args[1..])
        }
        other => usage_fail(&format!("unknown command {other:?}")),
    }
}

fn cmd_check(args: &[String]) -> i32 {
    let mut opts = CheckOptions {
        manifest: None,
        signature: None,
        current: None,
        target: None,
        channel: "stable".to_string(),
        public_key: None,
        network: default_network(),
        cancel: CancelToken::new(),
    };
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        let r: UpdateResult<()> = match flag {
            "--json" => reject_inline(flag, inline).map(|_| json = true),
            "--manifest" => take_value(args, &mut i, inline, flag).map(|v| opts.manifest = Some(v)),
            "--sig" => take_value(args, &mut i, inline, flag).map(|v| opts.signature = Some(v)),
            "--current" => take_value(args, &mut i, inline, flag).map(|v| opts.current = Some(v)),
            "--target" => take_value(args, &mut i, inline, flag).map(|v| opts.target = Some(v)),
            "--channel" => take_value(args, &mut i, inline, flag).map(|v| opts.channel = v),
            "--connect-timeout-ms" => take_value(args, &mut i, inline, flag).and_then(|v| {
                parse_ms(&v, flag).map(|d| opts.network.connect_timeout = d)
            }),
            "--idle-timeout-ms" => take_value(args, &mut i, inline, flag).and_then(|v| {
                parse_ms(&v, flag).map(|d| opts.network.idle_timeout = d)
            }),
            "--total-timeout-ms" => take_value(args, &mut i, inline, flag).and_then(|v| {
                parse_ms(&v, flag).map(|d| opts.network.total_timeout = Some(d))
            }),
            other => Err(UpdateError::usage(format!(
                "check: unknown option {other:?}"
            ))),
        };
        if let Err(e) = r {
            return fail(&e, "check");
        }
        i += 1;
    }
    install_ctrlc(&opts.cancel);
    match check_update(&opts) {
        Ok(report) => {
            if json {
                println!("{}", serde_json::to_string(&report).unwrap_or_else(|_| "{}".into()));
            } else if report.status == "available" {
                println!(
                    "update available: {} (current {}, channel {}, target {})",
                    report.version, report.current_version, report.channel, report.target
                );
                println!("  notes:  {}", report.notes_url);
                println!("  size:   {} bytes", report.size);
                println!("  sha256: {}", report.sha256);
            } else {
                println!(
                    "up to date: {} (channel {}, target {})",
                    report.current_version, report.channel, report.target
                );
            }
            0
        }
        Err(e) => fail(&e, "check"),
    }
}

fn cmd_download(args: &[String]) -> i32 {
    let mut opts = DownloadOptions {
        manifest: None,
        signature: None,
        target: None,
        channel: "stable".to_string(),
        current: None,
        install_dir: None,
        data_dir: None,
        public_key: None,
        network: default_network(),
        cancel: CancelToken::new(),
    };
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        let r: UpdateResult<()> = match flag {
            "--json" => reject_inline(flag, inline).map(|_| json = true),
            "--manifest" => take_value(args, &mut i, inline, flag).map(|v| opts.manifest = Some(v)),
            "--sig" => take_value(args, &mut i, inline, flag).map(|v| opts.signature = Some(v)),
            "--target" => take_value(args, &mut i, inline, flag).map(|v| opts.target = Some(v)),
            "--channel" => take_value(args, &mut i, inline, flag).map(|v| opts.channel = v),
            "--current" => take_value(args, &mut i, inline, flag).map(|v| opts.current = Some(v)),
            "--install-dir" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.install_dir = Some(PathBuf::from(v)))
            }
            "--data-dir" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.data_dir = Some(PathBuf::from(v)))
            }
            "--connect-timeout-ms" => take_value(args, &mut i, inline, flag).and_then(|v| {
                parse_ms(&v, flag).map(|d| opts.network.connect_timeout = d)
            }),
            "--idle-timeout-ms" => take_value(args, &mut i, inline, flag).and_then(|v| {
                parse_ms(&v, flag).map(|d| opts.network.idle_timeout = d)
            }),
            "--total-timeout-ms" => take_value(args, &mut i, inline, flag).and_then(|v| {
                parse_ms(&v, flag).map(|d| opts.network.total_timeout = Some(d))
            }),
            other => Err(UpdateError::usage(format!(
                "download: unknown option {other:?}"
            ))),
        };
        if let Err(e) = r {
            return fail(&e, "download");
        }
        i += 1;
    }
    install_ctrlc(&opts.cancel);
    match download_update(&opts) {
        Ok(report) => {
            if json {
                println!("{}", serde_json::to_string(&report).unwrap_or_else(|_| "{}".into()));
            } else {
                println!(
                    "staged {} for {} at {}",
                    report.version, report.target, report.staged_dir
                );
                println!("  sha256: {} ({} bytes)", report.sha256, report.size);
            }
            0
        }
        Err(e) => fail(&e, "download"),
    }
}

fn cmd_install(args: &[String]) -> i32 {
    let mut opts = InstallOptions::default();
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        let r: UpdateResult<()> = match flag {
            "--json" => reject_inline(flag, inline).map(|_| json = true),
            "--relaunch" => reject_inline(flag, inline).map(|_| opts.relaunch = true),
            "--wait" => reject_inline(flag, inline).map(|_| opts.wait = true),
            "--install-dir" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.install_dir = Some(PathBuf::from(v)))
            }
            "--data-dir" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.data_dir = Some(PathBuf::from(v)))
            }
            "--version" => take_value(args, &mut i, inline, flag).map(|v| opts.version = Some(v)),
            "--ui-pid" => take_value(args, &mut i, inline, flag)
                .and_then(|v| parse_u32(&v, flag).map(|p| opts.ui_pid = Some(p))),
            "--ui-exit-timeout-ms" => take_value(args, &mut i, inline, flag)
                .and_then(|v| parse_ms(&v, flag).map(|d| opts.ui_exit_timeout = d)),
            "--health-timeout-ms" => take_value(args, &mut i, inline, flag)
                .and_then(|v| parse_ms(&v, flag).map(|d| opts.health_timeout = d)),
            "--ui-bin" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.ui_bin = Some(PathBuf::from(v)))
            }
            "--ui-name" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.ui_names.push(v))
            }
            other => Err(UpdateError::usage(format!(
                "install: unknown option {other:?}"
            ))),
        };
        if let Err(e) = r {
            return fail(&e, "install");
        }
        i += 1;
    }
    install_ctrlc(&opts.cancel);
    match install_update(&opts) {
        Ok(report) => {
            if json {
                println!("{}", serde_json::to_string(&report).unwrap_or_else(|_| "{}".into()));
            } else if report.pending {
                println!(
                    "pending {} ({}); apply worker pid {}",
                    report.version,
                    report.install_dir,
                    report
                        .worker_pid
                        .map(|p| p.to_string())
                        .unwrap_or_else(|| "?".into())
                );
            } else {
                println!(
                    "{} {} (current {}, previous {})",
                    report.status,
                    report.version,
                    report.current.as_deref().unwrap_or("unknown"),
                    report.previous.as_deref().unwrap_or("none")
                );
            }
            0
        }
        Err(e) => fail(&e, "install"),
    }
}

fn cmd_apply(args: &[String]) -> i32 {
    let mut opts = ApplyOptions::default();
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        let r: UpdateResult<()> = match flag {
            "--json" => reject_inline(flag, inline).map(|_| json = true),
            "--relaunch" => reject_inline(flag, inline).map(|_| opts.relaunch = Some(true)),
            "--no-relaunch" => reject_inline(flag, inline).map(|_| opts.relaunch = Some(false)),
            "--install-dir" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.install_dir = Some(PathBuf::from(v)))
            }
            "--data-dir" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.data_dir = Some(PathBuf::from(v)))
            }
            "--ui-pid" => take_value(args, &mut i, inline, flag)
                .and_then(|v| parse_u32(&v, flag).map(|p| opts.ui_pid = Some(p))),
            "--ui-name" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.ui_names.push(v))
            }
            "--ui-exit-timeout-ms" => take_value(args, &mut i, inline, flag)
                .and_then(|v| parse_ms(&v, flag).map(|d| opts.ui_exit_timeout = d)),
            "--health-timeout-ms" => take_value(args, &mut i, inline, flag)
                .and_then(|v| parse_ms(&v, flag).map(|d| opts.health_timeout = d)),
            "--ui-bin" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.ui_bin = Some(PathBuf::from(v)))
            }
            other => Err(UpdateError::usage(format!(
                "apply: unknown option {other:?}"
            ))),
        };
        if let Err(e) = r {
            return fail(&e, "apply");
        }
        i += 1;
    }
    install_ctrlc(&opts.cancel);
    match apply_update(&opts) {
        Ok(report) => {
            if json {
                println!("{}", serde_json::to_string(&report).unwrap_or_else(|_| "{}".into()));
            } else {
                println!(
                    "{} (current {}, previous {}, boot confirmed: {})",
                    report.status,
                    report.current.as_deref().unwrap_or("unknown"),
                    report.previous.as_deref().unwrap_or("none"),
                    report.boot_confirmed
                );
            }
            0
        }
        Err(e) => fail(&e, "apply"),
    }
}

fn cmd_rollback(args: &[String]) -> i32 {
    let mut opts = RollbackOptions::default();
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        let r: UpdateResult<()> = match flag {
            "--json" => reject_inline(flag, inline).map(|_| json = true),
            "--install-dir" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.install_dir = Some(PathBuf::from(v)))
            }
            "--data-dir" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.data_dir = Some(PathBuf::from(v)))
            }
            "--ui-pid" => take_value(args, &mut i, inline, flag)
                .and_then(|v| parse_u32(&v, flag).map(|p| opts.ui_pid = Some(p))),
            "--ui-name" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.ui_names.push(v))
            }
            other => Err(UpdateError::usage(format!(
                "rollback: unknown option {other:?}"
            ))),
        };
        if let Err(e) = r {
            return fail(&e, "rollback");
        }
        i += 1;
    }
    match rollback_update(&opts) {
        Ok(report) => {
            if json {
                println!("{}", serde_json::to_string(&report).unwrap_or_else(|_| "{}".into()));
            } else {
                println!(
                    "rolled back to {} (previous now {})",
                    report.current.as_deref().unwrap_or("unknown"),
                    report.previous.as_deref().unwrap_or("none")
                );
            }
            0
        }
        Err(e) => fail(&e, "rollback"),
    }
}

fn cmd_status(args: &[String]) -> i32 {
    let mut opts = StatusOptions::default();
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        let r: UpdateResult<()> = match flag {
            "--json" => reject_inline(flag, inline).map(|_| json = true),
            "--install-dir" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.install_dir = Some(PathBuf::from(v)))
            }
            "--data-dir" => {
                take_value(args, &mut i, inline, flag).map(|v| opts.data_dir = Some(PathBuf::from(v)))
            }
            other => Err(UpdateError::usage(format!(
                "status: unknown option {other:?}"
            ))),
        };
        if let Err(e) = r {
            return fail(&e, "status");
        }
        i += 1;
    }
    match status_update(&opts) {
        Ok(report) => {
            if json {
                println!("{}", serde_json::to_string(&report).unwrap_or_else(|_| "{}".into()));
            } else {
                println!(
                    "current: {} (payload {})",
                    report.current.as_deref().unwrap_or("unknown"),
                    present_word(report.current_payload_present)
                );
                println!(
                    "previous: {} (payload {})",
                    report.previous.as_deref().unwrap_or("none"),
                    present_word(report.previous_payload_present)
                );
                println!(
                    "pending: {}",
                    report
                        .pending
                        .as_ref()
                        .map(|p| format!("{} for {} (relaunch {})", p.version, p.target, p.relaunch))
                        .unwrap_or_else(|| "none".into())
                );
                println!(
                    "pending_boot: {}",
                    report
                        .pending_boot
                        .as_ref()
                        .map(|p| format!("{} awaiting boot-ok", p.version))
                        .unwrap_or_else(|| "none".into())
                );
                if report.staged.is_empty() {
                    println!("staged: none");
                } else {
                    for s in &report.staged {
                        println!(
                            "staged: {} {} ({})",
                            s.version,
                            s.target.as_deref().unwrap_or("?"),
                            if s.valid {
                                "valid".to_string()
                            } else {
                                format!("invalid: {}", s.problem.as_deref().unwrap_or("unknown"))
                            }
                        );
                    }
                }
                if let Some(m) = &report.boot_ok {
                    println!("boot_ok: {} at {}", m.version, m.at);
                } else if let Some(p) = &report.boot_ok_problem {
                    println!("boot_ok: unreadable ({p})");
                } else {
                    println!("boot_ok: none");
                }
                println!(
                    "last_rollback: {}",
                    report
                        .last_rollback
                        .as_ref()
                        .map(|r| format!(
                            "{} -> {} ({}) at {}",
                            r.from_version,
                            r.to_version.as_deref().unwrap_or("unknown"),
                            r.reason,
                            r.at
                        ))
                        .unwrap_or_else(|| "none".into())
                );
                if let Some(r) = &report.rollback_reason {
                    println!("rollback_reason: {r}");
                }
                if let Some(e) = &report.last_apply_error {
                    println!("last_apply_error: {e}");
                }
            }
            0
        }
        Err(e) => fail(&e, "status"),
    }
}

fn present_word(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "present",
        Some(false) => "absent",
        None => "unknown",
    }
}

fn cmd_keygen(args: &[String]) -> i32 {
    let mut out: Option<PathBuf> = None;
    let mut force = false;
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        let r: UpdateResult<()> = match flag {
            "--json" => reject_inline(flag, inline).map(|_| json = true),
            "--force" => reject_inline(flag, inline).map(|_| force = true),
            "--out-key" => {
                take_value(args, &mut i, inline, flag).map(|v| out = Some(PathBuf::from(v)))
            }
            other => Err(UpdateError::usage(format!(
                "keygen: unknown option {other:?}"
            ))),
        };
        if let Err(e) = r {
            return fail(&e, "keygen");
        }
        i += 1;
    }
    let Some(path) = out else {
        return fail(
            &UpdateError::usage("keygen requires --out-key FILE"),
            "keygen",
        );
    };
    match write_key_file(&path, force) {
        Ok((pub_hex, _key)) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "status": "created",
                        "key_file": path.display().to_string(),
                        "algorithm": "ed25519",
                        "public_key": pub_hex,
                    })
                );
            } else {
                println!("wrote key file {}", path.display());
                println!("public key: {pub_hex}");
            }
            0
        }
        Err(e) => fail(&e, "keygen"),
    }
}

fn cmd_sign(args: &[String]) -> i32 {
    let mut key: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut json = false;
    let mut positionals: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        if flag.starts_with("--") {
            let r: UpdateResult<()> = match flag {
                "--json" => reject_inline(flag, inline).map(|_| json = true),
                "--key" => {
                    take_value(args, &mut i, inline, flag).map(|v| key = Some(PathBuf::from(v)))
                }
                "--out" => {
                    take_value(args, &mut i, inline, flag).map(|v| out = Some(PathBuf::from(v)))
                }
                other => Err(UpdateError::usage(format!(
                    "sign: unknown option {other:?}"
                ))),
            };
            if let Err(e) = r {
                return fail(&e, "sign");
            }
        } else {
            positionals.push(args[i].clone());
        }
        i += 1;
    }
    if positionals.len() != 1 {
        return fail(
            &UpdateError::usage("sign requires exactly one FILE positional argument"),
            "sign",
        );
    }
    let Some(key_path) = key else {
        return fail(&UpdateError::usage("sign requires --key FILE"), "sign");
    };
    let input = Path::new(&positionals[0]);
    match sign_file(input, &key_path, out.as_deref()) {
        Ok((out_path, sig, pub_hex)) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "status": "signed",
                        "input": input.display().to_string(),
                        "output": out_path.display().to_string(),
                        "signature": sig,
                        "public_key": pub_hex,
                    })
                );
            } else {
                println!("wrote {}", out_path.display());
                println!("public key: {pub_hex}");
            }
            0
        }
        Err(e) => fail(&e, "sign"),
    }
}
