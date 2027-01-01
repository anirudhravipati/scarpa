//! `scarpa-speech` command line interface.
//!
//! Exit codes: 0 success; 1 typed failure (`scarpa-speech for <path>: <reason>` on stderr);
//! 2 usage error (`scarpa-speech for usage: <reason>`).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use scarpa_speech::cleanup::{cleanup, CleanupOptions, CleanupStyle};
use scarpa_speech::models::download::download_entry_with_options;
use scarpa_speech::models::{
    cancel_download, disk_usage, list_installed, models_dir_from_env, remove_installed,
    resolve_model, set_active, CancelToken, DownloadOptions, DownloadPhase, InstalledManifest,
    ModelCatalog, ModelEntry, DEFAULT_IDLE_TIMEOUT, DEFAULT_POLL_INTERVAL,
    DEFAULT_RESPONSE_TIMEOUT,
};
use scarpa_speech::transcribe::{
    TranscribeCppAsr, TRANSCRIBE_BIN_ENV, TRANSCRIBE_MODEL_ENV, TRANSCRIBE_TIMEOUT_ENV,
    TRANSCRIBE_VOCABULARY_ENV,
};
use scarpa_speech::whisper::{WhisperAsr, WHISPER_MODEL_ENV, WHISPER_TIMEOUT_ENV};
use scarpa_speech::{
    check_reply_pcm, prepare_pcm16_16k, synthesize_reply, wav, AsrLanguage, AsrProvider, MockAsr,
    MockTts, SpeechError, SystemTts, TtsPrepOptions, TtsProvider, WindowsTts,
    DEFAULT_TTS_CHUNK_SAMPLES, DEFAULT_TTS_TIMEOUT_MS, MAX_PTT_SECONDS, MAX_REPLY_AUDIO_BYTES,
    MAX_SCV1_PAYLOAD_BYTES, MAX_TTS_CHUNK_BYTES, TARGET_SAMPLE_RATE, TARGET_TRIPLE, VERSION,
};
use scarpa_speech::transcribe::DEFAULT_TRANSCRIBE_TIMEOUT_MS;
use scarpa_speech::whisper::DEFAULT_WHISPER_TIMEOUT_MS;

const HELP: &str = "\
scarpa-speech — local speech-to-text and text-to-speech for the Scarpa phone interface
(local-first, no cloud; no models bundled)

USAGE:
  scarpa-speech tts --text \"TEXT\" --out FILE [--pcm] [--provider windows|system|mock] [--voice SELECTOR]
                   [--raw-text]
  scarpa-speech asr --file in.wav [--model PATH] [--language auto|en|zh]
                   [--provider auto|transcribe|whisper|mock] [--timeout-ms N]
  scarpa-speech cleanup --text \"TEXT\" [--style polished|casual|notes|verbatim]
                        [--language LANG] [--format-numbers] [--resolve-self-corrections]
                        [--collapse-restarts] [--json] [--show-raw]
  scarpa-speech models list [--json] [--models-dir DIR]
  scarpa-speech models status [--json] [--models-dir DIR]
  scarpa-speech models download <id> [--json-progress] [--idle-timeout-ms N] [--models-dir DIR]
  scarpa-speech models cancel <id> [--models-dir DIR]
  scarpa-speech models remove <id> [--models-dir DIR]
  scarpa-speech models set-active <id> [--models-dir DIR]
  scarpa-speech info [--json]
  scarpa-speech --version
  scarpa-speech --help

TTS OPTIONS:
  --text TEXT        text to synthesise (required, non-empty)
  --out FILE         output file (required)
  --pcm              write raw PCM16 little-endian to --out instead of a WAV container
  --provider NAME    native (OS default; see below), windows (SAPI/OneCore), system
                     (macOS say / Linux espeak-ng), or mock (tests/dev). On Windows the
                     default is windows; on macOS/Linux the default is system (espeak-ng
                     must be installed on Linux). All providers output PCM16 16 kHz mono.
  --voice SELECTOR   native voice id, display name, or unique display-name substring
                     (default: provider default voice; see `scarpa-speech info`)
  --raw-text         skip TTS text preparation. By default reply text is prepared first:
                     markdown/code is stripped, units/abbreviations expanded, and long text
                     is split into sentence chunks (prepare_tts_text / synthesize_reply);
                     with --raw-text --text is sent to the provider as-is.

ASR OPTIONS:
  --file FILE        input WAV (16-bit PCM, 8-192 kHz, 1-8 channels; resampled to 16 kHz
                     mono; capped at 60 s before resampling)
  --model PATH       model file; default: $SCARPA_TRANSCRIBE_MODEL (transcribe provider) or
                     $SCARPA_WHISPER_MODEL (whisper provider)
  --language LANG    auto (default), en or zh
  --provider NAME    auto (default), transcribe, whisper or mock
                     auto: transcribe.cpp when SCARPA_TRANSCRIBE_BIN and
                     SCARPA_TRANSCRIBE_MODEL are set, else whisper.cpp when --model or
                     SCARPA_WHISPER_MODEL is set, else a typed error.
  --timeout-ms N     wall-clock timeout per recognition call in milliseconds (default
                     120000; timeout kills/aborts and returns a typed timeout error; Ctrl+C
                     cancels). Env: SCARPA_TRANSCRIBE_TIMEOUT_MS / SCARPA_WHISPER_TIMEOUT_MS.

                    transcribe.cpp (preferred; MIT, GGUF models from the catalog):
                      SCARPA_TRANSCRIBE_BIN       path to transcribe-cli (build transcribe.cpp)
                      SCARPA_TRANSCRIBE_MODEL     path to a .gguf model
                      SCARPA_TRANSCRIBE_VOCABULARY optional comma-separated custom terms
                    whisper.cpp (fallback; requires `--features whisper` at build time):
                      SCARPA_WHISPER_MODEL        path to a whisper.cpp GGML model
                    stdout is the transcript text only (raw transcript; run `cleanup` or use
                    the cleanup library to clean it).

