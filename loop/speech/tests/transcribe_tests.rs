//! transcribe.cpp provider tests: argument construction, typed errors, stdout parsing, and
//! an optional real-model integration run (skipped explicitly when env is not configured).

mod common;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use scarpa_speech::models::CancelToken;
use scarpa_speech::transcribe::{
    parse_transcribe_stdout, TranscribeCppAsr, DEFAULT_TRANSCRIBE_TIMEOUT_MS,
    MAX_CAPTURED_STREAM_BYTES, TRANSCRIBE_BIN_ENV, TRANSCRIBE_MODEL_ENV,
    TRANSCRIBE_VOCABULARY_ENV,
};
use scarpa_speech::{
    prepare_pcm16_16k, wav, AsrLanguage, AsrProvider, SpeechError, MAX_PTT_SAMPLES,
};
use tempfile::tempdir;

#[test]
fn parses_cli_stdout_text_line() {
    let stdout = "moonshine: weights memory-mapped: 32.3 MiB in CPU_Mapped\n  backend:    CPU\ntext: And so my fellow Americans.\n  realtime:   34x (321.3 ms for 11.0 s)\n";
    assert_eq!(
        parse_transcribe_stdout(stdout).as_deref(),
        Some("And so my fellow Americans.")
    );
    assert_eq!(parse_transcribe_stdout("text: (empty)\n").as_deref(), Some(""));
    assert_eq!(parse_transcribe_stdout("  text:   spaced out  \n").as_deref(), Some("spaced out"));
    assert_eq!(parse_transcribe_stdout("no text line here\n"), None);
    // First text line wins.
    assert_eq!(
        parse_transcribe_stdout("text: first\ntext: second\n").as_deref(),
        Some("first")
    );
}

#[test]
fn new_validates_binary_and_model_paths_typed() {
    let dir = tempdir().unwrap();
    let bin = dir.path().join(format!("transcribe-cli{}", std::env::consts::EXE_SUFFIX));
    let model = dir.path().join("model.gguf");
    std::fs::write(&bin, b"fake").unwrap();
    std::fs::write(&model, b"fake").unwrap();

    // Missing binary.
    let missing_bin = dir.path().join(format!("nope{}", std::env::consts::EXE_SUFFIX));
    match TranscribeCppAsr::new(&missing_bin, &model, AsrLanguage::Auto) {
        Err(SpeechError::Model { path, reason }) => {
            assert_eq!(path, missing_bin.display().to_string());
            assert!(reason.contains("transcribe-cli"));
        }
        other => panic!("expected Model error, got {:?}", other.err()),
    }
    // Missing model.
    let missing_model = dir.path().join("nope.gguf");
    match TranscribeCppAsr::new(&bin, &missing_model, AsrLanguage::English) {
        Err(SpeechError::Model { path, reason }) => {
            assert_eq!(path, missing_model.display().to_string());
            assert!(reason.contains("GGUF"));
        }
        other => panic!("expected Model error, got {:?}", other.err()),
    }
    // Directory is not a file.
    assert!(matches!(
        TranscribeCppAsr::new(dir.path(), &model, AsrLanguage::Auto),
        Err(SpeechError::Model { .. })
    ));
    // Valid construction.
    let provider = TranscribeCppAsr::new(&bin, &model, AsrLanguage::Chinese)
        .unwrap()
        .with_vocabulary(["archivolt", " girih ", ""])
        .with_threads(4);
    assert_eq!(provider.language(), AsrLanguage::Chinese);
    assert_eq!(provider.model(), model.as_path());
    assert_eq!(provider.bin(), bin.as_path());
}

#[test]
fn args_match_cli_contract() {
    let dir = tempdir().unwrap();
    let bin = dir.path().join(format!("transcribe-cli{}", std::env::consts::EXE_SUFFIX));
    let model = dir.path().join("model.gguf");
    std::fs::write(&bin, b"fake").unwrap();
    std::fs::write(&model, b"fake").unwrap();
    let wav = dir.path().join("in.wav");

    let plain = TranscribeCppAsr::new(&bin, &model, AsrLanguage::Auto).unwrap();
    let args: Vec<String> = plain
        .args_for(&wav)
        .iter()
        .map(|a| a.to_string_lossy().to_string())
        .collect();
    assert_eq!(args[0], "-q");
    assert_eq!(args[1], "-m");
    assert_eq!(args[2], model.display().to_string());
    assert!(!args.iter().any(|a| a == "-l"), "auto must not pass a language hint");
    assert_eq!(args.last().unwrap(), &wav.display().to_string());

    let zh = TranscribeCppAsr::new(&bin, &model, AsrLanguage::Chinese)
        .unwrap()
        .with_vocabulary(["soffit", "mullion"])
        .with_threads(6);
    let args: Vec<String> = zh
        .args_for(&wav)
        .iter()
        .map(|a| a.to_string_lossy().to_string())
        .collect();
    let l = args.iter().position(|a| a == "-l").unwrap();
    assert_eq!(args[l + 1], "zh");
    let v = args.iter().position(|a| a == "--vocabulary").unwrap();
    assert_eq!(args[v + 1], "soffit,mullion");
    let t = args.iter().position(|a| a == "--threads").unwrap();
    assert_eq!(args[t + 1], "6");
    assert_eq!(args.last().unwrap(), &wav.display().to_string());
}

