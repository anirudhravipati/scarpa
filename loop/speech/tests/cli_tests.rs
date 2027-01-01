//! CLI tests: help, exit codes 0/1/2, typed stderr, tts (mock + real Windows), asr (mock + real
//! transcribe.cpp if configured), cleanup, info, models list/status/remove/set-active/cancel,
//! and an opt-in real catalog download (`SCARPA_TEST_ONLINE_DOWNLOAD=1`).

mod common;

use std::fs;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use scarpa_speech::models::{
    part_path_for, InstalledManifest, InstalledModel, INSTALLED_FILE,
};
use scarpa_speech::wav;
use tempfile::tempdir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-speech")
}

/// Private temp directory for CLI subprocesses spawned by these tests: transient files the
/// CLI creates (e.g. the transcribe.cpp temp WAV during the timeout test) stay in this
/// subfolder instead of the shared OS temp directory scanned by other test binaries.
fn cli_temp_dir() -> &'static std::path::PathBuf {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("scarpa-speech-cli-tests-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    })
}

fn run_env(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(bin());
    let tmp = cli_temp_dir();
    cmd.env("TMP", tmp).env("TEMP", tmp).env("TMPDIR", tmp);
    for key in [
        "SCARPA_TRANSCRIBE_BIN",
        "SCARPA_TRANSCRIBE_MODEL",
        "SCARPA_TRANSCRIBE_VOCABULARY",
        "SCARPA_TRANSCRIBE_TIMEOUT_MS",
        "SCARPA_WHISPER_MODEL",
        "SCARPA_WHISPER_TIMEOUT_MS",
        "SCARPA_MODEL_DIR",
        "SCARPA_TEST_AUDIO_WAV",
    ] {
        cmd.env_remove(key);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.args(args).output().expect("run scarpa-speech")
}

fn run(args: &[&str]) -> Output {
    run_env(args, &[])
}

/// Like `run_env`, but stdout/stderr go to files instead of pipes, so a killed script test
/// helper's orphaned grandchild (which inherits the handles) cannot delay the CLI
/// process's own exit from being observed. Returns (exit code, stdout, stderr, elapsed).
fn run_env_to_files(
    args: &[&str],
    envs: &[(&str, &str)],
    dir: &std::path::Path,
    tag: &str,
) -> (i32, String, String, Duration) {
    let mut cmd = Command::new(bin());
    let tmp = cli_temp_dir();
    cmd.env("TMP", tmp).env("TEMP", tmp).env("TMPDIR", tmp);
    for key in [
        "SCARPA_TRANSCRIBE_BIN",
        "SCARPA_TRANSCRIBE_MODEL",
        "SCARPA_TRANSCRIBE_VOCABULARY",
        "SCARPA_TRANSCRIBE_TIMEOUT_MS",
        "SCARPA_WHISPER_MODEL",
        "SCARPA_WHISPER_TIMEOUT_MS",
        "SCARPA_MODEL_DIR",
        "SCARPA_TEST_AUDIO_WAV",
    ] {
        cmd.env_remove(key);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out_file = dir.join(format!("{tag}.out"));
    let err_file = dir.join(format!("{tag}.err"));
    let out_handle = fs::File::create(&out_file).unwrap();
    let err_handle = fs::File::create(&err_file).unwrap();
    let start = Instant::now();
    let status = cmd
        .args(args)
        .stdout(Stdio::from(out_handle))
        .stderr(Stdio::from(err_handle))
        .status()
        .expect("run scarpa-speech");
    let elapsed = start.elapsed();
    (
        status.code().unwrap_or(-1),
        fs::read_to_string(&out_file).unwrap_or_default(),
        fs::read_to_string(&err_file).unwrap_or_default(),
        elapsed,
    )
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

fn code(o: &Output) -> i32 {
    o.status.code().expect("exit code")
}

#[test]
fn version_flag_prints_name_version_and_target() {
    let expected = format!(
        "scarpa-speech {} ({})",
        scarpa_speech::VERSION,
        scarpa_speech::TARGET_TRIPLE
    );
    for flag in ["--version", "-V"] {
        let o = run(&[flag]);
        assert_eq!(code(&o), 0, "stderr={}", err(&o));
        assert_eq!(out(&o).trim(), expected);
        assert!(err(&o).is_empty(), "version must not write stderr: {}", err(&o));
    }
    let line = out(&run(&["--version"]));
    let rest = line.trim().strip_prefix("scarpa-speech ").unwrap();
    let (version, target) = rest.split_once(" (").unwrap();
    assert_eq!(version, scarpa_speech::VERSION);
    assert_eq!(target.strip_suffix(')').unwrap(), scarpa_speech::TARGET_TRIPLE);
    assert!(!version.is_empty() && version.chars().next().unwrap().is_ascii_digit());
    assert!(target.contains('-'), "target triple looks wrong: {target}");
}

#[test]
fn help_exits_zero_for_every_command() {
    for args in [
        vec!["--help"],
        vec!["-h"],
        vec!["tts", "--help"],
        vec!["asr", "--help"],
        vec!["cleanup", "--help"],
        vec!["info", "--help"],
        vec!["models", "--help"],
        vec!["models", "download", "--help"],
        vec!["models", "list", "--help"],
    ] {
        let o = run(&args);
        assert_eq!(code(&o), 0, "args {args:?} stderr={}", err(&o));
        let text = out(&o);
        assert!(text.contains("USAGE:"), "help for {args:?} missing USAGE");
        assert!(text.contains("EXIT CODES:"), "help for {args:?} missing EXIT CODES");
        assert!(text.contains("scarpa-speech models download"), "help missing models");
        assert!(err(&o).is_empty(), "help must not write stderr: {}", err(&o));
    }
    let help = out(&run(&["--help"]));
    for needle in [
        "SCARPA_TRANSCRIBE_BIN",
        "SCARPA_WHISPER_MODEL",
        "--features whisper",
        "--json-progress",
        "--format-numbers",
        "no models bundled",
        "--raw-text",
        "--timeout-ms",
        "--idle-timeout-ms",
        "prepare_tts_text",
        "--version",
        "espeak-ng",
        "system",
    ] {
        assert!(help.contains(needle), "help missing {needle}");
    }
}

#[test]
fn usage_errors_exit_two_with_typed_stderr() {
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (vec![], "missing command"),
        (vec!["frobnicate"], "unknown command"),
        (vec!["tts"], "tts requires --text and --out"),
        (vec!["tts", "--text", "hi"], "tts requires --text and --out"),
        (vec!["tts", "--out", "x.wav"], "tts requires --text and --out"),
        (vec!["tts", "--text", "hi", "--out", "x.wav", "--provider", "nope"], "unknown provider"),
        (vec!["tts", "--text", "hi", "--out", "x.wav", "--provider", "mock", "--voice", "x"], "--voice applies"),
        (vec!["tts", "--text", "hi", "--out", "x.wav", "--bogus"], "unknown option"),
        (vec!["tts", "--out"], "needs a value"),
        (vec!["tts", "--text", "hi", "--out", "x.wav", "--pcm=yes"], "takes no value"),
        (vec!["tts", "--text", "hi", "--out", "x.wav", "--raw-text=yes"], "takes no value"),
        (vec!["asr"], "asr requires --file"),
        (vec!["asr", "--file", "x.wav", "--language", "fr"], "unsupported language"),
        (vec!["asr", "--file", "x.wav", "--provider", "nope"], "unknown provider"),
        (vec!["asr", "--file", "x.wav", "--timeout-ms", "abc"], "timeout-ms must be a positive integer"),
        (vec!["asr", "--file", "x.wav", "--timeout-ms", "0"], "timeout-ms must be a positive integer"),
        (vec!["models", "download", "moonshine-tiny", "--idle-timeout-ms", "0"], "idle-timeout-ms must be a positive integer"),
        (vec!["models", "download", "moonshine-tiny", "--idle-timeout-ms", "abc"], "idle-timeout-ms must be a positive integer"),
        (vec!["asr", "--file", "x.wav", "extra"], "unexpected argument"),
        (vec!["cleanup"], "cleanup requires --text"),
        (vec!["cleanup", "--text", "hi", "--style", "fancy"], "unsupported cleanup style"),
        (vec!["cleanup", "--text", "hi", "extra"], "unexpected argument"),
        (vec!["info", "extra"], "unexpected argument"),
        (vec!["models"], "missing models subcommand"),
        (vec!["models", "nope"], "unknown subcommand"),
        (vec!["models", "list", "extra"], "unexpected argument"),
        (vec!["models", "status", "extra"], "unexpected argument"),
        (vec!["models", "download"], "exactly one model id"),
        (vec!["models", "download", "a", "b"], "exactly one model id"),
        (vec!["models", "cancel"], "exactly one model id"),
        (vec!["models", "remove"], "exactly one model id"),
        (vec!["models", "set-active", "a", "b"], "exactly one model id"),
    ];
    for (args, needle) in cases {
        let o = run(&args);
        assert_eq!(code(&o), 2, "args {args:?} stdout={} stderr={}", out(&o), err(&o));
        let e = err(&o);
        assert!(
            e.starts_with("scarpa-speech for usage: "),
            "args {args:?} stderr={e:?}"
        );
        assert!(e.contains(needle), "args {args:?} stderr {e:?} missing {needle:?}");
        assert!(out(&o).is_empty(), "usage errors must not write stdout");
    }
}

#[test]
fn tts_mock_cli_writes_wav_and_raw_pcm() {
    let dir = tempdir().unwrap();
    let wav_path = dir.path().join("hello.wav");
    let o = run(&[
        "tts",
        "--provider",
        "mock",
        "--text",
        "hello",
        "--out",
        wav_path.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let s = out(&o);
    assert!(s.contains("wrote"), "stdout={s}");
    assert!(s.contains("WAV"), "stdout={s}");
    assert!(s.contains("16000 Hz mono"), "stdout={s}");
    assert!(s.contains("1600 samples"), "stdout={s}");
    assert!(s.contains("provider mock"), "stdout={s}");
    assert!(err(&o).is_empty());
    let audio = wav::read_wav(&wrap(&wav_path)).unwrap();
    assert_eq!(audio.sample_rate, 16_000);
    assert_eq!(audio.channels, 1);
    assert_eq!(audio.pcm16.len(), 1600);
    assert!(audio.pcm16.iter().any(|&s| s != 0));

    // --pcm: raw little-endian PCM16 without a RIFF header.
    let raw_path = dir.path().join("hello.pcm");
    let o = run(&[
        "tts",
        "--provider",
        "mock",
        "--text",
        "hello",
        "--out",
        raw_path.to_str().unwrap(),
        "--pcm",
    ]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    assert!(out(&o).contains("raw PCM16 LE"));
    let raw = fs::read(&raw_path).unwrap();
    assert_eq!(raw.len(), 3200);
    assert_ne!(&raw[0..4], b"RIFF");
    let expected: Vec<u8> = audio
        .pcm16
        .iter()
        .flat_map(|s| s.to_le_bytes())
        .collect();
    assert_eq!(raw, expected);
}

fn wrap(p: &std::path::Path) -> &std::path::Path {
    p
}

#[cfg(windows)]
#[test]
fn tts_cli_real_windows_voice_writes_valid_wav() {
    let dir = tempdir().unwrap();
    let wav_path = dir.path().join("real.wav");
    let o = run(&[
        "tts",
        "--text",
        "Hello architect. The soffit is two point four metres.",
        "--out",
        wav_path.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let s = out(&o);
    assert!(s.contains("provider windows"), "stdout={s}");
    assert!(s.contains("WAV"), "stdout={s}");
    let audio = wav::read_wav(&wav_path).unwrap();
    assert_eq!(audio.sample_rate, 16_000);
    assert_eq!(audio.channels, 1);
    assert!(audio.pcm16.len() > 8000, "expected >0.5 s of speech, got {}", audio.pcm16.len());
    let non_zero = audio.pcm16.iter().filter(|&&v| v != 0).count();
    assert!(non_zero > audio.pcm16.len() / 2);

    // Raw PCM too.
    let pcm_path = dir.path().join("real.pcm");
    let o = run(&[
        "tts",
        "--text",
        "Yes.",
        "--out",
        pcm_path.to_str().unwrap(),
        "--pcm",
    ]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let raw = fs::read(&pcm_path).unwrap();
    assert!(raw.len() > 3200 && raw.len() % 2 == 0);
    assert_ne!(&raw[0..4], b"RIFF");
    println!("MEASURED cli tts: {}", s.trim());
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn tts_cli_uses_system_provider_automatically_on_non_windows() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().unwrap();
    let bin_dir = dir.path().join("bin");
    fs::create_dir(&bin_dir).unwrap();
    let fixture = dir.path().join("fixture-22050.wav");
    let pcm: Vec<i16> = (0..4000)
        .map(|i| (((i as f32 * 0.05).sin() * 8000.0) as i16))
        .collect();
    wav::write_wav(
        &fixture,
        &scarpa_speech::AudioPcm {
            sample_rate: 22_050,
            channels: 1,
            pcm16: pcm,
        },
    )
    .unwrap();

    let is_macos = cfg!(target_os = "macos");
    let engine = if is_macos { "say" } else { "espeak-ng" };
    let script = bin_dir.join(engine);
    let body = if is_macos {
        format!(
            "#!/bin/sh\n\
             if [ \"$1\" = \"-v\" ] && [ \"$2\" = \"?\" ]; then\n\
               printf '* Samantha           en_US    # fake\\n'\n\
               exit 0\n\
             fi\n\
             out=\"\"\n\
             while [ $# -gt 0 ]; do\n\
               case \"$1\" in\n\
                 -o) out=\"$2\"; shift 2;;\n\
                 *) shift;;\n\
               esac\n\
             done\n\
             cp '{fixture}' \"$out\"\n",
            fixture = fixture.display()
        )
    } else {
        format!(
            "#!/bin/sh\n\
             if [ \"$1\" = \"--voices\" ]; then\n\
               printf 'Pty Language Age/Gender VoiceName File Other Languages\\n 5  en             M  english              gm/en\\n'\n\
               exit 0\n\
             fi\n\
             out=\"\"\n\
             while [ $# -gt 0 ]; do\n\
               case \"$1\" in\n\
                 -w) out=\"$2\"; shift 2;;\n\
                 *) shift;;\n\
               esac\n\
             done\n\
             cat >/dev/null\n\
             cp '{fixture}' \"$out\"\n",
            fixture = fixture.display()
        )
    };
    fs::write(&script, body).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}{}{}",
        bin_dir.display(),
        if cfg!(windows) { ";" } else { ":" },
        std::env::var("PATH").unwrap_or_default()
    );

    // Default provider on macOS/Linux is the system provider automatically.
    let out_wav = dir.path().join("reply.wav");
    let o = run_env(
        &[
            "tts",
            "--text",
            "Hello system.",
            "--out",
            out_wav.to_str().unwrap(),
        ],
        &[("PATH", &path)],
    );
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let s = out(&o);
    assert!(s.contains("provider system"), "stdout={s}");
    let audio = wav::read_wav(&out_wav).unwrap();
    assert_eq!(audio.sample_rate, 16_000);
    assert_eq!(audio.channels, 1);
    assert!(!audio.pcm16.is_empty());

    // Explicit --provider system + --voice selector; WAV is written and no temp WAV stays.
    let out2 = dir.path().join("reply2.wav");
    let selector = if is_macos { "Samantha" } else { "en" };
    let o = run_env(
        &[
            "tts",
            "--provider",
            "system",
            "--voice",
            selector,
            "--text",
            "Yes.",
            "--out",
            out2.to_str().unwrap(),
        ],
        &[("PATH", &path)],
    );
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    assert!(out(&o).contains("provider system"), "stdout={}", out(&o));
    assert!(!wav::read_wav(&out2).unwrap().pcm16.is_empty());
    for entry in fs::read_dir(cli_temp_dir()).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        assert!(
            !(name.starts_with("scarpa-speech-tts-") && name.ends_with(".wav")),
            "private temp WAV leaked: {name}"
        );
    }
}

#[test]
fn tts_errors_exit_one_typed() {
    let dir = tempdir().unwrap();
    let out_path = dir.path().join("x.wav");
    let out_str = out_path.to_str().unwrap();

    // Empty text -> provider Config error (exit 1, context "tts").
    let o = run(&["tts", "--provider", "mock", "--text", "   ", "--out", out_str]);
    assert_eq!(code(&o), 1);
    assert_eq!(err(&o).trim(), "scarpa-speech for tts: text is empty");
    assert!(!out_path.exists());

    // Output path is a directory -> Io error naming the output path.
    let dir_as_out = dir.path().join("outdir");
    fs::create_dir(&dir_as_out).unwrap();
    let o = run(&[
        "tts",
        "--provider",
        "mock",
        "--text",
        "hi",
        "--out",
        dir_as_out.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 1);
    let e = err(&o);
    assert!(
        e.starts_with(&format!("scarpa-speech for {}: ", dir_as_out.display())),
        "stderr={e:?}"
    );

    #[cfg(windows)]
    {
        // Unknown Windows voice -> typed Config error at exit 1.
        let o = run(&[
            "tts",
            "--voice",
            "definitely-not-a-real-voice-xyz",
            "--text",
            "hi",
            "--out",
            out_str,
        ]);
        assert_eq!(code(&o), 1);
        let e = err(&o);
        assert!(e.starts_with("scarpa-speech for tts: "), "stderr={e:?}");
        assert!(e.contains("not found"), "stderr={e:?}");
        assert!(!out_path.exists());
    }
}

#[test]
fn asr_mock_cli_and_typed_errors() {
    let dir = tempdir().unwrap();
    let wav_path = dir.path().join("speech.wav");
    let audio = scarpa_speech::AudioPcm {
        sample_rate: 16_000,
        channels: 1,
        pcm16: vec![1000i16; 1600],
    };
    wav::write_wav(&wav_path, &audio).unwrap();
    let wav_str = wav_path.to_str().unwrap();

    // Mock provider prints only the transcript text.
    let o = run(&["asr", "--file", wav_str, "--provider", "mock"]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    assert_eq!(out(&o), "mock transcript (100 ms)\n");
    assert!(err(&o).is_empty());

    // Missing input file -> exit 1, context is the file path.
    let missing = dir.path().join("missing.wav");
    let o = run(&["asr", "--file", missing.to_str().unwrap(), "--provider", "mock"]);
    assert_eq!(code(&o), 1);
    assert!(
        err(&o).starts_with(&format!("scarpa-speech for {}: ", missing.display())),
        "stderr={}",
        err(&o)
    );

    // Not a WAV file -> invalid audio typed with file path.
    let garbage = dir.path().join("garbage.wav");
    fs::write(&garbage, b"this is not a wav").unwrap();
    let o = run(&["asr", "--file", garbage.to_str().unwrap(), "--provider", "mock"]);
    assert_eq!(code(&o), 1);
    let e = err(&o);
    assert!(e.starts_with(&format!("scarpa-speech for {}: ", garbage.display())), "stderr={e:?}");
    assert!(e.contains("invalid audio"), "stderr={e:?}");

    // Auto provider with no engine configured -> typed Config, exit 1.
    let o = run(&["asr", "--file", wav_str]);
    assert_eq!(code(&o), 1);
    let e = err(&o);
    assert!(e.starts_with("scarpa-speech for asr: "), "stderr={e:?}");
    assert!(e.contains("no ASR engine configured"), "stderr={e:?}");

    // Explicit transcribe provider without env -> typed Config, exit 1.
    let o = run(&["asr", "--file", wav_str, "--provider", "transcribe"]);
    assert_eq!(code(&o), 1);
    let e = err(&o);
    assert!(e.starts_with("scarpa-speech for asr: "), "stderr={e:?}");
    assert!(e.contains("SCARPA_TRANSCRIBE_BIN"), "stderr={e:?}");

    // Explicit whisper provider with a missing model -> typed Model error naming the model.
    let missing_model = dir.path().join("ggml-base.bin");
    let o = run(&[
        "asr",
        "--file",
        wav_str,
        "--provider",
        "whisper",
        "--model",
        missing_model.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 1);
    let e = err(&o);
    assert!(
        e.starts_with(&format!("scarpa-speech for {}: ", missing_model.display())),
        "stderr={e:?}"
    );
    assert!(e.contains("not found"), "stderr={e:?}");
}

#[test]
fn tts_cli_prepares_text_by_default_and_raw_text_bypasses_prep() {
    let dir = tempdir().unwrap();
    let wav_path = dir.path().join("prepped.wav");
    // "**hello**" is 9 raw chars; preparation strips the markdown to 5 chars ("hello"),
    // giving 5 * 20 ms * 16 kHz / 1000 = 1600 samples instead of 9 * 320 = 2880.
    let o = run(&[
        "tts",
        "--provider",
        "mock",
        "--text",
        "**hello**",
        "--out",
        wav_path.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let s = out(&o);
    assert!(s.contains("prepared: 1 chunk(s), 5 chars"), "stdout={s}");
    assert!(s.contains("1600 samples"), "stdout={s}");
    let audio = wav::read_wav(&wav_path).unwrap();
    assert_eq!(audio.pcm16.len(), 1600);

    // --raw-text sends the text as-is: 9 chars -> 2880 samples.
    let raw_path = dir.path().join("raw.wav");
    let o = run(&[
        "tts",
        "--provider",
        "mock",
        "--text",
        "**hello**",
        "--out",
        raw_path.to_str().unwrap(),
        "--raw-text",
    ]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let s = out(&o);
    assert!(s.contains("raw text"), "stdout={s}");
    assert!(s.contains("2880 samples"), "stdout={s}");
    assert_eq!(wav::read_wav(&raw_path).unwrap().pcm16.len(), 2880);

    // Two short sentences fit in one 220-char prepared chunk: 32 chars -> 10240 samples.
    let multi_path = dir.path().join("multi.wav");
    let o = run(&[
        "tts",
        "--provider",
        "mock",
        "--text",
        "First sentence. Second sentence.",
        "--out",
        multi_path.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let s = out(&o);
    assert!(s.contains("prepared: 1 chunk(s), 32 chars"), "stdout={s}");
    assert!(s.contains("10240 samples"), "stdout={s}");
    assert_eq!(wav::read_wav(&multi_path).unwrap().pcm16.len(), 10240);

    // A long reply is split into sentence chunks (2 chunks here: 5 sentences = 209 chars,
    // 3 sentences = 125 chars; MockTts gives (209 + 125) * 320 = 106,880 samples).
    let sentence = "The soffit is two point four metres high.";
    let long_text = (0..8).map(|_| sentence).collect::<Vec<_>>().join(" ");
    let long_path = dir.path().join("long.wav");
    let o = run(&[
        "tts",
        "--provider",
        "mock",
        "--text",
        &long_text,
        "--out",
        long_path.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let s = out(&o);
    assert!(s.contains("prepared: 2 chunk(s), 335 chars"), "stdout={s}");
    assert!(s.contains("106880 samples"), "stdout={s}");
    assert_eq!(wav::read_wav(&long_path).unwrap().pcm16.len(), 106_880);

    // Units are expanded before synthesis: "3.5m" (4 chars) -> "3.5 metres" (10 chars).
    let unit_path = dir.path().join("unit.wav");
    let o = run(&[
        "tts",
        "--provider",
        "mock",
        "--text",
        "3.5m",
        "--out",
        unit_path.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let s = out(&o);
    assert!(s.contains("prepared: 1 chunk(s), 10 chars"), "stdout={s}");
    assert_eq!(wav::read_wav(&unit_path).unwrap().pcm16.len(), 10 * 320);

    // Text that is only a fenced code block becomes empty after preparation -> typed exit 1.
    let empty_path = dir.path().join("empty.wav");
    let o = run(&[
        "tts",
        "--provider",
        "mock",
        "--text",
        "```\nlet x = 1;\n```",
        "--out",
        empty_path.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 1, "stderr={}", err(&o));
    let e = err(&o);
    assert!(e.starts_with("scarpa-speech for tts: "), "stderr={e:?}");
    assert!(e.contains("text is empty after TTS preparation"), "stderr={e:?}");
    assert!(!empty_path.exists());
}

#[test]
fn asr_cli_low_sample_rate_wav_is_rejected_before_resampling() {
    let dir = tempdir().unwrap();
    // 1 Hz stereo WAV with 500,000 frames (2 MB payload): resampling naively to 16 kHz
    // would need 8 billion samples (~16 GB); the CLI must reject it typed and promptly.
    let low = dir.path().join("one-hz-large.wav");
    let pcm = vec![0i16; 1_000_000]; // 500,000 stereo frames
    let bytes = common::raw_wav_bytes(1, 2, &pcm);
    assert_eq!(bytes.len(), 44 + 2_000_000);
    fs::write(&low, &bytes).unwrap();
    let start = Instant::now();
    let o = run(&["asr", "--file", low.to_str().unwrap(), "--provider", "mock"]);
    let elapsed = start.elapsed();
    assert_eq!(code(&o), 1, "stdout={} stderr={}", out(&o), err(&o));
    let e = err(&o);
    assert!(
        e.starts_with(&format!("scarpa-speech for {}: ", low.display())),
        "stderr={e:?}"
    );
    assert!(e.contains("invalid audio: unsupported sample rate 1"), "stderr={e:?}");
    assert!(out(&o).is_empty());
    assert!(elapsed < Duration::from_secs(5), "1 Hz WAV rejection took {elapsed:?}");

    // Small 1 Hz WAV too (64 frames): same typed refusal.
    let small = dir.path().join("one-hz-small.wav");
    fs::write(&small, common::raw_wav_bytes(1, 1, &vec![0i16; 64])).unwrap();
    let o = run(&["asr", "--file", small.to_str().unwrap(), "--provider", "mock"]);
    assert_eq!(code(&o), 1);
    assert!(err(&o).contains("invalid audio: unsupported sample rate 1"), "stderr={}", err(&o));

    // Extreme rates above the bound are refused too.
    let fast = dir.path().join("too-fast.wav");
    fs::write(&fast, common::raw_wav_bytes(192_001, 1, &vec![0i16; 64])).unwrap();
    let o = run(&["asr", "--file", fast.to_str().unwrap(), "--provider", "mock"]);
    assert_eq!(code(&o), 1);
    assert!(err(&o).contains("invalid audio: unsupported sample rate 192001"), "stderr={}", err(&o));
}

#[test]
fn asr_cli_timeout_flag_kills_slow_helper_and_reports_typed_timeout() {
    let dir = tempdir().unwrap();
    let marker = dir.path().join("cli-finished.txt");
    let script = common::slow_script(dir.path(), "slowcli", 4, &marker);
    let model = dir.path().join("model.gguf");
    fs::write(&model, b"fake").unwrap();
    let wav_path = dir.path().join("speech.wav");
    wav::write_wav(
        &wav_path,
        &scarpa_speech::AudioPcm {
            sample_rate: 16_000,
            channels: 1,
            pcm16: vec![1000i16; 1600],
        },
    )
    .unwrap();
    let script_str = script.to_str().unwrap().to_string();
    let model_str = model.to_str().unwrap().to_string();
    let (exit, stdout, stderr, elapsed) = run_env_to_files(
        &["asr", "--file", wav_path.to_str().unwrap(), "--timeout-ms", "250"],
        &[
            ("SCARPA_TRANSCRIBE_BIN", &script_str),
            ("SCARPA_TRANSCRIBE_MODEL", &model_str),
        ],
        dir.path(),
        "asr-timeout",
    );
    assert_eq!(exit, 1, "stdout={stdout:?} stderr={stderr:?}");
    assert!(
        stderr.starts_with(&format!("scarpa-speech for {}: ", wav_path.display())),
        "stderr={stderr:?}"
    );
    assert!(
        stderr.contains("timed out: transcribe-cli did not finish within 250 ms"),
        "stderr={stderr:?}"
    );
    assert!(stdout.is_empty(), "stdout={stdout:?}");
    assert!(
        elapsed < Duration::from_secs(2),
        "CLI timeout should exit promptly (~250 ms + startup), took {elapsed:?}"
    );
    assert!(elapsed >= Duration::from_millis(200), "CLI returned before the timeout: {elapsed:?}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!marker.exists(), "timed-out CLI child was not killed");

    // Invalid env timeout is a typed Config error, exit 1.
    let o = run_env(
        &["asr", "--file", wav_path.to_str().unwrap()],
        &[
            ("SCARPA_TRANSCRIBE_BIN", &script_str),
            ("SCARPA_TRANSCRIBE_MODEL", &model_str),
            ("SCARPA_TRANSCRIBE_TIMEOUT_MS", "abc"),
        ],
    );
    assert_eq!(code(&o), 1);
    let e = err(&o);
    assert!(e.starts_with("scarpa-speech for asr: "), "stderr={e:?}");
    assert!(e.contains("SCARPA_TRANSCRIBE_TIMEOUT_MS must be a positive integer"), "stderr={e:?}");
}

#[test]
fn asr_real_transcribe_cli_if_env_configured() {
    let bin = std::env::var("SCARPA_TRANSCRIBE_BIN").ok().filter(|s| !s.trim().is_empty());
    let model = std::env::var("SCARPA_TRANSCRIBE_MODEL").ok().filter(|s| !s.trim().is_empty());
    let audio = std::env::var("SCARPA_TEST_AUDIO_WAV").ok().filter(|s| !s.trim().is_empty());
    let (Some(bin), Some(model), Some(audio)) = (bin, model, audio) else {
        println!("SKIP asr_real_transcribe_cli_if_env_configured: set SCARPA_TRANSCRIBE_BIN, SCARPA_TRANSCRIBE_MODEL and SCARPA_TEST_AUDIO_WAV");
        return;
    };
    // Explicit provider.
    let o = run_env(
        &["asr", "--file", &audio, "--provider", "transcribe"],
        &[("SCARPA_TRANSCRIBE_BIN", &bin), ("SCARPA_TRANSCRIBE_MODEL", &model)],
    );
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let text = out(&o);
    assert!(!text.trim().is_empty(), "empty transcript");
    assert!(!text.contains("text:"), "CLI must print only transcript text, got {text:?}");
    // Auto provider picks transcribe.cpp when both env vars are set.
    let o2 = run_env(
        &["asr", "--file", &audio],
        &[("SCARPA_TRANSCRIBE_BIN", &bin), ("SCARPA_TRANSCRIBE_MODEL", &model)],
    );
    assert_eq!(code(&o2), 0, "stderr={}", err(&o2));
    assert_eq!(out(&o2), text);
    println!("MEASURED asr cli: {text:?} (model {model})");
}

#[test]
fn cleanup_cli_styles_options_and_json() {
    let o = run(&["cleanup", "--text", "um, what time is it"]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    assert_eq!(out(&o), "What time is it?\n");

    let o = run(&["cleanup", "--style", "verbatim", "--show-raw", "--text", "  um , hi  "]);
    assert_eq!(code(&o), 0);
    assert_eq!(out(&o), "raw:   um , hi  \ncleaned:   um , hi  \n");

    let o = run(&["cleanup", "--style", "notes", "--text", "bullet point soffit new line girih"]);
    assert_eq!(code(&o), 0);
    assert_eq!(out(&o), "- Soffit\nGirih\n");

    let o = run(&["cleanup", "--style", "casual", "--text", "um, hello world"]);
    assert_eq!(out(&o), "Um, hello world\n");

    let o = run(&["cleanup", "--text", "at three p.m.", "--format-numbers"]);
    assert_eq!(out(&o), "At 3 p.m.\n");
    let o = run(&["cleanup", "--text", "at three p.m."]);
    assert_eq!(out(&o), "At three p.m.\n");
    let o = run(&["cleanup", "--text", "the the wall", "--collapse-restarts"]);
    assert_eq!(out(&o), "The wall.\n");
    let o = run(&["cleanup", "--text", "three p.m., actually four", "--resolve-self-corrections"]);
    assert_eq!(out(&o), "Four.\n");
    let o = run(&["cleanup", "--text", "two point four metres", "--format-numbers"]);
    assert_eq!(out(&o), "Two point four metres.\n");

    let o = run(&["cleanup", "--text", "um, what time is it", "--json"]);
    assert_eq!(code(&o), 0);
    let json: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(json["raw"], "um, what time is it");
    assert_eq!(json["cleaned"], "What time is it?");
    assert_eq!(json["style"], "polished");
    assert_eq!(json["removed_fillers"], 1);
    assert!(json["rules"].as_array().unwrap().iter().any(|r| r == "questions_repaired"));
}

#[test]
fn info_cli_human_and_json() {
    let o = run(&["info"]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let s = out(&o);
    let expected_version = format!("scarpa-speech {}", scarpa_speech::VERSION);
    for needle in [
        expected_version.as_str(),
        "asr providers:",
        "transcribe.cpp: not configured",
        "whisper:",
        "tts providers:",
        "mock: available",
        "models:",
        "dir:",
        "catalog: 10 models",
        "caps: ptt 60 s",
    ] {
        assert!(s.contains(needle), "info missing {needle:?}: {s}");
    }
    assert!(s.contains("system:"), "info: {s}");
    #[cfg(windows)]
    {
        assert!(s.contains("windows: available"), "info: {s}");
        assert!(s.contains("windows voices (") || s.contains("windows voices (0)"), "info: {s}");
        assert!(s.contains("system: unavailable"), "info: {s}");
    }

    let o = run(&["info", "--json"]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["schema"], "scarpa.speech.info/1");
    assert_eq!(j["platform"]["os"], std::env::consts::OS);
    assert_eq!(j["asr"]["transcribe_cpp"]["configured"], false);
    assert_eq!(j["asr"]["whisper"]["compiled"], cfg!(feature = "whisper"));
    assert_eq!(j["asr"]["mock"]["available"], true);
    assert_eq!(j["tts"]["mock"]["available"], true);
    assert_eq!(j["version"], scarpa_speech::VERSION);
    assert_eq!(j["target"], scarpa_speech::TARGET_TRIPLE);
    let sys = j["tts"]["system"].as_object().expect("tts.system object");
    assert_eq!(
        sys["platform_supported"],
        cfg!(any(target_os = "macos", target_os = "linux"))
    );
    assert!(sys["available"].is_boolean());
    assert!(sys["voices"].is_array());
    if cfg!(windows) {
        assert_eq!(sys["available"], false);
        assert!(sys["error"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(sys["default_voice"].is_null());
    }
    assert_eq!(j["caps"]["max_ptt_seconds"], 60);
    assert_eq!(j["caps"]["max_reply_audio_bytes"], 2_097_152);
    assert_eq!(j["caps"]["target_sample_rate"], 16_000);
    assert_eq!(j["timeouts"]["transcribe_ms"], 120_000);
    assert_eq!(j["timeouts"]["whisper_ms"], 120_000);
    assert_eq!(j["timeouts"]["tts_ms"], 30_000);
    assert_eq!(j["timeouts"]["download_idle_ms"], 30_000);
    assert_eq!(j["timeouts"]["download_poll_ms"], 200);
    assert_eq!(j["timeouts"]["download_response_ms"], 30_000);
    assert_eq!(j["models"]["catalog_count"], 10);
    assert!(j["models"]["dir"].is_string());
    #[cfg(windows)]
    {
        assert_eq!(j["tts"]["windows"]["available"], true, "info json: {j}");
        assert!(j["tts"]["windows"]["voices"].as_array().unwrap().len() >= 1);
        assert!(j["tts"]["windows"]["default_voice"]["display_name"].is_string());
    }

    // Configured fake transcribe paths show up (model_found false).
    let dir = tempdir().unwrap();
    let fake_bin = dir
        .path()
        .join(format!("cli{}", std::env::consts::EXE_SUFFIX));
    let fake_model = dir.path().join("m.gguf");
    fs::write(&fake_bin, b"x").unwrap();
    let o = run_env(
        &["info", "--json"],
        &[
            ("SCARPA_TRANSCRIBE_BIN", fake_bin.to_str().unwrap()),
            ("SCARPA_TRANSCRIBE_MODEL", fake_model.to_str().unwrap()),
            ("SCARPA_MODEL_DIR", dir.path().to_str().unwrap()),
        ],
    );
    assert_eq!(code(&o), 0);
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["asr"]["transcribe_cpp"]["configured"], true);
    assert_eq!(j["asr"]["transcribe_cpp"]["bin_found"], true);
    assert_eq!(j["asr"]["transcribe_cpp"]["model_found"], false);
    assert_eq!(j["models"]["dir"], dir.path().display().to_string());
}

#[test]
fn models_cli_list_status_remove_set_active_cancel() {
    let dir = tempdir().unwrap();
    let dir_str = dir.path().to_str().unwrap();
    let base = ["--models-dir", dir_str];

    // list --json
    let o = run(&["models", "list", "--json", base[0], base[1]]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["schema"], "scarpa.models/1");
    assert_eq!(j["models_dir"], dir.path().display().to_string());
    assert_eq!(j["active"], serde_json::Value::Null);
    assert_eq!(j["disk_used_bytes"], 0);
    let models = j["models"].as_array().unwrap();
    assert_eq!(models.len(), 10);
    for required in [
        "parakeet-unified-en-0.6b",
        "parakeet-tdt-0.6b-v3",
        "parakeet-ultra",
        "qwen3-asr-0.6b",
        "cohere-transcribe-2.0",
        "cohere-transcribe-03-2026",
        "nemotron-3.5-asr-streaming-0.6b",
        "whisper-large-v3-turbo",
        "whisper-small",
        "moonshine-tiny",
    ] {
        let m = models.iter().find(|m| m["id"] == required).unwrap_or_else(|| panic!("missing {required}"));
        assert_eq!(m["installed"], false);
        assert_eq!(m["active"], false);
        assert_eq!(m["verified"], true);
        assert!(m["url"].as_str().unwrap().starts_with("https://huggingface.co/handy-computer/"));
        assert!(m["sha256"].as_str().unwrap().len() == 64);
        assert!(m["licence"].as_str().unwrap().len() > 0);
    }

    // list (human)
    let o = run(&["models", "list", base[0], base[1]]);
    assert_eq!(code(&o), 0);
    let s = out(&o);
    assert!(s.contains("10 models in"), "{s}");
    assert!(s.contains("parakeet-ultra"), "{s}");
    assert!(s.contains("verified"), "{s}");
    assert!(s.contains("not installed"), "{s}");

    // status --json (empty)
    let o = run(&["models", "status", "--json", base[0], base[1]]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["schema"], "scarpa.models.status/1");
    assert_eq!(j["installed"].as_array().unwrap().len(), 0);
    assert_eq!(j["active"], serde_json::Value::Null);
    assert_eq!(j["disk_used_bytes"], 0);
    assert_eq!(j["catalog_models"], 10);
    assert_eq!(j["in_progress"].as_array().unwrap().len(), 0);

    // status (human, empty)
    let o = run(&["models", "status", base[0], base[1]]);
    assert_eq!(code(&o), 0);
    let s = out(&o);
    assert!(s.contains("installed: none"), "{s}");
    assert!(s.contains("active: none"), "{s}");
    assert!(s.contains("in progress: none"), "{s}");

    // Seed an installed fixture model (5-byte file + manifest entry).
    fs::write(dir.path().join("fixture.gguf"), b"12345").unwrap();
    let mut manifest = InstalledManifest::default();
    manifest.models.insert(
        "fixture-model".to_string(),
        InstalledModel {
            id: "fixture-model".to_string(),
            file: "fixture.gguf".to_string(),
            sha256: "a".repeat(64),
            size_bytes: 5,
            installed_at: "2027-01-01T00:00:00Z".to_string(),
            engine: "transcribe.cpp".to_string(),
            name: "Fixture".to_string(),
            source_url: "https://example.com/fixture.gguf".to_string(),
        },
    );
    manifest.save(dir.path()).unwrap();

    // set-active
    let o = run(&["models", "set-active", "fixture-model", base[0], base[1]]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let s = out(&o);
    assert!(s.contains("active model: fixture-model ->"), "{s}");
    assert!(s.contains("fixture.gguf"), "{s}");

    // status --json now shows installed + active + disk usage.
    let o = run(&["models", "status", "--json", base[0], base[1]]);
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["active"], "fixture-model");
    assert_eq!(j["active_path"], dir.path().join("fixture.gguf").display().to_string());
    let inst = &j["installed"][0];
    assert_eq!(inst["id"], "fixture-model");
    assert_eq!(inst["path"], dir.path().join("fixture.gguf").display().to_string());
    assert_eq!(inst["sha256"], "a".repeat(64));
    assert_eq!(inst["size_bytes"], 5);
    assert_eq!(inst["installed_at"], "2027-01-01T00:00:00Z");
    assert_eq!(inst["active"], true);
    assert_eq!(inst["in_catalog"], false);
    assert_eq!(inst["file_present"], true);
    assert!(j["disk_used_bytes"].as_u64().unwrap() >= 5);

    // list still shows 10 catalog models, all not installed (fixture is not in catalog).
    let o = run(&["models", "list", "--json", base[0], base[1]]);
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["active"], "fixture-model");
    assert!(j["models"].as_array().unwrap().iter().all(|m| m["installed"] == false));

    // cancel with no download in progress -> typed exit 1; with a .part -> marker, exit 0.
    let o = run(&["models", "cancel", "moonshine-tiny", base[0], base[1]]);
    assert_eq!(code(&o), 1);
    let e = err(&o);
    assert!(e.starts_with("scarpa-speech for models: "), "stderr={e:?}");
    assert!(e.contains("no download is in progress"), "stderr={e:?}");
    let part = part_path_for(dir.path(), "moonshine-tiny-Q8_0.gguf");
    fs::write(&part, b"partial").unwrap();
    let o = run(&["models", "cancel", "moonshine-tiny", base[0], base[1]]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    assert!(out(&o).contains("cancel requested for moonshine-tiny"));
    assert!(dir.path().join("moonshine-tiny-Q8_0.gguf.cancel").is_file());
    let o = run(&["models", "status", "--json", base[0], base[1]]);
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["in_progress"][0]["file"], "moonshine-tiny-Q8_0.gguf");
    assert_eq!(j["in_progress"][0]["part_bytes"], 7);

    // remove -> file gone, manifest entry gone, active cleared.
    let o = run(&["models", "remove", "fixture-model", base[0], base[1]]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let s = out(&o);
    assert!(s.contains("removed fixture-model (fixture.gguf, 5 bytes)"), "{s}");
    assert!(s.contains("active model cleared"), "{s}");
    assert!(!dir.path().join("fixture.gguf").exists());
    let o = run(&["models", "status", "--json", base[0], base[1]]);
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["installed"].as_array().unwrap().len(), 0);
    assert_eq!(j["active"], serde_json::Value::Null);

    // Typed errors exit 1.
    for (args, needle) in [
        (vec!["models", "remove", "fixture-model", base[0], base[1]], "not installed"),
        (vec!["models", "set-active", "fixture-model", base[0], base[1]], "not installed"),
        (vec!["models", "set-active", "moonshine-tiny", base[0], base[1]], "not installed"),
        (vec!["models", "download", "no-such-model", base[0], base[1]], "unknown model id"),
        (vec!["models", "cancel", "no-such-model", base[0], base[1]], "unknown model id"),
    ] {
        let o = run(&args);
        assert_eq!(code(&o), 1, "args {args:?} stderr={}", err(&o));
        let e = err(&o);
        assert!(e.starts_with("scarpa-speech for models: "), "args {args:?} stderr={e:?}");
        assert!(e.contains(needle), "args {args:?} stderr={e:?} missing {needle:?}");
        assert!(out(&o).is_empty());
    }

    // Corrupt manifest -> typed error naming installed.json, exit 1.
    fs::write(dir.path().join(INSTALLED_FILE), b"{broken").unwrap();
    let o = run(&["models", "status", "--json", base[0], base[1]]);
    assert_eq!(code(&o), 1);
    let e = err(&o);
    assert!(e.contains("installed.json"), "stderr={e:?}");
    assert!(e.contains("installed manifest is corrupt"), "stderr={e:?}");
}

#[test]
fn models_download_real_catalog_if_online_test_enabled() {
    if std::env::var("SCARPA_TEST_ONLINE_DOWNLOAD").ok().as_deref() != Some("1") {
        println!("SKIP models_download_real_catalog_if_online_test_enabled: set SCARPA_TEST_ONLINE_DOWNLOAD=1 to download moonshine-tiny (35 MB) from Hugging Face and verify its pinned sha256");
        return;
    }
    let dir = tempdir().unwrap();
    let dir_str = dir.path().to_str().unwrap();
    let o = run(&[
        "models",
        "download",
        "moonshine-tiny",
        "--json-progress",
        "--models-dir",
        dir_str,
    ]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let lines: Vec<serde_json::Value> = out(&o)
        .lines()
        .map(|l| serde_json::from_str(l).expect("each progress line is JSON"))
        .collect();
    assert_eq!(lines.first().unwrap()["event"], "start");
    assert_eq!(lines.first().unwrap()["id"], "moonshine-tiny");
    assert!(lines.iter().any(|l| l["event"] == "progress"));
    assert!(lines.iter().any(|l| l["event"] == "verifying"));
    let done = lines.last().unwrap();
    assert_eq!(done["event"], "done");
    assert_eq!(done["sha256"], "2fd348d7b38f97d309cc3ec6848f3f57f537b80244950f07d2637e463f95a3a1");
    assert_eq!(done["size_bytes"], 35_466_912);
    let path = dir.path().join("moonshine-tiny-Q8_0.gguf");
    assert!(path.is_file());

    let o = run(&["models", "set-active", "moonshine-tiny", "--models-dir", dir_str]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let o = run(&["models", "status", "--json", "--models-dir", dir_str]);
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["active"], "moonshine-tiny");
    let inst = &j["installed"][0];
    assert_eq!(inst["id"], "moonshine-tiny");
    assert_eq!(inst["in_catalog"], true);
    assert_eq!(inst["file_present"], true);
    assert_eq!(inst["sha256"], done["sha256"]);

    let o = run(&["models", "remove", "moonshine-tiny", "--models-dir", dir_str]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    assert!(!path.exists());
    println!("MEASURED online download: moonshine-tiny ok ({} progress lines / {} bytes)", lines.len(), done["size_bytes"]);
}

#[test]
fn models_status_reports_unusable_active_model_without_failing() {
    let dir = tempdir().unwrap();
    let dir_str = dir.path().to_str().unwrap().to_string();
    let base = ["--models-dir", dir_str.as_str()];
    let id = "moonshine-tiny";
    let filename = "moonshine-tiny-Q8_0.gguf";
    let model_path = dir.path().join(filename);
    let manifest_doc = |active: &str, models: serde_json::Value| {
        serde_json::json!({
            "schema": "scarpa.models/1",
            "active": active,
            "models": models
        })
        .to_string()
    };
    let entry = |id: &str, file: &str, size: u64, sha: &str| {
        serde_json::json!({
            "id": id,
            "file": file,
            "sha256": sha,
            "size_bytes": size,
            "installed_at": "2027-01-01T00:00:00Z",
            "engine": "transcribe.cpp",
            "name": "Fixture",
            "source_url": "https://huggingface.co/handy-computer/fixture"
        })
    };
    let sha = "b".repeat(64);

    // 1. Active model file missing: status exits 0, reports id + problem, file_present false.
    fs::write(
        dir.path().join(INSTALLED_FILE),
        manifest_doc(id, serde_json::json!({ id: entry(id, filename, 7, &sha) })),
    )
    .unwrap();
    let o = run(&["models", "status", "--json", base[0], base[1]]);
    assert_eq!(code(&o), 0, "status must not abort on a missing active file; stderr={}", err(&o));
    assert!(err(&o).is_empty(), "stderr={}", err(&o));
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["schema"], "scarpa.models.status/1");
    assert_eq!(j["active"], id);
    assert!(j["active_path"].is_null(), "unresolved active path must be null: {j}");
    let problem = j["active_problem"].as_str().expect("active_problem string");
    assert!(problem.contains("missing"), "active_problem={problem:?}");
    let installed = j["installed"].as_array().unwrap();
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0]["id"], id);
    assert_eq!(installed[0]["active"], true);
    assert_eq!(installed[0]["file_present"], false);
    // Human output is honest, not fatal.
    let human = run(&["models", "status", base[0], base[1]]);
    assert_eq!(code(&human), 0, "stderr={}", err(&human));
    assert!(err(&human).is_empty());
    let text = out(&human);
    assert!(text.contains("MISSING/size mismatch"), "{text}");
    assert!(text.contains("NOT usable"), "{text}");
    assert!(text.contains("missing"), "{text}");
    // Consistent with models list --json (same manifest state, exit 0).
    let list_o = run(&["models", "list", "--json", base[0], base[1]]);
    assert_eq!(code(&list_o), 0, "stderr={}", err(&list_o));
    let lj: serde_json::Value = serde_json::from_str(&out(&list_o)).unwrap();
    assert_eq!(lj["active"], id);
    let list_entry = lj["models"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap();
    assert_eq!(list_entry["active"], true);
    assert_eq!(list_entry["installed"], true);
    assert_eq!(list_entry["file_present"], false);

    // 2. Active model file size mismatch: same non-fatal, honest reporting.
    fs::write(&model_path, b"xy").unwrap(); // 2 bytes, manifest records 7
    let o = run(&["models", "status", "--json", base[0], base[1]]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["active"], id);
    assert!(j["active_path"].is_null());
    let problem = j["active_problem"].as_str().expect("active_problem string");
    assert!(problem.contains("size") && problem.contains('7'), "active_problem={problem:?}");
    assert_eq!(j["installed"][0]["file_present"], false);
    assert_eq!(j["installed"][0]["active"], true);
    let human = run(&["models", "status", base[0], base[1]]);
    assert_eq!(code(&human), 0, "stderr={}", err(&human));
    assert!(out(&human).contains("MISSING/size mismatch"), "{}", out(&human));

    // 3. File present with the recorded size: resolved active_path, null problem, present.
    fs::write(&model_path, b"1234567").unwrap();
    let o = run(&["models", "status", "--json", base[0], base[1]]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["active"], id);
    assert_eq!(j["active_path"], model_path.display().to_string());
    assert!(j["active_problem"].is_null(), "resolved active must have null problem: {j}");
    assert_eq!(j["installed"][0]["file_present"], true);
    let human = run(&["models", "status", base[0], base[1]]);
    assert_eq!(code(&human), 0);
    let text = out(&human);
    assert!(text.contains(&format!("active: {id} ({})", model_path.display())), "{text}");
    assert!(text.contains("file present"), "{text}");
    assert!(!text.contains("NOT usable"), "{text}");

    // 4. Manifest active id is not in the manifest at all: still status exit 0 + problem.
    fs::write(
        dir.path().join(INSTALLED_FILE),
        manifest_doc("ghost-model", serde_json::json!({})),
    )
    .unwrap();
    let o = run(&["models", "status", "--json", base[0], base[1]]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["active"], "ghost-model");
    assert!(j["active_path"].is_null());
    let problem = j["active_problem"].as_str().expect("active_problem string");
    assert!(problem.contains("not installed"), "active_problem={problem:?}");
    assert_eq!(j["installed"], serde_json::json!([]));
    let human = run(&["models", "status", base[0], base[1]]);
    assert_eq!(code(&human), 0, "stderr={}", err(&human));
    let text = out(&human);
    assert!(text.contains("NOT usable"), "{text}");
    assert!(text.contains("not installed"), "{text}");

    // 5. A corrupt manifest is still fatal for status (strictness kept).
    fs::write(dir.path().join(INSTALLED_FILE), "{broken").unwrap();
    let o = run(&["models", "status", "--json", base[0], base[1]]);
    assert_eq!(code(&o), 1);
    assert!(err(&o).contains("installed manifest is corrupt"), "stderr={}", err(&o));
}

#[test]
fn models_manifest_with_utf8_bom_is_accepted_without_weakening_strictness() {
    let dir = tempdir().unwrap();
    let dir_str = dir.path().to_str().unwrap().to_string();
    let base = ["--models-dir", dir_str.as_str()];
    let id = "moonshine-tiny";
    let filename = "moonshine-tiny-Q8_0.gguf";
    let content = b"GGUF123"; // 7 bytes
    fs::write(dir.path().join(filename), content).unwrap();
    let doc = serde_json::json!({
        "schema": "scarpa.models/1",
        "active": id,
        "models": {
            id: {
                "id": id,
                "file": filename,
                "sha256": "c".repeat(64),
                "size_bytes": content.len() as u64,
                "installed_at": "2027-01-01T00:00:00Z",
                "engine": "transcribe.cpp",
                "name": "Fixture",
                "source_url": "https://huggingface.co/handy-computer/fixture"
            }
        }
    })
    .to_string();
    let bom_bytes = [0xEFu8, 0xBB, 0xBF];

    // Valid manifest written with a leading UTF-8 BOM (e.g. Notepad/PowerShell UTF8).
    let mut with_bom = bom_bytes.to_vec();
    with_bom.extend_from_slice(doc.as_bytes());
    fs::write(dir.path().join(INSTALLED_FILE), &with_bom).unwrap();
    let o = run(&["models", "status", "--json", base[0], base[1]]);
    assert_eq!(code(&o), 0, "BOM manifest must be accepted; stderr={}", err(&o));
    assert!(err(&o).is_empty());
    let j: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(j["active"], id);
    assert_eq!(j["active_path"], dir.path().join(filename).display().to_string());
    assert!(j["active_problem"].is_null());
    assert_eq!(j["installed"].as_array().unwrap().len(), 1);
    assert_eq!(j["installed"][0]["id"], id);
    assert_eq!(j["installed"][0]["file_present"], true);
    let o = run(&["models", "list", "--json", base[0], base[1]]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let lj: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(lj["active"], id);
    let entry = lj["models"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap();
    assert_eq!(entry["installed"], true);
    assert_eq!(entry["file_present"], true);
    assert_eq!(entry["active"], true);
    let o = run_env(&["info", "--json"], &[("SCARPA_MODEL_DIR", &dir_str)]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let ij: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert!(ij["models"]["manifest_error"].is_null(), "{}", ij["models"]);
    assert_eq!(ij["models"]["installed_count"], 1);
    assert_eq!(ij["models"]["active"], id);

    // set-active rewrites the manifest atomically without a BOM (load still works).
    let o = run(&["models", "set-active", id, base[0], base[1]]);
    assert_eq!(code(&o), 0, "stderr={}", err(&o));
    let raw = fs::read(dir.path().join(INSTALLED_FILE)).unwrap();
    assert!(!raw.starts_with(&bom_bytes), "rewritten manifest must not carry a BOM");
    assert_eq!(raw.first(), Some(&b'{'));

    // Strictness is kept: BOM + corrupt, double BOM, BOM + wrong schema, stray text.
    for (bad, needle) in [
        {
            let mut v = bom_bytes.to_vec();
            v.extend_from_slice(b"{broken");
            (v, "installed manifest is corrupt")
        },
        {
            let mut v = bom_bytes.to_vec();
            v.extend_from_slice(&bom_bytes);
            v.extend_from_slice(doc.as_bytes());
            (v, "installed manifest is corrupt")
        },
        {
            let mut v = bom_bytes.to_vec();
            v.extend_from_slice(
                serde_json::json!({"schema":"scarpa.models/99","active":null,"models":{}})
                    .to_string()
                    .as_bytes(),
            );
            (v, "unsupported manifest schema")
        },
        {
            let mut v = b"x".to_vec();
            v.extend_from_slice(doc.as_bytes());
            (v, "installed manifest is corrupt")
        },
    ] {
        fs::write(dir.path().join(INSTALLED_FILE), &bad).unwrap();
        let o = run(&["models", "status", "--json", base[0], base[1]]);
        assert_eq!(code(&o), 1, "expected typed failure; stdout={}", out(&o));
        assert!(err(&o).contains(needle), "stderr={} missing {needle:?}", err(&o));
        assert!(out(&o).is_empty());
    }
}