CLEANUP OPTIONS (deterministic, no LLM; raw transcript always kept alongside):
  --text TEXT        transcript to clean (required)
  --style STYLE      polished (default), casual, notes, verbatim
  --language LANG    language hint (default en; filler list and sentence repair: en only)
  --format-numbers   opt-in: safe English clock times only (\"three p.m.\" -> \"3 p.m.\");
                     dimension-like numbers are never rewritten
  --resolve-self-corrections  opt-in: \"three p.m., actually four\" -> \"Four.\"
  --collapse-restarts         opt-in: \"the the\" -> \"the\"
  --json             print the CleanupResult JSON (raw, cleaned, counters, rules)
  --show-raw         plain mode: print `raw: ...` and `cleaned: ...` lines

MODELS (catalog + downloads; models are never bundled and never fetched silently):
  list [--json]                catalog with installed/active/size/languages/licence
  status [--json]              installed models, active model, disk usage, in-progress files
  download <id> [--json-progress] [--idle-timeout-ms N]
                               stream to <file>.part, verify sha256 (or pinned ETag + size,
                               re-downloading for ETag-only entries), atomic rename, record in
                               installed.json (does NOT auto-activate; run set-active after
                               downloading). Ctrl+C or `models cancel <id>` cancels and removes
                               partial files; a stalled body (no bytes for --idle-timeout-ms,
                               default 30000) fails typed and removes the .part; cancel is
                               noticed within ~200 ms even while a body read is stalled.
  cancel <id>                  write a cancel marker for a running download
  remove <id>                  remove an installed model file and its manifest entry
  set-active <id>              select an installed model as active
  --models-dir DIR             models directory (default: SCARPA_MODEL_DIR, else
                               %LOCALAPPDATA%\\Scarpa\\models on Windows,
                               ~/Library/Application Support/Scarpa/models on macOS,
                               $XDG_DATA_HOME/scarpa/models or ~/.local/share/scarpa/models
                               on Linux; prints the path)
  --json outputs are compact JSON; --json-progress prints one JSON event per line.

INFO:
  info [--json]                providers, native voices/default voice, ASR engine + model
                               status, models directory/installed/active/disk, caps

EXIT CODES:
  0  success
  1  typed failure: stderr `scarpa-speech for <path>: <reason>`
  2  usage error:    stderr `scarpa-speech for usage: <reason>`

HONEST LIMITS:
  ASR is turn-based (no streaming in this crate). transcribe.cpp runs as a subprocess on a
  transient, uniquely named private temp WAV removed when the call returns or is killed
  (a hard process crash can leave one random-named .wav in the OS temp directory). Whisper
  needs --features whisper; on timeout/cancel whisper returns typed promptly but the C call
  finishes in a detached worker. TTS is OS voices only: WindowsTts uses WinRT SAPI/OneCore;
  SystemTts uses macOS `say` or Linux `espeak-ng` (typed error naming the binary if
  missing) on a transient, private temp WAV removed on every path; synthesis waits are
  bounded by a 30 s timeout and cancel kills the engine child (IAsyncInfo::Cancel on
  Windows). No cloud provider. Audio and transcripts are not persisted unless you pass
  --out (TTS).
";

fn usage_fail(reason: &str) -> i32 {
    eprintln!("scarpa-speech for usage: {reason}");
    2
}

fn fail(err: &SpeechError, default_context: &str) -> i32 {
    eprintln!("{}", err.cli_line(default_context));
    err.exit_code()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run(&args);
    std::process::exit(code);
}

fn wants_help(args: &[String]) -> bool {
    args.iter().any(|a| a == "--help" || a == "-h")
}

fn run(args: &[String]) -> i32 {
    if args.is_empty() {
        return usage_fail("missing command (expected tts, asr, cleanup, models, info or --help)");
    }
    match args[0].as_str() {
        "--version" | "-V" => {
            println!("scarpa-speech {VERSION} ({TARGET_TRIPLE})");
            0
        }
        "--help" | "-h" | "help" => {
            print!("{HELP}");
            0
        }
        "tts" => {
            if wants_help(&args[1..]) {
                print!("{HELP}");
                return 0;
            }
            cmd_tts(&args[1..])
        }
        "asr" => {
            if wants_help(&args[1..]) {
                print!("{HELP}");
                return 0;
            }
            cmd_asr(&args[1..])
        }
        "cleanup" => {
            if wants_help(&args[1..]) {
                print!("{HELP}");
                return 0;
            }
            cmd_cleanup(&args[1..])
        }
        "info" => {
            if wants_help(&args[1..]) {
                print!("{HELP}");
                return 0;
            }
            cmd_info(&args[1..])
        }
        "models" => {
            if args.len() < 2 {
                return usage_fail(
                    "missing models subcommand (expected list, status, download, cancel, remove or set-active)",
                );
            }
            if args[1] == "--help" || args[1] == "-h" || args[1] == "help" {
                print!("{HELP}");
                return 0;
            }
            if wants_help(&args[2..]) {
                print!("{HELP}");
                return 0;
            }
            cmd_models(&args[1], &args[2..])
        }
        other => usage_fail(&format!(
            "unknown command {other:?} (expected tts, asr, cleanup, models, info or --help)"
        )),
    }
}

// ---------------------------------------------------------------------------
// Argument parsing
// ---------------------------------------------------------------------------

struct Parsed {
    values: HashMap<String, String>,
    flags: HashSet<String>,
    positional: Vec<String>,
}

impl Parsed {
    fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(|s| s.as_str())
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }
}

fn parse_args(
    args: &[String],
    value_opts: &[&str],
    bool_opts: &[&str],
    command: &str,
) -> Result<Parsed, SpeechError> {
    let mut parsed = Parsed {
        values: HashMap::new(),
        flags: HashSet::new(),
        positional: Vec::new(),
    };
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            parsed.positional.extend(args[i + 1..].iter().cloned());
            break;
        }
        if let Some(rest) = arg.strip_prefix("--") {
            let (name, inline_value) = match rest.split_once('=') {
                Some((n, v)) => (format!("--{n}"), Some(v.to_string())),
                None => (arg.clone(), None),
            };
            if value_opts.contains(&name.as_str()) {
                let value = match inline_value {
                    Some(v) => v,
                    None => {
                        i += 1;
                        if i >= args.len() {
                            return Err(SpeechError::usage(format!(
                                "{command}: option {name} needs a value"
                            )));
                        }
                        args[i].clone()
                    }
                };
                parsed.values.insert(name, value);
            } else if bool_opts.contains(&name.as_str()) {
                if inline_value.is_some() {
                    return Err(SpeechError::usage(format!(
                        "{command}: option {name} takes no value"
                    )));
                }
                parsed.flags.insert(name);
            } else {
                return Err(SpeechError::usage(format!(
                    "{command}: unknown option {name:?} (use --help)"
                )));
            }
        } else if arg.starts_with('-') && arg.len() > 1 {
            return Err(SpeechError::usage(format!(
                "{command}: unknown option {arg:?} (use --help)"
            )));
        } else {
            parsed.positional.push(arg.clone());
        }
        i += 1;
    }
    Ok(parsed)
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

// ---------------------------------------------------------------------------
// tts
// ---------------------------------------------------------------------------

