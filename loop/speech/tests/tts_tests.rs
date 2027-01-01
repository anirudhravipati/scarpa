//! Windows TTS tests: real voice enumeration + real PCM16 16 kHz mono synthesis on this
//! host; voice-selection unit tests; typed error cases.
//!
//! These are NOT mocked: `windows_tts_synthesizes_non_empty_valid_pcm` calls the real
//! `Windows.Media.SpeechSynthesis` API through WinRT and requires a non-empty, non-silent
//! 16 kHz mono PCM result. If a host has no TTS voices at all, the voice tests fail with a
//! clear message (no fake pass); synthesis itself needs no audio output device.

use std::time::{Duration, Instant};

use scarpa_speech::models::CancelToken;
use scarpa_speech::{
    check_reply_pcm, select_voice, SpeechError, TtsProvider, VoiceInfo, WindowsTts,
    DEFAULT_TTS_TIMEOUT_MS, MAX_REPLY_SAMPLES_16K,
};

fn fake_voices() -> Vec<VoiceInfo> {
    vec![
        VoiceInfo {
            id: "{id-zira}".to_string(),
            display_name: "Microsoft Zira Desktop".to_string(),
            language: "en-US".to_string(),
            gender: "female".to_string(),
            is_default: true,
        },
        VoiceInfo {
            id: "{id-david}".to_string(),
            display_name: "Microsoft David Desktop".to_string(),
            language: "en-US".to_string(),
            gender: "male".to_string(),
            is_default: false,
        },
        VoiceInfo {
            id: "{id-huihui}".to_string(),
            display_name: "Microsoft Huihui Desktop".to_string(),
            language: "zh-CN".to_string(),
            gender: "female".to_string(),
            is_default: false,
        },
    ]
}

#[test]
fn select_voice_matches_id_name_and_unique_substring() {
    let voices = fake_voices();
    assert_eq!(select_voice(&voices, "{id-david}").unwrap().display_name, "Microsoft David Desktop");
    assert_eq!(select_voice(&voices, "microsoft huihui desktop").unwrap().id, "{id-huihui}");
    assert_eq!(select_voice(&voices, "Zira").unwrap().id, "{id-zira}");
    assert_eq!(select_voice(&voices, "  zira  ").unwrap().id, "{id-zira}");
}

#[test]
fn select_voice_reports_missing_empty_and_ambiguous_typed() {
    let voices = fake_voices();
    match select_voice(&voices, "Nonexistent") {
        Err(SpeechError::Config(r)) => assert!(r.contains("not found") && r.contains("Zira")),
        other => panic!("expected Config error, got {other:?}"),
    }
    assert!(matches!(select_voice(&voices, "  "), Err(SpeechError::Config(_))));
    match select_voice(&voices, "Microsoft") {
        Err(SpeechError::Config(r)) => assert!(r.contains("ambiguous")),
        other => panic!("expected ambiguous Config error, got {other:?}"),
    }
    assert!(matches!(select_voice(&[], "Zira"), Err(SpeechError::Config(_))));
}

#[cfg(windows)]
#[test]
fn windows_tts_lists_real_voices_and_default() {
    let voices = WindowsTts::voices().expect("Windows TTS voice enumeration must work on this host");
    assert!(!voices.is_empty(), "no Windows TTS voices installed");
    let defaults: Vec<_> = voices.iter().filter(|v| v.is_default).collect();
    assert_eq!(defaults.len(), 1, "exactly one default voice expected");
    let default = WindowsTts::default_voice().expect("default voice");
    assert!(default.is_default);
    assert_eq!(default.id, defaults[0].id);
    for v in &voices {
        assert!(!v.id.is_empty());
        assert!(!v.display_name.is_empty());
        assert!(!v.language.is_empty(), "voice {} has no language", v.display_name);
        assert!(matches!(v.gender.as_str(), "male" | "female" | "unknown"));
        assert!(v.label().contains(&v.display_name));
    }
    println!(
        "Windows voices ({}): {}",
        voices.len(),
        voices
            .iter()
            .map(|v| format!("{}{}", if v.is_default { "*" } else { "" }, v.label()))
            .collect::<Vec<_>>()
            .join("; ")
    );
}

