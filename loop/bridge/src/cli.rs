//! `scarpa-bridge` CLI: `run`, `once`, `--help`, `--version`.
//!
//! Exit codes: 0 clean stop, 1 typed error (`scarpa-bridge for <path>: <Code>: <reason>`),
//! 2 usage (`scarpa-bridge for usage: <reason>`).

use std::path::PathBuf;

use crate::bridge::{Bridge, BridgeConfig, ProviderChoice};
use crate::error::{codes, BridgeError, BridgeResult};
use crate::speech::{SpeechMode, TtsMode};
use crate::{TARGET, VERSION};

pub const HELP: &str = "\
scarpa-bridge — Scarpa desktop bridge (phone interface <-> relay <-> agent/speech)

USAGE:
  scarpa-bridge run  --plan PLAN.scarpa --agent ID --relay-url http://127.0.0.1:PORT
                     [--relay-token TOKEN] [--agents-dir DIR]... [--provider mock|openai]
                     [--mock-scenario FILE] [--speech mock|real] [--tts on|off|auto]
                     [--models-dir DIR] [--settings PATH] [--workspace DIR]
                     [--approver human:phone] [--max-intents N] [--poll-ms 100]
                     [--audit PATH] [--audit-transcripts] [--json-events] [--dry-run]
  scarpa-bridge once ...              single publish + poll/process cycle (tests)
  scarpa-bridge --help | --version

OPTIONS:
  --plan PATH          plan file (required; proposals are accepted against this plan)
  --agent ID           agent spec id from the registry (required)
  --relay-url URL      relay control API base URL, e.g. http://127.0.0.1:47653 (required)
  --relay-token TOKEN  relay session token (optional on loopback; sent as X-Scarpa-Token)
  --agents-dir DIR     extra agent spec directory (repeatable)
  --provider mock|openai  override the agent spec provider (default: spec provider)
  --mock-scenario FILE mock provider scenario JSON (requires the mock provider)
  --speech mock|real   speech mode (default mock; real uses transcribe.cpp + platform TTS)
  --tts on|off|auto    voice output (default auto: settings voice.enabled, or on in mock speech)
  --models-dir DIR     speech models directory (default: settings models_dir / SCARPA_MODEL_DIR /
                       platform speech models dir)
  --settings PATH      settings file (default: SCARPA_SETTINGS_PATH / platform config dir:
                       Windows %APPDATA%\\Scarpa, macOS ~/Library/Application Support/Scarpa,
                       Linux $XDG_CONFIG_HOME/scarpa or ~/.config/scarpa)
  --workspace DIR      workspace for .scarpa-agent and .scarpa-bridge (default: plan folder)
  --approver NAME      approver recorded for accepted/rejected proposals (default human:phone)
  --max-intents N      stop cleanly after N relay intents have been processed
  --poll-ms N          relay poll interval in milliseconds (default 100)
  --audit PATH         bridge audit JSONL (default <workspace>/.scarpa-bridge/audit.jsonl)
  --audit-transcripts  include prompt/reply/raw transcript text in the bridge audit (default off)
  --json-events        stream status events as JSON lines on stdout
  --dry-run            validate settings/plan/agent and print the initial state; no relay contact

EXIT CODES:
  0 clean stop; 1 typed failure (`scarpa-bridge for <path>: <Code>: <reason>`); 2 usage.
";

fn split_flag(arg: &str) -> (&str, Option<String>) {
    if arg.starts_with("--") {
        if let Some((f, v)) = arg.split_once('=') {
            return (f, Some(v.to_string()));
        }
    }
    (arg, None)
}

fn flag_value(
    args: &[String],
    i: &mut usize,
    inline: Option<String>,
    flag: &str,
) -> BridgeResult<String> {
    if let Some(v) = inline {
        if v.is_empty() {
            return Err(BridgeError::usage(format!(
                "{flag} requires a non-empty value"
            )));
        }
        return Ok(v);
    }
    if *i + 1 >= args.len() {
        return Err(BridgeError::usage(format!("{flag} requires a value")));
    }
    *i += 1;
    let v = args[*i].clone();
    if v.is_empty() {
        return Err(BridgeError::usage(format!(
            "{flag} requires a non-empty value"
        )));
    }
    Ok(v)
}

fn reject_inline(inline: Option<String>, flag: &str) -> BridgeResult<()> {
    if inline.is_some() {
        Err(BridgeError::usage(format!("{flag} takes no value")))
    } else {
        Ok(())
    }
}

fn parse_u64(value: &str, flag: &str) -> BridgeResult<u64> {
    value.parse::<u64>().map_err(|_| {
        BridgeError::usage(format!(
            "{flag} expects a non-negative integer, got {value:?}"
        ))
    })
}