fn cmd_tts(args: &[String]) -> i32 {
    let parsed = match parse_args(
        args,
        &["--text", "--out", "--provider", "--voice"],
        &["--pcm", "--raw-text"],
        "tts",
    ) {
        Ok(p) => p,
        Err(e) => return fail(&e, "tts"),
    };
    if !parsed.positional.is_empty() {
        return usage_fail(&format!(
            "tts: unexpected argument {:?}",
            parsed.positional[0]
        ));
    }
    let Some(text) = parsed.value("--text") else {
        return usage_fail("tts requires --text and --out");
    };
    let Some(out) = parsed.value("--out") else {
        return usage_fail("tts requires --text and --out");
    };
    let provider_name = match parsed.value("--provider") {
        None | Some("native") => default_tts_provider_name().to_string(),
        Some(other) => other.to_string(),
    };
    let voice = parsed.value("--voice");
    if voice.is_some() && provider_name == "mock" {
        return usage_fail("tts: --voice applies to the native provider (windows/system), not mock");
    }
    let raw_pcm = parsed.flag("--pcm");
    let raw_text = parsed.flag("--raw-text");

    let (provider, provider_label): (Box<dyn TtsProvider>, String) = match provider_name.as_str() {
        "windows" => {
            let provider = match voice {
                Some(selector) => WindowsTts::with_voice(selector),
                None => WindowsTts::new(),
            };
            let provider = match provider {
                Ok(p) => p,
                Err(e) => return fail(&e, "tts"),
            };
            let label = match provider.voice() {
                Some(v) => format!("windows ({})", v.label()),
                None => "windows".to_string(),
            };
            (Box::new(provider), label)
        }
        "system" => {
            let provider = match voice {
                Some(selector) => SystemTts::with_voice(selector),
                None => SystemTts::new(),
            };
            let provider = match provider {
                Ok(p) => p,
                Err(e) => return fail(&e, "tts"),
            };
            let label = match provider.voice() {
                Some(v) => format!("system ({})", v.label()),
                None => "system".to_string(),
            };
            (Box::new(provider), label)
        }
        "mock" => (Box::new(MockTts::new()), "mock".to_string()),
        other => {
            return usage_fail(&format!(
                "tts: unknown provider {other:?} (expected windows, system or mock)"
            ))
        }
    };

    // Shipped synthesis path: prepare reply text (markdown/units/chunking) and synthesise
    // each prepared chunk, unless --raw-text asks to send --text as-is.
    let start = Instant::now();
    let (audio, prep_note) = if raw_text {
        match provider.synthesize(text) {
            Ok(a) => (a, None),
            Err(e) => return fail(&e, "tts"),
        }
    } else {
        match synthesize_reply(provider.as_ref(), text, &TtsPrepOptions::default()) {
            Ok(reply) => {
                let note = format!(
                    "prepared: {} chunk(s), {} chars",
                    reply.prepared.chunks.len(),
                    reply.prepared.spoken.chars().count()
                );
                (reply.audio, Some(note))
            }
            Err(e) => return fail(&e, "tts"),
        }
    };
    let elapsed = start.elapsed();
    let out_path = Path::new(out);
    if let Err(e) = write_tts_output(out_path, &audio, raw_pcm) {
        return fail(&e, "tts");
    }
    print_tts_summary(
        out_path,
        &audio,
        raw_pcm,
        &provider_label,
        elapsed,
        prep_note.as_deref(),
    );
    0
}

/// The native TTS provider for this platform: WindowsTts on Windows, SystemTts elsewhere.
fn default_tts_provider_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else {
        "system"
    }
}

