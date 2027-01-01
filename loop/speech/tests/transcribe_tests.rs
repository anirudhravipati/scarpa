//! transcribe.cpp provider tests: argument construction, typed errors, stdout parsing, and
//! an optional real-model integration run (skipped explicitly when env is not configured).

use std::path::Path;

use scarpa_speech::transcribe::{
    parse_transcribe_stdout, TranscribeCppAsr, TRANSCRIBE_BIN_ENV, TRANSCRIBE_MODEL_ENV,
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
    let bin = dir.path().join("transcribe-cli.exe");
    let model = dir.path().join("model.gguf");
    std::fs::write(&bin, b"fake").unwrap();
    std::fs::write(&model, b"fake").unwrap();

    // Missing binary.
    let missing_bin = dir.path().join("nope.exe");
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
    let bin = dir.path().join("transcribe-cli.exe");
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
    let dir = tempdir().unwrap();
    let bin = dir.path().join("does-not-exist.exe");
    let model = dir.path().join("model.gguf");
    std::fs::write(&model, b"fake").unwrap();
    // Construct a provider whose bin exists (temp file) so bounds are reached before spawn.
    let fake_bin = dir.path().join("bin.exe");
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