/// Parse `run`/`once` arguments into a [`BridgeConfig`].
pub fn parse_args(args: &[String], once: bool) -> BridgeResult<BridgeConfig> {
    let mut plan: Option<PathBuf> = None;
    let mut agent_id: Option<String> = None;
    let mut relay_url: Option<String> = None;
    let mut relay_token: Option<String> = None;
    let mut agents_dirs: Vec<PathBuf> = Vec::new();
    let mut provider: Option<ProviderChoice> = None;
    let mut mock_scenario: Option<PathBuf> = None;
    let mut speech_mode = SpeechMode::Mock;
    let mut tts_mode = TtsMode::Auto;
    let mut models_dir: Option<PathBuf> = None;
    let mut settings_path: Option<PathBuf> = None;
    let mut workspace: Option<PathBuf> = None;
    let mut approver = "human:phone".to_string();
    let mut max_intents: Option<u64> = None;
    let mut poll_ms = 100u64;
    let mut json_events = false;
    let mut dry_run = false;
    let mut audit_path: Option<PathBuf> = None;
    let mut audit_transcripts = false;

    let mut i = 0usize;
    while i < args.len() {
        let raw = &args[i];
        if raw == "--help" || raw == "-h" {
            return Err(BridgeError::usage("__help__"));
        }
        let (flag, inline) = split_flag(raw);
        match flag {
            "--plan" => {
                plan = Some(PathBuf::from(flag_value(args, &mut i, inline, "--plan")?));
            }
            "--agent" => {
                agent_id = Some(flag_value(args, &mut i, inline, "--agent")?);
            }
            "--relay-url" => {
                relay_url = Some(flag_value(args, &mut i, inline, "--relay-url")?);
            }
            "--relay-token" => {
                relay_token = Some(flag_value(args, &mut i, inline, "--relay-token")?);
            }
            "--agents-dir" => {
                agents_dirs.push(PathBuf::from(flag_value(
                    args,
                    &mut i,
                    inline,
                    "--agents-dir",
                )?));
            }
            "--provider" => {
                let v = flag_value(args, &mut i, inline, "--provider")?;
                provider = Some(ProviderChoice::parse(&v).ok_or_else(|| {
                    BridgeError::usage(format!(
                        "--provider expects mock or openai, got {v:?}"
                    ))
                })?);
            }
            "--mock-scenario" => {
                mock_scenario = Some(PathBuf::from(flag_value(
                    args,
                    &mut i,
                    inline,
                    "--mock-scenario",
                )?));
            }
            "--speech" => {
                let v = flag_value(args, &mut i, inline, "--speech")?;
                speech_mode = SpeechMode::parse(&v).ok_or_else(|| {
                    BridgeError::usage(format!("--speech expects mock or real, got {v:?}"))
                })?;
            }
            "--tts" => {
                let v = flag_value(args, &mut i, inline, "--tts")?;
                tts_mode = TtsMode::parse(&v).ok_or_else(|| {
                    BridgeError::usage(format!("--tts expects on, off or auto, got {v:?}"))
                })?;
            }
            "--models-dir" => {
                models_dir = Some(PathBuf::from(flag_value(
                    args,
                    &mut i,
                    inline,
                    "--models-dir",
                )?));
            }
            "--settings" => {
                settings_path = Some(PathBuf::from(flag_value(
                    args,
                    &mut i,
                    inline,
                    "--settings",
                )?));
            }
            "--workspace" => {
                workspace = Some(PathBuf::from(flag_value(
                    args,
                    &mut i,
                    inline,
                    "--workspace",
                )?));
            }
            "--approver" => {
                approver = flag_value(args, &mut i, inline, "--approver")?;
            }
            "--max-intents" => {
                let v = flag_value(args, &mut i, inline, "--max-intents")?;
                max_intents = Some(parse_u64(&v, "--max-intents")?);
            }
            "--poll-ms" => {
                let v = flag_value(args, &mut i, inline, "--poll-ms")?;
                let n = parse_u64(&v, "--poll-ms")?;
                if !(1..=60_000).contains(&n) {
                    return Err(BridgeError::usage(format!(
                        "--poll-ms must be 1..=60000, got {n}"
                    )));
                }
                poll_ms = n;
            }
            "--audit" => {
                audit_path = Some(PathBuf::from(flag_value(args, &mut i, inline, "--audit")?));
            }
            "--audit-transcripts" => {
                reject_inline(inline, "--audit-transcripts")?;
                audit_transcripts = true;
            }
            "--json-events" => {
                reject_inline(inline, "--json-events")?;
                json_events = true;
            }
            "--dry-run" => {
                reject_inline(inline, "--dry-run")?;
                dry_run = true;
            }
            other => {
                if other.starts_with('-') {
                    return Err(BridgeError::usage(format!("unknown option '{other}'")));
                }
                return Err(BridgeError::usage(format!(
                    "unexpected argument '{raw}'"
                )));
            }
        }
        i += 1;
    }

    let plan = plan.ok_or_else(|| BridgeError::usage("--plan is required"))?;
    let agent_id = agent_id.ok_or_else(|| BridgeError::usage("--agent is required"))?;
    let relay_url = relay_url.ok_or_else(|| BridgeError::usage("--relay-url is required"))?;
    crate::relay::RelayClient::new(&relay_url, relay_token.as_deref())
        .map_err(|e| BridgeError::usage(e.message()))?;
    if mock_scenario.is_some() && provider == Some(ProviderChoice::OpenAi) {
        return Err(BridgeError::usage(
            "--mock-scenario can only be used with the mock provider",
        ));
    }
    Ok(BridgeConfig {
        plan,
        agent_id,
        relay_url,
        relay_token,
        agents_dirs,
        provider,
        mock_scenario,
        speech_mode,
        tts_mode,
        models_dir,
        settings_path,
        workspace,
        approver,
        max_intents,
        poll_ms,
        json_events,
        dry_run,
        audit_path,
        audit_transcripts,
        once,
    })
}