fn write_tts_output(path: &Path, audio: &scarpa_speech::AudioPcm, raw_pcm: bool) -> Result<(), SpeechError> {
    check_reply_pcm(audio)?;
    if raw_pcm {
        let mut bytes = Vec::with_capacity(audio.data_bytes());
        for s in &audio.pcm16 {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        fs::write(path, bytes).map_err(|e| SpeechError::io(path, &e))
    } else {
        let bytes = wav::encode_wav(audio)?;
        fs::write(path, bytes).map_err(|e| SpeechError::io(path, &e))
    }
}

fn print_tts_summary(
    path: &Path,
    audio: &scarpa_speech::AudioPcm,
    raw_pcm: bool,
    provider: &str,
    elapsed: Duration,
    prep_note: Option<&str>,
) {
    let container = if raw_pcm { "raw PCM16 LE" } else { "WAV" };
    let seconds = audio.pcm16.len() as f64 / audio.sample_rate as f64;
    let bytes = if raw_pcm {
        audio.data_bytes()
    } else {
        wav::encode_wav(audio).map(|b| b.len()).unwrap_or(0)
    };
    let prep = match prep_note {
        Some(note) => format!("; {note}"),
        None => "; raw text".to_string(),
    };
    println!(
        "wrote {}: pcm16 {} Hz mono, {} samples ({:.2} s), {} bytes, {}; provider {}; synthesis {} ms{}",
        path.display(),
        audio.sample_rate,
        audio.pcm16.len(),
        seconds,
        bytes,
        container,
        provider,
        elapsed.as_millis(),
        prep
    );
}

// ---------------------------------------------------------------------------
// asr
// ---------------------------------------------------------------------------

fn cmd_asr(args: &[String]) -> i32 {
    let parsed = match parse_args(
        args,
        &["--file", "--model", "--language", "--provider", "--timeout-ms"],
        &[],
        "asr",
    ) {
        Ok(p) => p,
        Err(e) => return fail(&e, "asr"),
    };
    if !parsed.positional.is_empty() {
        return usage_fail(&format!(
            "asr: unexpected argument {:?}",
            parsed.positional[0]
        ));
    }
    let Some(file) = parsed.value("--file") else {
        return usage_fail("asr requires --file");
    };
    let language = match AsrLanguage::parse(parsed.value("--language").unwrap_or("auto")) {
        Ok(l) => l,
        Err(e) => return usage_fail(&format!("asr: {}", e.reason())),
    };
    let timeout_ms = match parsed.value("--timeout-ms") {
        Some(raw) => match raw.parse::<u64>() {
            Ok(ms) if ms > 0 => Some(ms),
            _ => {
                return usage_fail(&format!(
                    "asr: --timeout-ms must be a positive integer number of milliseconds (got {raw:?})"
                ))
            }
        },
        None => None,
    };
    let provider_name = parsed.value("--provider").unwrap_or("auto");
    let model = parsed.value("--model");

    // Ctrl+C cancels a running recognition: transcribe.cpp kills/reaps its child, whisper
    // returns typed cancellation promptly (its worker finishes in the background).
    let cancel = CancelToken::new();
    let handler_token = cancel.clone();
    let _ = ctrlc::set_handler(move || {
        handler_token.cancel();
    });
    let provider: Box<dyn AsrProvider> =
        match build_asr_provider(provider_name, model, language, timeout_ms, cancel) {
            Ok(p) => p,
            Err(e) => return fail(&e, "asr"),
        };
    let path = Path::new(file);
    let audio = match wav::read_wav(path) {
        Ok(a) => a,
        Err(e) => return fail(&e, file),
    };
    let pcm = match prepare_pcm16_16k(&audio, None) {
        Ok(p) => p,
        Err(e) => return fail(&e, file),
    };
    match provider.transcribe(&pcm) {
        Ok(transcript) => {
            println!("{}", transcript.text);
            0
        }
        Err(e) => fail(&e, file),
    }
}

fn build_asr_provider(
    provider_name: &str,
    model: Option<&str>,
    language: AsrLanguage,
    timeout_ms: Option<u64>,
    cancel: CancelToken,
) -> Result<Box<dyn AsrProvider>, SpeechError> {
    match provider_name {
        "auto" => {
            if TranscribeCppAsr::env_configured() {
                Ok(Box::new(build_transcribe(model, language, timeout_ms, cancel)?))
            } else if model.is_some() || non_empty_env(WHISPER_MODEL_ENV).is_some() {
                Ok(Box::new(build_whisper(model, language, timeout_ms, cancel)?))
            } else {
                Err(SpeechError::Config(format!(
                    "no ASR engine configured: set {TRANSCRIBE_BIN_ENV} and {TRANSCRIBE_MODEL_ENV} (transcribe.cpp, preferred) or {WHISPER_MODEL_ENV} (whisper.cpp), pass --model with --provider whisper, or use --provider mock"
                )))
            }
        }
        "transcribe" => Ok(Box::new(build_transcribe(model, language, timeout_ms, cancel)?)),
        "whisper" => Ok(Box::new(build_whisper(model, language, timeout_ms, cancel)?)),
        "mock" => {
            let _ = (model, language, timeout_ms, cancel);
            Ok(Box::new(MockAsr::new()))
        }
        other => Err(SpeechError::Usage(format!(
            "asr: unknown provider {other:?} (expected auto, transcribe, whisper or mock)"
        ))),
    }
}

fn build_transcribe(
    model: Option<&str>,
    language: AsrLanguage,
    timeout_ms: Option<u64>,
    cancel: CancelToken,
) -> Result<TranscribeCppAsr, SpeechError> {
    let bin = non_empty_env(TRANSCRIBE_BIN_ENV).ok_or_else(|| {
        SpeechError::Config(format!(
            "{TRANSCRIBE_BIN_ENV} is not set (path to transcribe-cli built from transcribe.cpp)"
        ))
    })?;
    let model = match model {
        Some(m) => m.to_string(),
        None => non_empty_env(TRANSCRIBE_MODEL_ENV).ok_or_else(|| {
            SpeechError::Config(format!(
                "{TRANSCRIBE_MODEL_ENV} is not set (path to a .gguf model; see `scarpa-speech models list`)"
            ))
        })?,
    };
    let env_timeout = match non_empty_env(TRANSCRIBE_TIMEOUT_ENV) {
        Some(raw) => Some(parse_timeout_env(TRANSCRIBE_TIMEOUT_ENV, &raw)?),
        None => None,
    };
    let mut provider = TranscribeCppAsr::new(bin, model, language)?;
    if let Some(vocab) = non_empty_env(TRANSCRIBE_VOCABULARY_ENV) {
        provider = provider.with_vocabulary(vocab.split(',').map(|s| s.trim().to_string()));
    }
    provider = provider.with_cancel_token(cancel);
    if let Some(ms) = timeout_ms.or(env_timeout) {
        provider = provider.with_timeout_ms(ms);
    }
    Ok(provider)
}

fn parse_timeout_env(name: &str, raw: &str) -> Result<u64, SpeechError> {
    match raw.parse::<u64>() {
        Ok(ms) if ms > 0 => Ok(ms),
        _ => Err(SpeechError::Config(format!(
            "{name} must be a positive integer number of milliseconds (got {raw:?})"
        ))),
    }
}

fn build_whisper(
    model: Option<&str>,
    language: AsrLanguage,
    timeout_ms: Option<u64>,
    cancel: CancelToken,
) -> Result<WhisperAsr, SpeechError> {
    let env_timeout = match non_empty_env(WHISPER_TIMEOUT_ENV) {
        Some(raw) => Some(parse_timeout_env(WHISPER_TIMEOUT_ENV, &raw)?),
        None => None,
    };
    let mut provider = match model {
        Some(path) => WhisperAsr::from_model_path(path, language)?,
        None => WhisperAsr::from_env(language)?,
    };
    provider = provider.with_cancel_token(cancel);
    if let Some(ms) = timeout_ms.or(env_timeout) {
        provider = provider.with_timeout_ms(ms);
    }
    Ok(provider)
}

// ---------------------------------------------------------------------------
// cleanup
// ---------------------------------------------------------------------------

fn cmd_cleanup(args: &[String]) -> i32 {
    let parsed = match parse_args(
        args,
        &["--text", "--style", "--language"],
        &[
            "--format-numbers",
            "--resolve-self-corrections",
            "--collapse-restarts",
            "--json",
            "--show-raw",
        ],
        "cleanup",
    ) {
        Ok(p) => p,
        Err(e) => return fail(&e, "cleanup"),
    };
    if !parsed.positional.is_empty() {
        return usage_fail(&format!(
            "cleanup: unexpected argument {:?}",
            parsed.positional[0]
        ));
    }
    let Some(text) = parsed.value("--text") else {
        return usage_fail("cleanup requires --text");
    };
    let style = match CleanupStyle::parse(parsed.value("--style").unwrap_or("polished")) {
        Ok(s) => s,
        Err(e) => return usage_fail(&format!("cleanup: {}", e.reason())),
    };
    let options = CleanupOptions {
        style,
        language: Some(parsed.value("--language").unwrap_or("en").to_string()),
        format_numbers: parsed.flag("--format-numbers"),
        resolve_self_corrections: parsed.flag("--resolve-self-corrections"),
        collapse_restarts: parsed.flag("--collapse-restarts"),
    };
    let result = cleanup(text, &options);
    if parsed.flag("--json") {
        match serde_json::to_string_pretty(&result) {
            Ok(json) => println!("{json}"),
            Err(e) => return fail(&SpeechError::Config(format!("cannot serialize result: {e}")), "cleanup"),
        }
    } else if parsed.flag("--show-raw") {
        println!("raw: {}", result.raw);
        println!("cleaned: {}", result.cleaned);
    } else {
        println!("{}", result.cleaned);
    }
    0
}

// ---------------------------------------------------------------------------
// info
// ---------------------------------------------------------------------------

fn cmd_info(args: &[String]) -> i32 {
    let parsed = match parse_args(args, &[], &["--json"], "info") {
        Ok(p) => p,
        Err(e) => return fail(&e, "info"),
    };
    if !parsed.positional.is_empty() {
        return usage_fail(&format!(
            "info: unexpected argument {:?}",
            parsed.positional[0]
        ));
    }
    let bin = non_empty_env(TRANSCRIBE_BIN_ENV);
    let tr_model = non_empty_env(TRANSCRIBE_MODEL_ENV);
    let tr_bin_ok = bin.as_deref().map(|p| Path::new(p).is_file());
    let tr_model_ok = tr_model.as_deref().map(|p| Path::new(p).is_file());
    let tr_configured = bin.is_some() && tr_model.is_some();
    let whisper_model = non_empty_env(WHISPER_MODEL_ENV);
    let whisper_model_ok = whisper_model.as_deref().map(|p| Path::new(p).is_file());
    let whisper_compiled = WhisperAsr::feature_compiled();
    let voices_result = WindowsTts::voices();
    let voices = voices_result.clone().unwrap_or_default();
    let default_voice = voices.iter().find(|v| v.is_default).cloned();
    let tts_error = voices_result.err().map(|e| e.reason());
    let system_voices_result = SystemTts::voices();
    let system_voices = system_voices_result.clone().unwrap_or_default();
    let system_default_voice = system_voices.iter().find(|v| v.is_default).cloned();
    let system_tts_error = system_voices_result.err().map(|e| e.reason());
    let system_platform_supported = SystemTts::platform_supported();
    let system_provider_label = if cfg!(target_os = "macos") {
        "macOS say"
    } else if cfg!(target_os = "linux") {
        "espeak-ng"
    } else {
        "system"
    };

    let models_dir = models_dir_from_env();
    let catalog = ModelCatalog::load();
    let catalog_error = catalog.as_ref().err().map(|e| e.reason());
    let catalog_count = catalog.as_ref().map(|c| c.len()).unwrap_or(0);
    let catalog_generated = catalog.as_ref().map(|c| c.generated.clone()).unwrap_or_default();
    let manifest = InstalledManifest::load(&models_dir);
    let manifest_error = manifest.as_ref().err().map(|e| e.reason());
    let installed_count = manifest.as_ref().map(|m| m.models.len()).unwrap_or(0);
    let active = manifest.as_ref().ok().and_then(|m| m.active.clone());
    let used = disk_usage(&models_dir).unwrap_or(0);

    if parsed.flag("--json") {
        let doc = serde_json::json!({
            "schema": "scarpa.speech.info/1",
            "version": VERSION,
            "target": TARGET_TRIPLE,
            "platform": { "os": std::env::consts::OS, "arch": std::env::consts::ARCH },
            "asr": {
                "transcribe_cpp": {
                    "configured": tr_configured,
                    "bin_env": TRANSCRIBE_BIN_ENV,
                    "model_env": TRANSCRIBE_MODEL_ENV,
                    "vocabulary_env": TRANSCRIBE_VOCABULARY_ENV,
                    "bin": bin,
                    "model": tr_model,
                    "bin_found": tr_bin_ok,
                    "model_found": tr_model_ok,
                },
                "whisper": {
                    "compiled": whisper_compiled,
                    "feature": "whisper",
                    "model_env": WHISPER_MODEL_ENV,
                    "model": whisper_model,
                    "model_found": whisper_model_ok,
                },
                "mock": { "available": true, "purpose": "tests/dev" }
            },
            "tts": {
                "windows": {
                    "platform_supported": cfg!(windows),
                    "available": tts_error.is_none(),
                    "error": tts_error,
                    "default_voice": default_voice,
                    "voices": voices,
                },
                "system": {
                    "platform_supported": system_platform_supported,
                    "provider": system_provider_label,
                    "engine": SystemTts::engine_name(),
                    "available": system_tts_error.is_none(),
                    "error": system_tts_error,
                    "default_voice": system_default_voice,
                    "voices": system_voices,
                },
                "mock": { "available": true, "purpose": "tests/dev" }
            },
            "models": {
                "dir": models_dir.display().to_string(),
                "catalog_count": catalog_count,
                "catalog_generated": catalog_generated,
                "catalog_error": catalog_error,
                "installed_count": installed_count,
                "active": active,
                "disk_used_bytes": used,
                "manifest_error": manifest_error,
            },
            "caps": {
                "target_sample_rate": TARGET_SAMPLE_RATE,
                "max_ptt_seconds": MAX_PTT_SECONDS,
                "max_reply_audio_bytes": MAX_REPLY_AUDIO_BYTES,
                "max_scv1_payload_bytes": MAX_SCV1_PAYLOAD_BYTES,
                "max_tts_chunk_bytes": MAX_TTS_CHUNK_BYTES,
                "default_tts_chunk_samples": DEFAULT_TTS_CHUNK_SAMPLES,
            },
            "timeouts": {
                "transcribe_ms": DEFAULT_TRANSCRIBE_TIMEOUT_MS,
                "whisper_ms": DEFAULT_WHISPER_TIMEOUT_MS,
                "tts_ms": DEFAULT_TTS_TIMEOUT_MS,
                "download_response_ms": DEFAULT_RESPONSE_TIMEOUT.as_millis() as u64,
                "download_idle_ms": DEFAULT_IDLE_TIMEOUT.as_millis() as u64,
                "download_poll_ms": DEFAULT_POLL_INTERVAL.as_millis() as u64,
            }
        });
        match serde_json::to_string_pretty(&doc) {
            Ok(s) => println!("{s}"),
            Err(e) => return fail(&SpeechError::Config(format!("cannot serialize info: {e}")), "info"),
        }
    } else {
        println!("scarpa-speech {} ({TARGET_TRIPLE})", VERSION);
        println!("asr providers:");
        if tr_configured {
            println!(
                "  transcribe.cpp: configured (bin={}, model={}; bin_found={}, model_found={})",
                bin.as_deref().unwrap_or("-"),
                tr_model.as_deref().unwrap_or("-"),
                tr_bin_ok.unwrap_or(false),
                tr_model_ok.unwrap_or(false)
            );
        } else {
            println!(
                "  transcribe.cpp: not configured (set {TRANSCRIBE_BIN_ENV} and {TRANSCRIBE_MODEL_ENV})"
            );
        }
        println!(
            "  whisper: {} (feature `whisper` {}; model {}: {})",
            if whisper_compiled {
                "compiled"
            } else {
                "unavailable — rebuild with --features whisper"
            },
            if whisper_compiled { "compiled" } else { "not compiled" },
            WHISPER_MODEL_ENV,
            match (&whisper_model, whisper_model_ok) {
                (Some(p), Some(true)) => format!("{p} (found)"),
                (Some(p), _) => format!("{p} (missing)"),
                (None, _) => "not set".to_string(),
            }
        );
        println!("  mock: available (tests/dev)");
        println!("tts providers:");
        match &tts_error {
            None => {
                println!(
                    "  windows: available (SAPI/OneCore, output PCM16 16 kHz mono; default voice: {})",
                    default_voice
                        .as_ref()
                        .map(|v| format!("{} [{}]", v.display_name, v.language))
                        .unwrap_or_else(|| "unknown".to_string())
                );
                println!("  windows voices ({}):", voices.len());
                for v in &voices {
                    println!(
                        "    {} {}{}",
                        if v.is_default { "*" } else { "-" },
                        v.label(),
                        if v.is_default { " [default]" } else { "" }
                    );
                }
            }
            Some(reason) => {
                println!("  windows: unavailable — {reason}");
            }
        }
        match &system_tts_error {
            None => {
                println!(
                    "  system: available ({}, output PCM16 16 kHz mono; default voice: {})",
                    system_provider_label,
                    system_default_voice
                        .as_ref()
                        .map(|v| format!("{} [{}]", v.display_name, v.language))
                        .unwrap_or_else(|| "unknown".to_string())
                );
                println!("  system voices ({}):", system_voices.len());
                for v in &system_voices {
                    println!(
                        "    {} {}{}",
                        if v.is_default { "*" } else { "-" },
                        v.label(),
                        if v.is_default { " [default]" } else { "" }
                    );
                }
            }
            Some(reason) => {
                println!("  system: unavailable — {reason}");
            }
        }
        println!("  mock: available (tests/dev)");
        println!("models:");
        println!("  dir: {}", models_dir.display());
        match &catalog_error {
            None => println!("  catalog: {catalog_count} models (generated {catalog_generated})"),
            Some(reason) => println!("  catalog: error — {reason}"),
        }
        match &manifest_error {
            None => println!(
                "  installed: {installed_count}, active: {}, disk used: {used} bytes",
                active.as_deref().unwrap_or("none")
            ),
            Some(reason) => println!("  installed: manifest error — {reason}"),
        }
        println!(
            "caps: ptt {} s, reply audio {} bytes, scv1 payload <= {} bytes, tts chunk <= {} bytes (default {} samples), target {} Hz",
            MAX_PTT_SECONDS,
            MAX_REPLY_AUDIO_BYTES,
            MAX_SCV1_PAYLOAD_BYTES,
            MAX_TTS_CHUNK_BYTES,
            DEFAULT_TTS_CHUNK_SAMPLES,
            TARGET_SAMPLE_RATE
        );
        println!(
            "timeouts: transcribe {} ms, whisper {} ms, tts {} ms, download response {} ms, idle {} ms, poll {} ms",
            DEFAULT_TRANSCRIBE_TIMEOUT_MS,
            DEFAULT_WHISPER_TIMEOUT_MS,
            DEFAULT_TTS_TIMEOUT_MS,
            DEFAULT_RESPONSE_TIMEOUT.as_millis(),
            DEFAULT_IDLE_TIMEOUT.as_millis(),
            DEFAULT_POLL_INTERVAL.as_millis()
        );
    }
    0
}

// ---------------------------------------------------------------------------
// models
// ---------------------------------------------------------------------------

fn cmd_models(sub: &str, args: &[String]) -> i32 {
    match sub {
        "list" => cmd_models_list(args),
        "status" => cmd_models_status(args),
        "download" => cmd_models_download(args),
        "cancel" => cmd_models_cancel(args),
        "remove" => cmd_models_remove(args),
        "set-active" => cmd_models_set_active(args),
        other => usage_fail(&format!(
            "models: unknown subcommand {other:?} (expected list, status, download, cancel, remove or set-active)"
        )),
    }
}

fn resolve_models_dir(parsed: &Parsed) -> PathBuf {
    match parsed.value("--models-dir") {
        Some(dir) => PathBuf::from(dir),
        None => models_dir_from_env(),
    }
}

fn entry_installed_state(dir: &Path, manifest: &InstalledManifest, entry: &ModelEntry) -> (bool, bool) {
    // (installed in manifest, file present with recorded size)
    match manifest.models.get(&entry.id) {
        None => (false, false),
        Some(m) => {
            let path = dir.join(&m.file);
            let present = fs::metadata(&path)
                .map(|meta| meta.is_file() && meta.len() == m.size_bytes)
                .unwrap_or(false);
            (true, present)
        }
    }
}

fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
}