#[cfg(windows)]
#[test]
fn windows_tts_synthesizes_non_empty_valid_pcm() {
    let tts = WindowsTts::new().expect("Windows TTS default provider");
    let text = "Hello architect. The soffit is two point four metres.";
    let start = std::time::Instant::now();
    let audio = tts.synthesize(text).expect("real Windows TTS synthesis must succeed");
    let elapsed_ms = start.elapsed().as_millis();
    assert_eq!(audio.sample_rate, 16_000, "must output 16 kHz PCM");
    assert_eq!(audio.channels, 1, "must output mono PCM");
    assert!(!audio.pcm16.is_empty(), "synthesis returned no PCM");
    check_reply_pcm(&audio).expect("valid reply PCM under the 2 MiB cap");
    assert!(audio.pcm16.len() <= MAX_REPLY_SAMPLES_16K);
    // Real speech is not silence: require meaningful energy.
    let non_zero = audio.pcm16.iter().filter(|&&s| s != 0).count();
    assert!(non_zero > audio.pcm16.len() / 2, "PCM is mostly zeros ({non_zero} non-zero of {})", audio.pcm16.len());
    let mean_sq: f64 = audio
        .pcm16
        .iter()
        .map(|&s| (s as f64) * (s as f64))
        .sum::<f64>()
        / audio.pcm16.len() as f64;
    let rms = mean_sq.sqrt();
    assert!(rms > 200.0, "PCM RMS {rms} is too quiet to be speech");
    // 4+ seconds of text at normal rate: at least 0.5 s of audio.
    let seconds = audio.pcm16.len() as f64 / 16_000.0;
    assert!(seconds > 0.5, "suspiciously short audio: {seconds} s");
    println!(
        "MEASURED windows tts: text={} chars -> {} samples ({:.2} s), {} bytes, synthesis {} ms, rms {:.0}",
        text.chars().count(),
        audio.pcm16.len(),
        seconds,
        audio.data_bytes(),
        elapsed_ms,
        rms
    );
}

#[cfg(windows)]
#[test]
fn windows_tts_with_selected_voice_synthesizes() {
    let voices = WindowsTts::voices().unwrap();
    // Pick the default voice explicitly by display name -> must produce audio too.
    let default = voices.iter().find(|v| v.is_default).unwrap().clone();
    let tts = WindowsTts::with_voice(&default.display_name).expect("select default voice by name");
    assert_eq!(tts.voice().unwrap().id, default.id);
    let audio = tts.synthesize("Yes.").expect("synthesis with selected voice");
    assert_eq!(audio.sample_rate, 16_000);
    assert_eq!(audio.channels, 1);
    assert!(!audio.pcm16.is_empty());

    // If another voice is installed, synthesise with it too.
    if let Some(other) = voices.iter().find(|v| v.id != default.id) {
        let tts2 = WindowsTts::with_voice(&other.id).expect("select other voice by id");
        let audio2 = tts2.synthesize("Yes.").expect("synthesis with second voice");
        assert!(!audio2.pcm16.is_empty());
        assert_eq!(audio2.sample_rate, 16_000);
        println!("selected second voice: {}", other.label());
    }

    // Unknown voice -> typed Config error at construction.
    match WindowsTts::with_voice("definitely-not-an-installed-voice-xyz") {
        Err(SpeechError::Config(r)) => assert!(r.contains("not found")),
        other => panic!("expected Config error, got {:?}", other.err()),
    }
}

#[cfg(windows)]
#[test]
fn windows_tts_typed_errors_for_bad_text() {
    let tts = WindowsTts::new().unwrap();
    for text in ["", "  \n\t "] {
        match tts.synthesize(text) {
            Err(SpeechError::Config(r)) => assert!(r.contains("empty")),
            other => panic!("expected Config error for {text:?}, got {other:?}"),
        }
    }
    let huge = "a".repeat(4001);
    match tts.synthesize(&huge) {
        Err(SpeechError::Limit { limit, got, .. }) => {
            assert_eq!(limit, 4000);
            assert_eq!(got, 4001);
        }
        other => panic!("expected Limit error, got {:?}", other.err()),
    }
}