fn report_err(default_subject: &str, err: &BridgeError) -> i32 {
    if err.code == codes::USAGE {
        eprintln!("scarpa-bridge for usage: {}", err.message);
        2
    } else {
        let subject = err.subject_or(default_subject);
        eprintln!("scarpa-bridge for {subject}: {err}");
        1
    }
}

/// Entry point used by the binary (returns the process exit code).
pub fn run_cli(args: &[String]) -> i32 {
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        eprintln!("scarpa-bridge for usage: missing command (try `scarpa-bridge --help`)");
        return 2;
    };
    let rest = &args[1..];
    match cmd {
        "help" | "--help" | "-h" => {
            println!("{HELP}");
            0
        }
        "version" | "--version" | "-V" => {
            println!("scarpa-bridge {VERSION} ({TARGET})");
            0
        }
        "run" | "once" => {
            let once = cmd == "once";
            if rest.iter().any(|a| a == "--help" || a == "-h") {
                println!("{HELP}");
                return 0;
            }
            let cfg = match parse_args(rest, once) {
                Ok(c) => c,
                Err(e) => {
                    if e.code == codes::USAGE && e.message == "__help__" {
                        println!("{HELP}");
                        return 0;
                    }
                    return report_err("usage", &e);
                }
            };
            let default_subject = cfg.relay_url.clone();
            let mut bridge = match Bridge::new(cfg) {
                Ok(b) => b,
                Err(e) => return report_err(&default_subject, &e),
            };
            if bridge.config().dry_run {
                match serde_json::to_string_pretty(&bridge.dry_run_summary()) {
                    Ok(text) => println!("{text}"),
                    Err(e) => {
                        eprintln!("scarpa-bridge: cannot encode dry-run summary: {e}");
                        return 1;
                    }
                }
                return 0;
            }
            let result = if once {
                bridge.once()
            } else {
                bridge.run()
            };
            match result {
                Ok(()) => 0,
                Err(e) => report_err(&default_subject, &e),
            }
        }
        other => {
            eprintln!(
                "scarpa-bridge for usage: unknown command '{other}' (try `scarpa-bridge --help`)"
            );
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_required_and_defaults() {
        let cfg = parse_args(
            &strs(&[
                "--plan",
                "p.scarpa",
                "--agent",
                "drafter",
                "--relay-url",
                "http://127.0.0.1:1",
            ]),
            false,
        )
        .unwrap();
        assert_eq!(cfg.agent_id, "drafter");
        assert_eq!(cfg.speech_mode, SpeechMode::Mock);
        assert_eq!(cfg.tts_mode, TtsMode::Auto);
        assert_eq!(cfg.approver, "human:phone");
        assert_eq!(cfg.poll_ms, 100);
        assert!(!cfg.once);
        let cfg2 = parse_args(
            &strs(&[
                "--plan=p.scarpa",
                "--agent=drafter",
                "--relay-url=http://127.0.0.1:1",
                "--tts=off",
                "--speech=real",
                "--max-intents=2",
                "--json-events",
            ]),
            true,
        )
        .unwrap();
        assert_eq!(cfg2.tts_mode, TtsMode::Off);
        assert_eq!(cfg2.speech_mode, SpeechMode::Real);
        assert_eq!(cfg2.max_intents, Some(2));
        assert!(cfg2.json_events);
        assert!(cfg2.once);
    }

    #[test]
    fn usage_errors_are_typed() {
        let e = parse_args(&strs(&[]), false).unwrap_err();
        assert_eq!(e.code, codes::USAGE);
        let e = parse_args(&strs(&["--plan", "p", "--agent", "a"]), false).unwrap_err();
        assert_eq!(e.code, codes::USAGE);
        assert!(e.message.contains("--relay-url"));
        let e = parse_args(
            &strs(&[
                "--plan",
                "p",
                "--agent",
                "a",
                "--relay-url",
                "http://x",
                "--tts",
                "loud",
            ]),
            false,
        )
        .unwrap_err();
        assert_eq!(e.code, codes::USAGE);
        assert!(e.message.contains("--tts"));
        let e = parse_args(
            &strs(&[
                "--plan",
                "p",
                "--agent",
                "a",
                "--relay-url",
                "http://x",
                "--provider",
                "openai",
                "--mock-scenario",
                "s.json",
            ]),
            false,
        )
        .unwrap_err();
        assert_eq!(e.code, codes::USAGE);
    }
}