fn cmd_models_list(args: &[String]) -> i32 {
    let parsed = match parse_args(args, &["--models-dir"], &["--json"], "models list") {
        Ok(p) => p,
        Err(e) => return fail(&e, "models"),
    };
    if !parsed.positional.is_empty() {
        return usage_fail(&format!(
            "models list: unexpected argument {:?}",
            parsed.positional[0]
        ));
    }
    let dir = resolve_models_dir(&parsed);
    let catalog = match ModelCatalog::load() {
        Ok(c) => c,
        Err(e) => return fail(&e, "models"),
    };
    let manifest = match InstalledManifest::load(&dir) {
        Ok(m) => m,
        Err(e) => return fail(&e, "models"),
    };
    let used = match disk_usage(&dir) {
        Ok(u) => u,
        Err(e) => return fail(&e, "models"),
    };
    if parsed.flag("--json") {
        let mut models = Vec::new();
        for entry in catalog.entries() {
            let (installed, file_present) = entry_installed_state(&dir, &manifest, entry);
            let active = manifest.active.as_deref() == Some(entry.id.as_str());
            let mut value = serde_json::to_value(entry).unwrap_or(serde_json::Value::Null);
            if let Some(obj) = value.as_object_mut() {
                obj.insert("installed".to_string(), serde_json::json!(installed));
                obj.insert("file_present".to_string(), serde_json::json!(file_present));
                obj.insert("active".to_string(), serde_json::json!(active));
                if let Some(m) = manifest.models.get(&entry.id) {
                    obj.insert(
                        "installed_path".to_string(),
                        serde_json::json!(dir.join(&m.file).display().to_string()),
                    );
                    obj.insert(
                        "installed_sha256".to_string(),
                        serde_json::json!(m.sha256),
                    );
                    obj.insert(
                        "installed_at".to_string(),
                        serde_json::json!(m.installed_at),
                    );
                } else {
                    obj.insert("installed_path".to_string(), serde_json::Value::Null);
                    obj.insert("installed_sha256".to_string(), serde_json::Value::Null);
                    obj.insert("installed_at".to_string(), serde_json::Value::Null);
                }
            }
            models.push(value);
        }
        let doc = serde_json::json!({
            "schema": scarpa_speech::models::CATALOG_SCHEMA,
            "models_dir": dir.display().to_string(),
            "catalog_generated": catalog.generated,
            "active": manifest.active,
            "disk_used_bytes": used,
            "models": models,
        });
        match serde_json::to_string_pretty(&doc) {
            Ok(s) => println!("{s}"),
            Err(e) => return fail(&SpeechError::Config(format!("cannot serialize list: {e}")), "models"),
        }
        return 0;
    }
    println!(
        "{} models in {} (active: {}, disk used {} bytes)",
        catalog.len(),
        dir.display(),
        manifest.active.as_deref().unwrap_or("none"),
        used
    );
    for entry in catalog.entries() {
        let (installed, file_present) = entry_installed_state(&dir, &manifest, entry);
        let active = manifest.active.as_deref() == Some(entry.id.as_str());
        let state = if active {
            "ACTIVE".to_string()
        } else if installed && file_present {
            "installed".to_string()
        } else if installed {
            "installed (file missing!)".to_string()
        } else {
            "not installed".to_string()
        };
        println!(
            "{} {} — {} [{}, {}, {}, {}{}] — {}",
            if active { "*" } else { "-" },
            entry.id,
            entry.name,
            entry.engine,
            entry.quant,
            mib(entry.size_bytes),
            entry.language_note,
            if entry.streaming { ", streaming" } else { "" },
            state
        );
        println!(
            "    licence: {} | source: {} | {}",
            entry.licence,
            entry.repo,
            if entry.verified { "verified" } else { "candidate" }
        );
        if entry.recommended && !entry.recommended_for.is_empty() {
            println!("    recommended for: {}", entry.recommended_for);
        }
    }
    0
}