#[cfg(windows)]
#[test]
fn windows_tts_handles_chinese_text_if_a_chinese_voice_exists() {
    let voices = WindowsTts::voices().unwrap();
    let Some(zh) = voices.iter().find(|v| v.language.to_lowercase().starts_with("zh")) else {
        println!("SKIP: no Chinese Windows voice installed on this host");
        return;
    };
    let tts = WindowsTts::with_voice(&zh.id).unwrap();
    let audio = tts.synthesize("展示 檐口").expect("Chinese synthesis with a zh voice");
    assert_eq!(audio.sample_rate, 16_000);
    assert!(!audio.pcm16.is_empty());
}

#[cfg(windows)]
#[test]
fn windows_tts_timeout_and_cancel_are_typed_and_prompt() {
    assert_eq!(WindowsTts::new().unwrap().timeout_ms(), DEFAULT_TTS_TIMEOUT_MS);
    // timeout_ms(0) resets to the default; a small timeout is kept.
    let provider = WindowsTts::new()
        .unwrap()
        .with_timeout_ms(0)
        .with_timeout_ms(1);
    assert_eq!(provider.timeout_ms(), 1);

    // A real synthesis that cannot finish within 1 ms returns typed Timeout promptly
    // (the pending WinRT operation is cancelled via IAsyncInfo::Cancel).
    let long_text = "The quick brown fox jumps over the lazy dog. ".repeat(30);
    let start = Instant::now();
    let err = provider.synthesize(&long_text).expect_err("1 ms timeout must expire");
    let elapsed = start.elapsed();
    match err {
        SpeechError::Timeout(reason) => {
            assert!(reason.contains("did not finish within 1 ms"), "{reason}");
            assert!(reason.contains("synthesising") || reason.contains("reading"), "{reason}");
        }
        other => panic!("expected Timeout error, got {other:?}"),
    }
    assert!(elapsed < Duration::from_secs(2), "timeout wait took {elapsed:?}");

    // The WinRT synthesizer is not left broken: a fresh default provider still synthesises.
    let fresh = WindowsTts::new().unwrap();
    let audio = fresh.synthesize("Yes.").expect("synthesis after a timed-out call works");
    assert_eq!(audio.sample_rate, 16_000);
    assert!(!audio.pcm16.is_empty());

    // Pre-cancelled token: typed Cancelled before any synthesis work.
    let pre = CancelToken::new();
    pre.cancel();
    let cancelled_provider = WindowsTts::new().unwrap().with_cancel_token(pre);
    let start = Instant::now();
    match cancelled_provider.synthesize("Hello architect.") {
        Err(SpeechError::Cancelled(reason)) => assert!(reason.contains("cancelled before"), "{reason}"),
        other => panic!("expected Cancelled error, got {other:?}"),
    }
    assert!(start.elapsed() < Duration::from_millis(500));

    // Cancel while a long synthesis is in flight: returns Cancelled promptly.
    let cancel = CancelToken::new();
    let worker_provider = WindowsTts::new().unwrap().with_cancel_token(cancel.clone());
    let worker_text = "The quick brown fox jumps over the lazy dog. ".repeat(40);
    let handle = std::thread::spawn(move || {
        let start = Instant::now();
        let result = worker_provider.synthesize(&worker_text);
        (result, start.elapsed())
    });
    std::thread::sleep(Duration::from_millis(25));
    let cancel_at = Instant::now();
    cancel.cancel();
    let (result, total) = handle.join().unwrap();
    let cancel_latency = cancel_at.elapsed();
    match result {
        Err(SpeechError::Cancelled(reason)) => assert!(reason.contains("cancelled after"), "{reason}"),
        Err(SpeechError::Timeout(r)) => panic!("unexpected timeout while testing cancel: {r}"),
        Err(other) => panic!("expected Cancelled error, got {other:?}"),
        Ok(audio) => panic!(
            "synthesis of 1800 chars finished before cancel could be observed ({} samples in {:?})",
            audio.pcm16.len(),
            total
        ),
    }
    assert!(
        cancel_latency < Duration::from_secs(2),
        "cancel took {cancel_latency:?} (total {total:?})"
    );
}

#[cfg(not(windows))]
#[test]
fn windows_tts_is_unsupported_on_non_windows() {
    assert!(matches!(WindowsTts::new(), Err(SpeechError::Unsupported(_))));
    assert!(matches!(WindowsTts::voices(), Err(SpeechError::Unsupported(_))));
    match WindowsTts::with_voice("any") {
        Err(SpeechError::Unsupported(_)) => {}
        _ => panic!("expected Unsupported"),
    }
}
