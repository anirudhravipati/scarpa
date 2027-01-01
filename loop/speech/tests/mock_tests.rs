//! Mock provider tests: deterministic ASR/TTS, pipeline flow, caps, scoring helpers.

use scarpa_speech::{
    character_error_rate, word_error_rate, AsrProvider, MockAsr, MockTts, SpeechError, TtsProvider,
    MAX_PTT_SAMPLES, MAX_REPLY_SAMPLES_16K,
};

#[test]
fn mock_asr_default_is_deterministic_and_reports_duration() {
    let asr = MockAsr::new();
    // 1600 samples at 16 kHz = 100 ms.
    let a = asr.transcribe(&vec![0i16; 1600]).unwrap();
    let b = asr.transcribe(&vec![0i16; 3200]).unwrap();
    assert_eq!(a.text, "mock transcript (100 ms)");
    assert_eq!(a.language.as_deref(), Some("en"));
    assert_eq!(a.duration_ms, 100);
    assert_eq!(b.text, "mock transcript (200 ms)");
    assert_eq!(b.duration_ms, 200);
    assert_eq!(asr.call_count(), 2);
    assert_eq!(asr.call_samples(), vec![1600, 3200]);
}

#[test]
fn mock_asr_script_is_consumed_in_order_and_last_repeats() {
    let asr = MockAsr::scripted([
        ("turn the page", Some("en")),
        ("show the soffit", Some("zh")),
    ]);
    let audio = vec![7i16; 8000];
    let t1 = asr.transcribe(&audio).unwrap();
    let t2 = asr.transcribe(&audio).unwrap();
    let t3 = asr.transcribe(&audio).unwrap();
    assert_eq!(t1.text, "turn the page");
    assert_eq!(t1.language.as_deref(), Some("en"));
    assert_eq!(t1.duration_ms, 500);
    assert_eq!(t2.text, "show the soffit");
    assert_eq!(t2.language.as_deref(), Some("zh"));
    assert_eq!(t3.text, "show the soffit");
    assert_eq!(asr.call_count(), 3);
}

#[test]
fn mock_asr_scripted_texts_default_to_english() {
    let asr = MockAsr::scripted_texts(["one", "two"]);
    assert_eq!(asr.transcribe(&[1i16; 16]).unwrap().text, "one");
    let second = asr.transcribe(&[1i16; 16]).unwrap();
    assert_eq!(second.text, "two");
    assert_eq!(second.language.as_deref(), Some("en"));
}

#[test]
fn mock_asr_rejects_empty_and_over_cap_audio() {
    let asr = MockAsr::new();
    match asr.transcribe(&[]) {
        Err(SpeechError::Audio(_)) => {}
        other => panic!("expected Audio error, got {other:?}"),
    }
    let too_long = vec![0i16; MAX_PTT_SAMPLES + 1];
    match asr.transcribe(&too_long) {
        Err(SpeechError::Limit { limit, got, .. }) => {
            assert_eq!(limit, MAX_PTT_SAMPLES);
            assert_eq!(got, MAX_PTT_SAMPLES + 1);
        }
        other => panic!("expected Limit error, got {other:?}"),
    }
    // The cap itself is accepted.
    assert!(asr.transcribe(&vec![0i16; MAX_PTT_SAMPLES]).is_ok());
}

#[test]
fn mock_tts_is_deterministic_valid_pcm16_sine() {
    let tts = MockTts::new();
    let a = tts.synthesize("hello").unwrap();
    let b = tts.synthesize("hello").unwrap();
    assert_eq!(a, b, "same text must give identical PCM");
    assert_eq!(a.sample_rate, 16_000);
    assert_eq!(a.channels, 1);
    // 5 chars * 20 ms/char = 100 ms = 1600 samples.
    assert_eq!(a.pcm16.len(), 1600);
    assert_eq!(a.duration_ms(), 100);
    let peak = a.pcm16.iter().map(|&s| (s as i32).abs()).max().unwrap();
    assert!((7000..=9000).contains(&peak), "peak {peak} near 0.25 FS");
    assert!(a.pcm16.iter().any(|&s| s != 0));
    // Different text length -> different length, deterministic too.
    let c = tts.synthesize("hello world").unwrap();
    assert_eq!(c.pcm16.len(), 11 * 20 * 16);
}

#[test]
fn mock_tts_silent_zero_pcm() {
    let tts = MockTts::silent();
    let audio = tts.synthesize("anything").unwrap();
    assert!(!audio.pcm16.is_empty());
    assert!(audio.pcm16.iter().all(|&s| s == 0));
}