fn cmd_models_status(args: &[String]) -> i32 {
    let parsed = match parse_args(args, &["--models-dir"], &["--json"], "models status") {
        Ok(p) => p,
        Err(e) => return fail(&e, "models"),
    };
    if !parsed.positional.is_empty() {
        return usage_fail(&format!(
            "models status: unexpected argument {:?}",
            parsed.positional[0]
        ));
    }
    let dir = resolve_models_dir(&parsed);
    let manifest = match InstalledManifest::load(&dir) {
        Ok(m) => m,
        Err(e) => return fail(&e, "models"),
    };
    let catalog = ModelCatalog::load().ok();
    let used = match disk_usage(&dir) {
        Ok(u) => u,
        Err(e) => return fail(&e, "models"),
    };
    let installed = match list_installed(&dir) {
        Ok(i) => i,
        Err(e) => return fail(&e, "models"),
    };
    // In-progress (.part) and orphan files in the models directory.
    let mut in_progress: Vec<(String, u64)> = Vec::new();
    let mut orphans: Vec<(String, u64)> = Vec::new();
    let referenced: HashSet<String> = manifest.models.values().map(|m| m.file.clone()).collect();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            if name == scarpa_speech::models::INSTALLED_FILE || name == "installed.json.tmp" {
                continue;
            }
            if let Some(base) = name.strip_suffix(".part") {
                in_progress.push((base.to_string(), meta.len()));
            } else if name.ends_with(".cancel") {
                // cancel markers are transient; ignore
            } else if !referenced.contains(&name) {
                orphans.push((name, meta.len()));
            }
        }
    }
    in_progress.sort();
    orphans.sort();
    // Status must stay machine-readable even when the manifest's active model file is
    // missing, size-mismatched or the active id is not in the manifest: `models status`
    // reports the problem honestly (active id + active_path null + active_problem, and
    // installed[].file_present false) and exits 0 instead of aborting. `set-active`
    // remains the strict command that refuses such states.
    let (active_path, active_problem): (Option<PathBuf>, Option<String>) = match &manifest.active {
        None => (None, None),
        Some(id) => match resolve_model(id, &dir) {
            Ok(path) => (Some(path), None),
            Err(e) => (None, Some(e.reason())),
        },
    };
    if parsed.flag("--json") {
        let installed_json: Vec<serde_json::Value> = installed
            .iter()
            .map(|m| {
                let path = dir.join(&m.file);
                let file_present = fs::metadata(&path)
                    .map(|meta| meta.is_file() && meta.len() == m.size_bytes)
                    .unwrap_or(false);
                serde_json::json!({
                    "id": m.id,
                    "file": m.file,
                    "path": path.display().to_string(),
                    "sha256": m.sha256,
                    "size_bytes": m.size_bytes,
                    "installed_at": m.installed_at,
                    "engine": m.engine,
                    "name": m.name,
                    "source_url": m.source_url,
                    "active": manifest.active.as_deref() == Some(m.id.as_str()),
                    "in_catalog": catalog.as_ref().map(|c| c.get(&m.id).is_some()).unwrap_or(false),
                    "file_present": file_present,
                })
            })
            .collect();
        let in_progress_json: Vec<serde_json::Value> = in_progress
            .iter()
            .map(|(file, bytes)| serde_json::json!({ "file": file, "part_bytes": bytes }))
            .collect();
        let orphans_json: Vec<serde_json::Value> = orphans
            .iter()
            .map(|(file, bytes)| serde_json::json!({ "file": file, "size_bytes": bytes }))
            .collect();
        let doc = serde_json::json!({
            "schema": "scarpa.models.status/1",
            "models_dir": dir.display().to_string(),
            "catalog_models": catalog.as_ref().map(|c| c.len()),
            "active": manifest.active,
            "active_path": active_path.as_ref().map(|p| p.display().to_string()),
            "active_problem": active_problem,
            "disk_used_bytes": used,
            "installed": installed_json,
            "in_progress": in_progress_json,
            "orphan_files": orphans_json,
        });
        match serde_json::to_string_pretty(&doc) {
            Ok(s) => println!("{s}"),
            Err(e) => return fail(&SpeechError::Config(format!("cannot serialize status: {e}")), "models"),
        }
        return 0;
    }
    println!("models dir: {}", dir.display());
    println!(
        "catalog: {} models; active: {}",
        catalog.as_ref().map(|c| c.len()).unwrap_or(0),
        match (&manifest.active, &active_path) {
            (Some(id), Some(path)) => format!("{id} ({})", path.display()),
            (Some(id), None) => format!("{id} (file missing/size mismatch — not usable)"),
            (None, _) => "none".to_string(),
        }
    );
    if let (Some(id), Some(problem)) = (&manifest.active, &active_problem) {
        println!("active model {id}: NOT usable — {problem}");
    }
    println!("disk used: {used} bytes ({})", mib(used));
    if installed.is_empty() {
        println!("installed: none");
    } else {
        println!("installed ({}):", installed.len());
        for m in &installed {
            let path = dir.join(&m.file);
            let present = fs::metadata(&path)
                .map(|meta| meta.is_file() && meta.len() == m.size_bytes)
                .unwrap_or(false);
            println!(
                "  {} {} — {} bytes, sha256 {}, installed {}, file {} ({}){}",
                if manifest.active.as_deref() == Some(m.id.as_str()) { "*" } else { "-" },
                m.id,
                m.size_bytes,
                m.sha256,
                m.installed_at,
                if present { "present" } else { "MISSING/size mismatch" },
                path.display(),
                if catalog.as_ref().map(|c| c.get(&m.id).is_none()).unwrap_or(false) {
                    " [not in catalog]"
                } else {
                    ""
                }
            );
        }
    }
    if in_progress.is_empty() {
        println!("in progress: none");
    } else {
        for (file, bytes) in &in_progress {
            println!("in progress: {file}.part ({bytes} bytes)");
        }
    }
    if !orphans.is_empty() {
        for (file, bytes) in &orphans {
            println!("orphan file (not in installed.json): {file} ({bytes} bytes)");
        }
    }
    0
}