#[test]
fn input_bounds_are_checked_before_spawning_anything() {
    ensure_private_temp();
    // Takes the temp-dir guard: the fake-binary call below creates and drops a transient
    // temp WAV, which must not race another test's leak snapshot.
    let _guard = TEMP_GUARD.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempdir().unwrap();
    let bin = dir.path().join(format!("does-not-exist{}", std::env::consts::EXE_SUFFIX));
    let model = dir.path().join("model.gguf");
    std::fs::write(&model, b"fake").unwrap();
    // Construct a provider whose bin exists (temp file) so bounds are reached before spawn.
    let fake_bin = dir.path().join(format!("bin{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(&fake_bin, b"not an executable").unwrap();
    let provider = TranscribeCppAsr::new(&fake_bin, &model, AsrLanguage::Auto).unwrap();
    assert!(matches!(
        provider.transcribe(&[]),
        Err(SpeechError::Audio(_))
    ));
    let too_long = vec![0i16; MAX_PTT_SAMPLES + 1];
    match provider.transcribe(&too_long) {
        Err(SpeechError::Limit { limit, got, .. }) => {
            assert_eq!(limit, MAX_PTT_SAMPLES);
            assert_eq!(got, MAX_PTT_SAMPLES + 1);
        }
        other => panic!("expected Limit error, got {:?}", other.err()),
    }
    // A non-executable "binary" fails as a typed Io error naming the binary path
    // (on Windows CreateProcess rejects a non-PE file; on Unix it is not executable).
    match provider.transcribe(&[0i16; 160]) {
        Err(SpeechError::Io { path, .. }) => {
            assert_eq!(path, fake_bin.display().to_string());
        }
        other => panic!("expected Io error for a fake binary, got {:?}", other.err()),
    }
    let _ = bin;
}

#[test]
fn real_transcribe_model_if_configured() {
    ensure_private_temp();
    let _guard = TEMP_GUARD.lock().unwrap_or_else(|e| e.into_inner());
    let bin = std::env::var(TRANSCRIBE_BIN_ENV).ok().filter(|s| !s.trim().is_empty());
    let model = std::env::var(TRANSCRIBE_MODEL_ENV).ok().filter(|s| !s.trim().is_empty());
    let audio = std::env::var("SCARPA_TEST_AUDIO_WAV").ok().filter(|s| !s.trim().is_empty());
    let (Some(bin), Some(model), Some(audio)) = (bin, model, audio) else {
        println!(
            "SKIP real_transcribe_model_if_configured: set {TRANSCRIBE_BIN_ENV}, {TRANSCRIBE_MODEL_ENV} and SCARPA_TEST_AUDIO_WAV to run a real transcribe.cpp transcription"
        );
        return;
    };
    let vocab = std::env::var(TRANSCRIBE_VOCABULARY_ENV).ok();
    let mut provider = TranscribeCppAsr::new(&bin, &model, AsrLanguage::Auto)
        .expect("configured transcribe.cpp provider must construct");
    if let Some(v) = vocab {
        provider = provider.with_vocabulary(v.split(',').map(|s| s.trim().to_string()));
    }
    let wav_audio = wav::read_wav(Path::new(&audio)).expect("test WAV readable");
    let pcm = prepare_pcm16_16k(&wav_audio, None).expect("test WAV converts to 16 kHz mono");
    let start = std::time::Instant::now();
    let transcript = provider.transcribe(&pcm).expect("real transcribe.cpp transcription");
    let elapsed_ms = start.elapsed().as_millis();
    assert_eq!(transcript.duration_ms, pcm.len() as u64 * 1000 / 16_000);
    assert!(!transcript.text.trim().is_empty(), "real model returned empty text");
    assert!(transcript.language.is_none(), "auto language is not reported by the CLI parser");
    println!(
        "MEASURED transcribe.cpp: model={} audio={} samples ({:.2} s) -> {:?} in {} ms",
        model,
        pcm.len(),
        pcm.len() as f64 / 16_000.0,
        transcript.text,
        elapsed_ms
    );
    // Explicit language is passed as `-l` and reported in the transcript. English is used
    // because the tiny English model rejects a `zh` hint with a typed Recognition error
    // ("run: unsupported language"), which is honest engine behaviour.
    let en = TranscribeCppAsr::new(&bin, &model, AsrLanguage::English)
        .unwrap()
        .transcribe(&pcm[..pcm.len().min(16_000 * 4)])
        .expect("short transcription with English language hint");
    assert_eq!(en.language.as_deref(), Some("en"));
}

// ---------------------------------------------------------------------------
// Bounded subprocess: timeout, cancellation, bounded pipes, argv safety, temp cleanup
// ---------------------------------------------------------------------------

/// Tests that snapshot the shared OS temp directory for leaked `scarpa-speech-asr-*.wav`
/// files take this lock so parallel tests in this binary cannot race the snapshot.
static TEMP_GUARD: std::sync::Mutex<()> = std::sync::Mutex::new(());
static ISOLATE_TEMP: std::sync::Once = std::sync::Once::new();

/// Point this test process's temp directory (`TMP`/`TEMP`/`TMPDIR`) at a private subfolder
/// so transient `scarpa-speech-asr-*.wav` files from these tests never appear in the shared
/// OS temp directory (where other test binaries / external processes snapshot for leaks)
/// and external temp activity cannot pollute our own leak snapshots. Only this process's
/// env is changed; spawned children inherit the private temp dir.
fn ensure_private_temp() {
    ISOLATE_TEMP.call_once(|| {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "scarpa-speech-transcribe-tests-{}-{:x}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&base).expect("create private test temp dir");
        for key in ["TMP", "TEMP", "TMPDIR"] {
            std::env::set_var(key, &base);
        }
    });
}

fn fake_model(dir: &Path) -> std::path::PathBuf {
    let model = dir.join("model.gguf");
    fs::write(&model, b"fake").unwrap();
    model
}

fn new_temp_asr_files(before: &[String]) -> Vec<String> {
    common::temp_asr_files()
        .into_iter()
        .filter(|n| !before.contains(n))
        .collect()
}

#[test]
fn timeout_is_configurable_and_zero_resets_default() {
    let dir = tempdir().unwrap();
    let model = fake_model(dir.path());
    let bin = common::echo_args_script(dir.path(), "echo");
    let base = TranscribeCppAsr::new(&bin, &model, AsrLanguage::Auto).unwrap();
    assert_eq!(base.timeout_ms(), DEFAULT_TRANSCRIBE_TIMEOUT_MS);
    assert_eq!(base.clone().with_timeout_ms(500).timeout_ms(), 500);
    assert_eq!(base.clone().with_timeout_ms(0).timeout_ms(), DEFAULT_TRANSCRIBE_TIMEOUT_MS);
    assert_eq!(
        base.clone().with_timeout_ms(500).with_timeout_ms(0).timeout_ms(),
        DEFAULT_TRANSCRIBE_TIMEOUT_MS
    );
    assert_eq!(
        base.with_timeout(Duration::from_millis(750)).timeout_ms(),
        750
    );
}

#[test]
fn timeout_kills_slow_child_reaps_and_cleans_temp_wav() {
    ensure_private_temp();
    let _guard = TEMP_GUARD.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempdir().unwrap();
    let marker = dir.path().join("finished-timeout.txt");
    let script = common::slow_script(dir.path(), "slowtimeout", 3, &marker);
    let model = fake_model(dir.path());
    let provider = TranscribeCppAsr::new(&script, &model, AsrLanguage::Auto)
        .unwrap()
        .with_timeout_ms(250);
    let before = common::temp_asr_files();
    let start = Instant::now();
    let err = provider.transcribe(&vec![0i16; 1600]).unwrap_err();
    let elapsed = start.elapsed();
    match err {
        SpeechError::Timeout(reason) => {
            assert!(reason.contains("did not finish within 250 ms"), "{reason}");
            assert!(reason.contains("killed"), "{reason}");
        }
        other => panic!("expected Timeout error, got {other:?}"),
    }
    assert!(elapsed < Duration::from_secs(3), "timeout returned after {elapsed:?}");
    assert!(elapsed >= Duration::from_millis(200), "returned before the timeout: {elapsed:?}");
    // The direct child was killed: it never reaches the line that writes the marker.
    std::thread::sleep(Duration::from_millis(300));
    assert!(!marker.exists(), "timed-out child finished and wrote its marker");
    let leaked = new_temp_asr_files(&before);
    assert!(leaked.is_empty(), "temp WAVs leaked after timeout: {leaked:?}");
    // The provider is not poisoned: a second call times out typed again (no stuck state).
    let err2 = provider.transcribe(&vec![0i16; 1600]).unwrap_err();
    assert!(matches!(err2, SpeechError::Timeout(_)));
    let leaked = new_temp_asr_files(&before);
    assert!(leaked.is_empty(), "temp WAVs leaked after second timeout: {leaked:?}");
    assert!(!marker.exists());
}

#[test]
fn cancel_token_kills_slow_child_promptly_and_cleans_up() {
    ensure_private_temp();
    let _guard = TEMP_GUARD.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempdir().unwrap();
    let marker = dir.path().join("finished-cancel.txt");
    let script = common::slow_script(dir.path(), "slowcancel", 3, &marker);
    let model = fake_model(dir.path());
    let cancel = CancelToken::new();
    let provider = TranscribeCppAsr::new(&script, &model, AsrLanguage::Auto)
        .unwrap()
        .with_timeout_ms(10_000)
        .with_cancel_token(cancel.clone());
    let before = common::temp_asr_files();
    let handle = std::thread::spawn(move || {
        let start = Instant::now();
        let result = provider.transcribe(&vec![0i16; 1600]);
        (result, start.elapsed())
    });
    // Let the child start and block, then cancel.
    std::thread::sleep(Duration::from_millis(200));
    let cancel_at = Instant::now();
    cancel.cancel();
    let (result, total_elapsed) = handle.join().unwrap();
    let cancel_latency = cancel_at.elapsed();
    match result {
        Err(SpeechError::Cancelled(reason)) => {
            assert!(reason.contains("cancelled after"), "{reason}");
            assert!(reason.contains("killed"), "{reason}");
        }
        other => panic!("expected Cancelled error, got {other:?}"),
    }
    assert!(
        cancel_latency < Duration::from_secs(2),
        "cancel took {cancel_latency:?} to stop the child (timeout was 10 s)"
    );
    assert!(total_elapsed < Duration::from_secs(4), "total {total_elapsed:?}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!marker.exists(), "cancelled child was not killed before finishing");
    let leaked = new_temp_asr_files(&before);
    assert!(leaked.is_empty(), "temp WAVs leaked after cancel: {leaked:?}");
}

#[test]
fn pre_cancelled_token_never_spawns_the_child() {
    ensure_private_temp();
    let _guard = TEMP_GUARD.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempdir().unwrap();
    let marker = dir.path().join("finished-precancel.txt");
    let script = common::slow_script(dir.path(), "slowpre", 1, &marker);
    let model = fake_model(dir.path());
    let cancel = CancelToken::new();
    cancel.cancel();
    let provider = TranscribeCppAsr::new(&script, &model, AsrLanguage::Auto)
        .unwrap()
        .with_cancel_token(cancel.clone());
    let before = common::temp_asr_files();
    let start = Instant::now();
    let err = provider.transcribe(&vec![0i16; 1600]).unwrap_err();
    match err {
        SpeechError::Cancelled(reason) => {
            assert!(reason.contains("before transcribe-cli was started"), "{reason}")
        }
        other => panic!("expected Cancelled error, got {other:?}"),
    }
    assert!(start.elapsed() < Duration::from_millis(500));
    std::thread::sleep(Duration::from_millis(1200));
    assert!(!marker.exists(), "child must not have been spawned");
    assert!(new_temp_asr_files(&before).is_empty());
    // A reset token allows a fresh call (the echo helper instead of the slow one).
    let echo = common::echo_args_script(dir.path(), "echo-pre");
    let ok = TranscribeCppAsr::new(&echo, &model, AsrLanguage::Auto)
        .unwrap()
        .with_cancel_token(cancel.clone());
    cancel.reset();
    assert!(ok.transcribe(&[0i16; 160]).is_ok());
}

#[test]
fn child_stdout_and_stderr_are_capped_and_drained() {
    ensure_private_temp();
    let _guard = TEMP_GUARD.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempdir().unwrap();
    let model = fake_model(dir.path());
    // 300 KB on each stream with the text line first: bounded capture keeps the text and
    // drains the rest so the child never blocks on a full pipe.
    let script = common::output_script(
        dir.path(),
        "chatty",
        Some("text: hello from helper"),
        300_000,
        300_000,
    );
    let provider = TranscribeCppAsr::new(&script, &model, AsrLanguage::Auto)
        .unwrap()
        .with_timeout_ms(10_000);
    let before = common::temp_asr_files();
    let start = Instant::now();
    let transcript = provider.transcribe(&[0i16; 160]).expect("chatty child still succeeds");
    assert_eq!(transcript.text, "hello from helper");
    assert!(start.elapsed() < Duration::from_secs(8), "draining took {:?}", start.elapsed());
    assert!(new_temp_asr_files(&before).is_empty());

    // No `text:` line: the huge stdout is truncated to MAX_CAPTURED_STREAM_BYTES and the
    // typed error stays small (bounded tail, not the full 300 KB).
    let script2 = common::output_script(dir.path(), "nottext", None, 300_000, 0);
    let provider2 = TranscribeCppAsr::new(&script2, &model, AsrLanguage::Auto)
        .unwrap()
        .with_timeout_ms(10_000);
    let err = provider2.transcribe(&[0i16; 160]).unwrap_err();
    match err {
        SpeechError::Recognition(reason) => {
            assert!(reason.contains("no `text:` line"), "{reason}");
            assert!(
                reason.contains(&format!(
                    "stdout truncated to the first {MAX_CAPTURED_STREAM_BYTES} bytes"
                )),
                "reason: {reason}"
            );
            assert!(
                reason.chars().count() < 1500,
                "error message should stay bounded, got {} chars",
                reason.chars().count()
            );
        }
        other => panic!("expected Recognition error, got {other:?}"),
    }
    assert!(new_temp_asr_files(&before).is_empty());
}

#[test]
fn failing_child_is_typed_and_leaves_no_temp_wav() {
    ensure_private_temp();
    let _guard = TEMP_GUARD.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempdir().unwrap();
    let model = fake_model(dir.path());
    let script = common::failing_script(dir.path(), "failing");
    let provider = TranscribeCppAsr::new(&script, &model, AsrLanguage::Auto).unwrap();
    let before = common::temp_asr_files();
    let err = provider.transcribe(&[0i16; 160]).unwrap_err();
    match err {
        SpeechError::Recognition(reason) => {
            assert!(reason.contains("exit code 3"), "{reason}");
            assert!(reason.contains("boom"), "{reason}");
        }
        other => panic!("expected Recognition error, got {other:?}"),
    }
    assert!(new_temp_asr_files(&before).is_empty());
}

#[test]
fn argv_with_spaces_quotes_and_shell_metacharacters_is_passed_safely() {
    ensure_private_temp();
    let _guard = TEMP_GUARD.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempdir().unwrap();
    // Directory/model names contain spaces, parentheses, '&', single quotes and a would-be
    // shell injection payload; vocabulary contains a space and '&'.
    let sub = dir.path().join("dir with space & (paren)");
    fs::create_dir_all(&sub).unwrap();
    let model = sub.join("m & echo PWNED & q.gguf");
    fs::write(&model, b"fake").unwrap();
    let script = common::echo_args_script(&sub, "echo args");
    let provider = TranscribeCppAsr::new(&script, &model, AsrLanguage::Auto)
        .unwrap()
        .with_vocabulary(["archivolt", "soffit & girih"])
        .with_threads(2)
        .with_timeout_ms(5_000);
    let before = common::temp_asr_files();
    let transcript = provider.transcribe(&[0i16; 160]).expect("script must run");
    let text = transcript.text;
    // Vocabulary terms arrive as one comma-joined argument, model path and WAV path intact.
    assert!(
        text.contains("archivolt,soffit & girih"),
        "vocabulary argument mangled: {text:?}"
    );
    assert!(text.contains("dir with space & (paren)"), "model path mangled: {text:?}");
    assert!(text.contains("m & echo PWNED & q.gguf"), "model filename mangled: {text:?}");
    assert!(text.contains("--threads"), "threads flag missing: {text:?}");
    assert!(text.contains("scarpa-speech-asr-"), "temp WAV argument missing: {text:?}");
    // Shell metacharacters stayed inside arguments: the injected `echo PWNED` never ran.
    assert!(
        !text.lines().any(|line| line.trim() == "PWNED"),
        "shell metacharacters were interpreted: {text:?}"
    );
    assert!(new_temp_asr_files(&before).is_empty());
}