#[test]
fn mock_tts_tone_and_rate_are_configurable() {
    let tts = MockTts::new()
        .with_sample_rate(8000)
        .with_frequency(1000.0)
        .with_ms_per_char(10)
        .with_amplitude(0.5);
    let audio = tts.synthesize("abcd").unwrap();
    assert_eq!(audio.sample_rate, 8000);
    assert_eq!(audio.channels, 1);
    // 4 chars * 10 ms = 40 ms at 8 kHz = 320 samples.
    assert_eq!(audio.pcm16.len(), 320);
    let peak = audio.pcm16.iter().map(|&s| (s as i32).abs()).max().unwrap();
    assert!((15000..=17000).contains(&peak), "peak {peak} near 0.5 FS");
}

#[test]
fn mock_tts_rejects_empty_text_and_caps_output() {
    let tts = MockTts::new();
    for text in ["", "   ", "\t\n"] {
        match tts.synthesize(text) {
            Err(SpeechError::Config(reason)) => assert!(reason.contains("empty")),
            other => panic!("expected Config error for {text:?}, got {other:?}"),
        }
    }
    // Cap: 100 samples max; "abcdefghij" needs 1600.
    let capped = MockTts::new().with_max_samples(100);
    match capped.synthesize("abcdefghij") {
        Err(SpeechError::Limit { limit, got, .. }) => {
            assert_eq!(limit, 100);
            assert!(got > 100);
        }
        other => panic!("expected Limit error, got {other:?}"),
    }
    // Default cap equals the 2 MiB reply cap.
    let planned = tts.planned_samples(&"x".repeat(4000));
    assert!(planned > MAX_REPLY_SAMPLES_16K);
    match tts.synthesize(&"x".repeat(4000)) {
        Err(SpeechError::Limit { limit, .. }) => assert_eq!(limit, MAX_REPLY_SAMPLES_16K),
        other => panic!("expected Limit error, got {other:?}"),
    }
}

#[test]
fn mock_asr_and_tts_compose_into_a_turn_pipeline() {
    // Simulates: PTT PCM -> ASR transcript -> scripted agent reply -> TTS PCM -> SCV1 chunks.
    let asr = MockAsr::scripted_texts(["What is selected?"]);
    let tts = MockTts::new();
    let ptt = vec![100i16; 16_000]; // 1 s
    let transcript = asr.transcribe(&ptt).unwrap();
    assert_eq!(transcript.text, "What is selected?");
    let reply = "The north wall is selected.";
    let audio = tts.synthesize(reply).unwrap();
    assert_eq!(audio.sample_rate, 16_000);
    assert_eq!(audio.channels, 1);
    let frames = scarpa_speech::chunk_pcm16_16k(
        &audio.pcm16,
        scarpa_speech::DEFAULT_TTS_CHUNK_SAMPLES,
        1,
        0,
    )
    .unwrap();
    // 27 chars * 20 ms = 540 ms = 8640 samples -> 3 chunks of 3200 + 3200 + 2240 samples.
    assert_eq!(audio.pcm16.len(), 8640);
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[0].header.seq, 1);
    assert_eq!(frames[1].header.seq, 2);
    assert_eq!(frames[2].payload.len(), 2240 * 2);
    assert_eq!(frames[1].header.timestamp_us, 200_000);
    assert_eq!(frames[2].header.timestamp_us, 400_000);
    let reconstructed: Vec<i16> = frames
        .iter()
        .flat_map(|f| f.pcm16_samples().unwrap())
        .collect();
    assert_eq!(reconstructed, audio.pcm16);
}

#[test]
fn error_rate_scoring_helpers() {
    let perfect = word_error_rate("Turn the page", "turn the page");
    assert_eq!(perfect.rate, 0.0);
    assert_eq!(perfect.reference_units, 3);

    let one_sub = word_error_rate("turn the page", "turn a page");
    assert_eq!(one_sub.substitutions, 1);
    assert_eq!(one_sub.deletions, 0);
    assert_eq!(one_sub.insertions, 0);
    assert!((one_sub.rate - 1.0 / 3.0).abs() < 1e-9);

    let deleted = word_error_rate("turn the page now", "turn the page");
    assert_eq!(deleted.deletions, 1);
    assert_eq!(deleted.rate, 0.25);

    let inserted = word_error_rate("turn the page", "turn the page now");
    assert_eq!(inserted.insertions, 1);
    assert!((inserted.rate - 1.0 / 3.0).abs() < 1e-9);

    // Empty reference conventions (never NaN / infinity).
    assert_eq!(word_error_rate("", "").rate, 0.0);
    assert_eq!(word_error_rate("", "extra").rate, 1.0);
    assert_eq!(character_error_rate("", "").rate, 0.0);

    // CJK character error rate ignores whitespace and case.
    let cer = character_error_rate("展示 檐口", "展示檐口");
    assert_eq!(cer.rate, 0.0);
    let cer1 = character_error_rate("展示檐口", "展示檐下");
    assert_eq!(cer1.substitutions, 1);
    assert_eq!(cer1.reference_units, 4);
    assert!((cer1.rate - 0.25).abs() < 1e-9);
}