fn cmd_models_download(args: &[String]) -> i32 {
    let parsed = match parse_args(
        args,
        &["--models-dir", "--idle-timeout-ms"],
        &["--json-progress"],
        "models download",
    ) {
        Ok(p) => p,
        Err(e) => return fail(&e, "models"),
    };
    if parsed.positional.len() != 1 {
        return usage_fail("models download needs exactly one model id");
    }
    let id = &parsed.positional[0];
    let dir = resolve_models_dir(&parsed);
    let json_progress = parsed.flag("--json-progress");
    let mut download_options = DownloadOptions::default();
    if let Some(raw) = parsed.value("--idle-timeout-ms") {
        match raw.parse::<u64>() {
            Ok(ms) if ms > 0 => {
                download_options.idle_timeout = Duration::from_millis(ms);
                // Poll several times per idle window (clamped 5..=200 ms) so cancellation
                // is noticed promptly even while a body read is stalled.
                download_options.poll_interval = Duration::from_millis((ms / 4).clamp(5, 200));
            }
            _ => {
                return usage_fail(&format!(
                    "models download: --idle-timeout-ms must be a positive integer number of milliseconds (got {raw:?})"
                ))
            }
        }
    }
    let catalog = match ModelCatalog::load() {
        Ok(c) => c,
        Err(e) => return fail(&e, "models"),
    };
    let entry = match catalog.get(id) {
        Some(e) => e.clone(),
        None => {
            return fail(
                &SpeechError::Config(format!(
                    "unknown model id {id:?}; run `scarpa-speech models list` to see the catalog"
                )),
                "models",
            )
        }
    };
    let status = InstalledManifest::load(&dir);
    if let Err(e) = status {
        return fail(&e, "models");
    }

    // Co-operative cancel: Ctrl+C sets the token (clean .part removal on next read).
    let cancel = CancelToken::new();
    let handler_token = cancel.clone();
    let _ = ctrlc::set_handler(move || {
        handler_token.cancel();
    });

    if json_progress {
        let start = serde_json::json!({
            "event": "start",
            "id": entry.id,
            "name": entry.name,
            "filename": entry.filename,
            "url": entry.url,
            "size_bytes": entry.size_bytes,
            "sha256": entry.sha256,
            "licence": entry.licence,
            "licence_url": entry.licence_url,
            "attribution": entry.attribution,
            "models_dir": dir.display().to_string(),
        });
        println!("{start}");
        let _ = std::io::stdout().flush();
    } else {
        println!(
            "downloading {} — {} ({} bytes, {})",
            entry.id,
            entry.name,
            entry.size_bytes,
            mib(entry.size_bytes)
        );
        println!("  source: {}", entry.url);
        println!("  licence: {}", entry.licence);
        println!("  attribution: {}", entry.attribution);
        println!(
            "  one-time download stored locally in {}; cancel with `scarpa-speech models cancel {}` or Ctrl+C",
            dir.display(),
            entry.id
        );
    }

    let mut last_print = Instant::now();
    let mut last_percent: i64 = -1;
    let mut progress_cb = |p: &scarpa_speech::models::DownloadProgress| {
        if json_progress {
            let emit = match p.phase {
                DownloadPhase::Started => true,
                DownloadPhase::Verifying => true,
                DownloadPhase::Downloading => {
                    last_print.elapsed() >= Duration::from_millis(150)
                        || p.downloaded_bytes == p.total_bytes
                }
            };
            if emit {
                last_print = Instant::now();
                let event = match p.phase {
                    DownloadPhase::Started => "started",
                    DownloadPhase::Downloading => "progress",
                    DownloadPhase::Verifying => "verifying",
                };
                let doc = serde_json::json!({
                    "event": event,
                    "phase": event,
                    "id": p.id,
                    "downloaded_bytes": p.downloaded_bytes,
                    "total_bytes": p.total_bytes,
                    "percent": (p.percent * 100.0).round() / 100.0,
                    "bytes_per_sec": p.bytes_per_sec,
                    "elapsed_ms": p.elapsed_ms,
                });
                println!("{doc}");
                let _ = std::io::stdout().flush();
            }
        } else {
            match p.phase {
                DownloadPhase::Started => {
                    if p.downloaded_bytes > 0 {
                        println!(
                            "  resuming at {} of {} ({:.1}%)",
                            mib(p.downloaded_bytes),
                            mib(p.total_bytes),
                            p.percent
                        );
                        let _ = std::io::stdout().flush();
                    }
                }
                DownloadPhase::Downloading => {
                    let percent_i = p.percent.floor() as i64;
                    if last_print.elapsed() >= Duration::from_millis(500)
                        || p.downloaded_bytes == p.total_bytes
                        || percent_i / 5 != last_percent / 5
                    {
                        last_print = Instant::now();
                        last_percent = percent_i;
                        println!(
                            "  {:.1}% — {} / {} — {}/s",
                            p.percent,
                            mib(p.downloaded_bytes),
                            mib(p.total_bytes),
                            mib(p.bytes_per_sec)
                        );
                        let _ = std::io::stdout().flush();
                    }
                }
                DownloadPhase::Verifying => {
                    println!("  verifying sha256…");
                    let _ = std::io::stdout().flush();
                }
            }
        }
    };

    match download_entry_with_options(&entry, &dir, &download_options, &mut progress_cb, &cancel) {
        Ok(installed) => {
            let path = dir.join(&installed.file);
            if json_progress {
                let done = serde_json::json!({
                    "event": "done",
                    "id": installed.id,
                    "path": path.display().to_string(),
                    "sha256": installed.sha256,
                    "size_bytes": installed.size_bytes,
                    "installed_at": installed.installed_at,
                });
                println!("{done}");
                let _ = std::io::stdout().flush();
            } else {
                println!(
                    "installed {} -> {} ({} bytes, sha256 {})",
                    installed.id,
                    path.display(),
                    installed.size_bytes,
                    installed.sha256
                );
                println!(
                    "  activate with: scarpa-speech models set-active {}",
                    installed.id
                );
            }
            0
        }
        Err(e) => fail(&e, "models"),
    }
}

