//! WhisperAsr tests: model-missing typed error, feature gate behaviour, optional real-model
//! transcription when `--features whisper` is compiled and env is configured.

use scarpa_speech::models::CancelToken;
use scarpa_speech::whisper::{WhisperAsr, DEFAULT_WHISPER_TIMEOUT_MS, WHISPER_MODEL_ENV};
use scarpa_speech::{AsrLanguage, AsrProvider, SpeechError};
use tempfile::tempdir;

#[test]
fn missing_model_file_is_a_typed_model_error_in_every_build() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("ggml-base.bin");
    match WhisperAsr::from_model_path(&missing, AsrLanguage::Auto) {
        Err(SpeechError::Model { path, reason }) => {
            assert_eq!(path, missing.display().to_string());
            assert!(reason.contains("not found"));
            assert!(reason.contains("no model is bundled"));
        }
        other => panic!("expected typed Model error, got {:?}", other.err()),
    }
    assert!(matches!(
        WhisperAsr::from_model_path(dir.path(), AsrLanguage::English),
        Err(SpeechError::Model { .. })
    ));
}

#[test]
fn existing_but_invalid_model_file_is_typed() {
    let dir = tempdir().unwrap();
    let junk = dir.path().join("junk.bin");
    std::fs::write(&junk, b"this is not a whisper model").unwrap();
    let result = WhisperAsr::from_model_path(&junk, AsrLanguage::English);
    if WhisperAsr::feature_compiled() {
        // whisper.cpp fails to load junk -> typed Model error naming the path.
        match result {
            Err(SpeechError::Model { path, reason }) => {
                assert_eq!(path, junk.display().to_string());
                assert!(reason.contains("could not load"));
            }
            other => panic!("expected Model load error, got {:?}", other.map(|_| ())),
        }
    } else {
        // Feature not compiled: existence is validated first, then Unsupported.
        match result {
            Err(SpeechError::Unsupported(reason)) => {
                assert!(reason.contains("--features whisper"), "reason: {reason}");
            }
            other => panic!("expected Unsupported, got {:?}", other.map(|_| ())),
        }
    }
}

#[test]
fn feature_flag_is_reported() {
    // Documents which build this test binary is: default build => false; `--features whisper` => true.
    if WhisperAsr::feature_compiled() {
        println!("whisper feature: compiled");
    } else {
        println!("whisper feature: not compiled (default build)");
    }
    assert_eq!(WhisperAsr::feature_compiled(), cfg!(feature = "whisper"));
}

#[test]
fn real_whisper_model_if_configured() {
    let model = std::env::var(WHISPER_MODEL_ENV).ok().filter(|s| !s.trim().is_empty());
    let audio = std::env::var("SCARPA_TEST_AUDIO_WAV").ok().filter(|s| !s.trim().is_empty());
    let (Some(model), Some(audio)) = (model, audio) else {
        println!(
            "SKIP real_whisper_model_if_configured: set {WHISPER_MODEL_ENV} and SCARPA_TEST_AUDIO_WAV (with --features whisper) to run a real whisper.cpp transcription"
        );
        return;
    };
    if !WhisperAsr::feature_compiled() {
        println!("SKIP real_whisper_model_if_configured: build with --features whisper to enable WhisperAsr");
        // Even without the feature, the missing/configured model path is still validated first.
        let err = WhisperAsr::from_model_path(&model, AsrLanguage::English).unwrap_err();
        assert!(matches!(err, SpeechError::Unsupported(_) | SpeechError::Model { .. }));
        return;
    }
    let provider = WhisperAsr::from_model_path(&model, AsrLanguage::English).expect("load whisper model");
    assert!(provider.model_path().is_file());
    assert_eq!(provider.language(), AsrLanguage::English);
    // Bounds checked before inference.
    assert!(matches!(provider.transcribe(&[]), Err(SpeechError::Audio(_))));
    let audio = scarpa_speech::wav::read_wav(std::path::Path::new(&audio)).expect("test WAV");
    let pcm = scarpa_speech::prepare_pcm16_16k(&audio, None).expect("convert test WAV");
    let start = std::time::Instant::now();
    let transcript = provider.transcribe(&pcm).expect("real whisper.cpp transcription");
    let elapsed_ms = start.elapsed().as_millis();
    assert!(!transcript.text.trim().is_empty(), "whisper returned empty text");
    assert_eq!(transcript.language.as_deref(), Some("en"));
    println!(
        "MEASURED whisper.cpp: audio={:.2} s -> {:?} in {} ms",
        pcm.len() as f64 / 16_000.0,
        transcript.text,
        elapsed_ms
    );

    // Default timeout and builder behaviour.
    let base = WhisperAsr::from_model_path(&model, AsrLanguage::English).unwrap();
    assert_eq!(base.timeout_ms(), DEFAULT_WHISPER_TIMEOUT_MS);
    let base = base.with_timeout_ms(500);
    assert_eq!(base.timeout_ms(), 500);
    assert_eq!(base.with_timeout_ms(0).timeout_ms(), DEFAULT_WHISPER_TIMEOUT_MS);

    // Bounded wait: with a 1 ms timeout the call returns typed Timeout promptly even though
    // whisper.cpp cannot be interrupted (the detached worker finishes in the background).
    let impatient = WhisperAsr::from_model_path(&model, AsrLanguage::English)
        .unwrap()
        .with_timeout_ms(1);
    let start = std::time::Instant::now();
    let err = impatient.transcribe(&pcm).expect_err("1 ms timeout must expire");
    let waited = start.elapsed();
    match err {
        SpeechError::Timeout(reason) => {
            assert!(reason.contains("did not finish within 1 ms"), "{reason}");
            assert!(reason.contains("cannot be interrupted"), "{reason}");
        }
        other => panic!("expected Timeout error, got {other:?}"),
    }
    assert!(waited < std::time::Duration::from_secs(1), "timeout wait took {waited:?}");

    // Pre-cancelled token returns Cancelled before any worker is spawned.
    let cancel = CancelToken::new();
    cancel.cancel();
    let pre = WhisperAsr::from_model_path(&model, AsrLanguage::English)
        .unwrap()
        .with_cancel_token(cancel);
    let start = std::time::Instant::now();
    match pre.transcribe(&pcm) {
        Err(SpeechError::Cancelled(reason)) => {
            assert!(reason.contains("before it started"), "{reason}")
        }
        other => panic!("expected Cancelled error, got {other:?}"),
    }
    assert!(start.elapsed() < std::time::Duration::from_millis(100));
}