fn cmd_models_cancel(args: &[String]) -> i32 {
    let parsed = match parse_args(args, &["--models-dir"], &[], "models cancel") {
        Ok(p) => p,
        Err(e) => return fail(&e, "models"),
    };
    if parsed.positional.len() != 1 {
        return usage_fail("models cancel needs exactly one model id");
    }
    let id = &parsed.positional[0];
    let dir = resolve_models_dir(&parsed);
    match cancel_download(id, &dir) {
        Ok(marker) => {
            println!("cancel requested for {id} (marker: {})", marker.display());
            0
        }
        Err(e) => fail(&e, "models"),
    }
}

fn cmd_models_remove(args: &[String]) -> i32 {
    let parsed = match parse_args(args, &["--models-dir"], &[], "models remove") {
        Ok(p) => p,
        Err(e) => return fail(&e, "models"),
    };
    if parsed.positional.len() != 1 {
        return usage_fail("models remove needs exactly one model id");
    }
    let id = &parsed.positional[0];
    let dir = resolve_models_dir(&parsed);
    let was_active = InstalledManifest::load(&dir)
        .ok()
        .and_then(|m| m.active)
        .as_deref()
        == Some(id.as_str());
    match remove_installed(&dir, id) {
        Ok(removed) => {
            println!(
                "removed {} ({}, {} bytes) from {}",
                removed.id,
                removed.file,
                removed.size_bytes,
                dir.display()
            );
            if was_active {
                println!("active model cleared (no active model selected)");
            }
            0
        }
        Err(e) => fail(&e, "models"),
    }
}

fn cmd_models_set_active(args: &[String]) -> i32 {
    let parsed = match parse_args(args, &["--models-dir"], &[], "models set-active") {
        Ok(p) => p,
        Err(e) => return fail(&e, "models"),
    };
    if parsed.positional.len() != 1 {
        return usage_fail("models set-active needs exactly one model id");
    }
    let id = &parsed.positional[0];
    let dir = resolve_models_dir(&parsed);
    if let Err(e) = set_active(&dir, id) {
        return fail(&e, "models");
    }
    match resolve_model(id, &dir) {
        Ok(path) => {
            println!("active model: {id} -> {}", path.display());
            0
        }
        Err(e) => fail(&e, "models"),
    }
}


