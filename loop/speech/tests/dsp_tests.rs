//! DSP tests: downmix, linear resample, energy trim, caps; proptest bounds.

use proptest::prelude::*;
use scarpa_speech::{
    check_ptt_cap, check_reply_pcm, downmix_to_mono, pcm16_to_f32, prepare_pcm16_16k,
    resample_linear, to_16k_mono, trim_silence, AudioPcm, SpeechError, DEFAULT_TRIM_THRESHOLD_RMS,
    MAX_AUDIO_SAMPLE_RATE, MAX_PTT_SAMPLES, MAX_REPLY_SAMPLES_16K, MAX_RESAMPLE_OUTPUT_SAMPLES,
    MIN_AUDIO_SAMPLE_RATE, TRIM_FRAME_SAMPLES,
};

#[test]
fn downmix_averages_channels_with_rounding() {
    // Stereo: (100, 200) -> 150; (-100, -201) -> -151 (round half away from zero).
    assert_eq!(downmix_to_mono(&[100, 200, -100, -201, 32767, 32767], 2).unwrap(), vec![150, -151, 32767]);
    // Mono is a copy.
    assert_eq!(downmix_to_mono(&[1, 2, 3], 1).unwrap(), vec![1, 2, 3]);
    assert!(matches!(downmix_to_mono(&[1, 2], 0), Err(SpeechError::Audio(_))));
    assert!(matches!(downmix_to_mono(&[1, 2, 3], 2), Err(SpeechError::Audio(_))));
}

#[test]
fn resample_linear_identity_and_ratios() {
    let input: Vec<i16> = (0..480).map(|i| (i * 100) as i16).collect();
    assert_eq!(resample_linear(&input, 48_000, 48_000).unwrap(), input);
    assert!(resample_linear(&[], 44_100, 16_000).unwrap().is_empty());

    let down = resample_linear(&input, 48_000, 16_000).unwrap();
    assert_eq!(down.len(), 160);
    // Linear ramp keeps its slope: every third sample.
    assert_eq!(down[0], 0);
    assert_eq!(down[1], 300);
    assert_eq!(down[10], 3000);

    let up = resample_linear(&[0, 1000, 2000], 8_000, 16_000).unwrap();
    assert_eq!(up.len(), 6);
    assert_eq!(up[0], 0);
    assert_eq!(up[1], 500);
    assert_eq!(up[2], 1000);
    assert_eq!(up[3], 1500);
    assert_eq!(up[4], 2000);
    assert_eq!(up[5], 2000); // last sample padded by clamping

    // Constant signal stays constant.
    let constant = vec![1234i16; 1001];
    let resampled = resample_linear(&constant, 44_100, 16_000).unwrap();
    assert!(resampled.iter().all(|&s| s == 1234));
    assert_eq!(resampled.len(), ((1001u128 * 16000 + 22050) / 44100) as usize);

    assert!(matches!(resample_linear(&input, 0, 16_000), Err(SpeechError::Audio(_))));
    assert!(matches!(resample_linear(&input, 16_000, 0), Err(SpeechError::Audio(_))));
}

#[test]
fn to_16k_mono_handles_stereo_48k() {
    let frames = 4800usize;
    let mut pcm16 = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let v = ((i as f32 * 0.2).sin() * 10000.0) as i16;
        pcm16.push(v);
        pcm16.push(v);
    }
    let audio = AudioPcm {
        sample_rate: 48_000,
        channels: 2,
        pcm16,
    };
    let converted = to_16k_mono(&audio).unwrap();
    assert_eq!(converted.sample_rate, 16_000);
    assert_eq!(converted.channels, 1);
    assert_eq!(converted.pcm16.len(), 1600);
    assert!(converted.pcm16.iter().any(|&s| s != 0));
    // Invalid audio typed.
    let bad = AudioPcm {
        sample_rate: 16_000,
        channels: 0,
        pcm16: vec![],
    };
    assert!(matches!(to_16k_mono(&bad), Err(SpeechError::Audio(_))));
    let bad = AudioPcm {
        sample_rate: 0,
        channels: 1,
        pcm16: vec![1, 2],
    };
    assert!(matches!(to_16k_mono(&bad), Err(SpeechError::Audio(_))));
}

#[test]
fn trim_silence_energy_frames() {
    let silence = vec![0i16; TRIM_FRAME_SAMPLES * 3];
    let tone: Vec<i16> = (0..TRIM_FRAME_SAMPLES * 2)
        .map(|i| if i % 2 == 0 { 1000 } else { -1000 })
        .collect();
    let mut samples = silence.clone();
    samples.extend_from_slice(&tone);
    samples.extend_from_slice(&silence);
    let trimmed = trim_silence(&samples, DEFAULT_TRIM_THRESHOLD_RMS);
    assert_eq!(trimmed.len(), tone.len());
    assert_eq!(trimmed, tone.as_slice());

    // All quiet -> empty slice.
    assert!(trim_silence(&silence, DEFAULT_TRIM_THRESHOLD_RMS).is_empty());
    // Interior quiet frame is kept (only leading/trailing silence is removed).
    let mut with_gap = tone[..TRIM_FRAME_SAMPLES].to_vec();
    with_gap.extend_from_slice(&silence[..TRIM_FRAME_SAMPLES]);
    with_gap.extend_from_slice(&tone[..TRIM_FRAME_SAMPLES]);
    assert_eq!(trim_silence(&with_gap, DEFAULT_TRIM_THRESHOLD_RMS).len(), with_gap.len());
    // Partial trailing frame is considered.
    let mut short = vec![0i16; TRIM_FRAME_SAMPLES];
    short.extend_from_slice(&[900i16; 10]);
    assert_eq!(trim_silence(&short, 100.0).len(), 10);
    // Threshold <= 0 keeps everything; empty stays empty.
    assert_eq!(trim_silence(&samples, 0.0).len(), samples.len());
    assert!(trim_silence(&[], 100.0).is_empty());
    // RMS threshold semantics: a frame of constant 100 is exactly at threshold 100.
    let constant = vec![100i16; TRIM_FRAME_SAMPLES];
    assert_eq!(trim_silence(&constant, 100.0).len(), TRIM_FRAME_SAMPLES);
    assert!(trim_silence(&constant, 100.1).is_empty());
}

#[test]
fn prepare_utterance_converts_caps_and_trims() {
    // 1 s 8 kHz mono -> 16000 samples 16k.
    let audio = AudioPcm {
        sample_rate: 8000,
        channels: 1,
        pcm16: vec![500i16; 8000],
    };
    let pcm = prepare_pcm16_16k(&audio, None).unwrap();
    assert_eq!(pcm.len(), 16_000);
    let trimmed = prepare_pcm16_16k(&audio, Some(100.0)).unwrap();
    assert_eq!(trimmed.len(), 16_000);
    // All-quiet -> typed Audio error naming the trim threshold.
    let quiet = AudioPcm {
        sample_rate: 16_000,
        channels: 1,
        pcm16: vec![0i16; 1600],
    };
    match prepare_pcm16_16k(&quiet, Some(100.0)) {
        Err(SpeechError::Audio(r)) => assert!(r.contains("trim threshold")),
        other => panic!("expected Audio error, got {other:?}"),
    }
    // Empty input.
    let empty = AudioPcm {
        sample_rate: 16_000,
        channels: 1,
        pcm16: vec![],
    };
    assert!(matches!(prepare_pcm16_16k(&empty, None), Err(SpeechError::Audio(_))));
    // Over 60 s -> Limit.
    let over = AudioPcm {
        sample_rate: 16_000,
        channels: 1,
        pcm16: vec![100i16; MAX_PTT_SAMPLES + 16],
    };
    match prepare_pcm16_16k(&over, None) {
        Err(SpeechError::Limit { limit, got, .. }) => {
            assert_eq!(limit, MAX_PTT_SAMPLES);
            assert_eq!(got, MAX_PTT_SAMPLES + 16);
        }
        other => panic!("expected Limit error, got {other:?}"),
    }
    assert!(check_ptt_cap(&vec![0i16; MAX_PTT_SAMPLES]).is_ok());
    assert!(check_ptt_cap(&vec![0i16; MAX_PTT_SAMPLES + 1]).is_err());
}

#[test]
fn reply_pcm_validation() {
    let ok = AudioPcm {
        sample_rate: 16_000,
        channels: 1,
        pcm16: vec![1i16; 1600],
    };
    assert!(check_reply_pcm(&ok).is_ok());
    let wrong_rate = AudioPcm {
        sample_rate: 22_050,
        channels: 1,
        pcm16: vec![1i16; 1600],
    };
    assert!(matches!(check_reply_pcm(&wrong_rate), Err(SpeechError::Audio(_))));
    let stereo = AudioPcm {
        sample_rate: 16_000,
        channels: 2,
        pcm16: vec![1i16; 1600],
    };
    assert!(matches!(check_reply_pcm(&stereo), Err(SpeechError::Audio(_))));
    let empty = AudioPcm {
        sample_rate: 16_000,
        channels: 1,
        pcm16: vec![],
    };
    assert!(matches!(check_reply_pcm(&empty), Err(SpeechError::Audio(_))));
    let too_long = AudioPcm {
        sample_rate: 16_000,
        channels: 1,
        pcm16: vec![1i16; MAX_REPLY_SAMPLES_16K + 1],
    };
    match check_reply_pcm(&too_long) {
        Err(SpeechError::Limit { limit, got, .. }) => {
            assert_eq!(limit, 2 * 1024 * 1024);
            assert_eq!(got, (MAX_REPLY_SAMPLES_16K + 1) * 2);
        }
        other => panic!("expected Limit error, got {other:?}"),
    }
}

#[test]
fn pcm16_to_f32_scales_to_unit_range() {
    let f = pcm16_to_f32(&[0, 16384, -16384, 32767, -32768]);
    assert_eq!(f[0], 0.0);
    assert_eq!(f[1], 0.5);
    assert_eq!(f[2], -0.5);
    assert!(f[3] < 1.0 && f[3] > 0.999);
    assert_eq!(f[4], -1.0);
}

#[test]
fn resample_rejects_implausible_rates_and_checks_output_cap_before_allocation() {
    let input: Vec<i16> = vec![100; 64];
    // 1 Hz / extreme rates are refused typed (Audio) before any output-length computation.
    for (from, to) in [
        (1u32, 16_000u32),
        (16_000, 1),
        (0, 16_000),
        (16_000, 0),
        (7_999, 16_000),
        (16_000, 192_001),
        (MIN_AUDIO_SAMPLE_RATE - 1, 16_000),
        (16_000, MAX_AUDIO_SAMPLE_RATE + 1),
    ] {
        match resample_linear(&input, from, to) {
            Err(SpeechError::Audio(r)) => assert!(r.contains("sample rate"), "{from}->{to}: {r}"),
            other => panic!("expected Audio error for {from}->{to}, got {other:?}"),
        }
    }
    // Rate bounds themselves are accepted.
    assert!(resample_linear(&input, MIN_AUDIO_SAMPLE_RATE, 16_000).is_ok());
    assert!(resample_linear(&input, 16_000, MAX_AUDIO_SAMPLE_RATE).is_ok());

    // Output expansion beyond MAX_RESAMPLE_OUTPUT_SAMPLES is refused typed (Limit) before
    // Vec::with_capacity: 8 kHz -> 192 kHz is x24, so 160,001 samples would produce
    // 3,840,024 samples (above the 3,840,000 cap). Input is tiny (320 KB).
    let input = vec![0i16; 160_001];
    match resample_linear(&input, 8_000, 192_000) {
        Err(SpeechError::Limit { what, limit, got }) => {
            assert_eq!(what, "resampled samples");
            assert_eq!(limit, MAX_RESAMPLE_OUTPUT_SAMPLES);
            assert_eq!(got, 3_840_024);
        }
        other => panic!("expected Limit error, got {:?}", other.map(|_| ())),
    }
    // Exactly at the cap is accepted (3,840,000 samples from 160,000 input samples).
    let at_cap = resample_linear(&vec![0i16; 160_000], 8_000, 192_000).unwrap();
    assert_eq!(at_cap.len(), MAX_RESAMPLE_OUTPUT_SAMPLES);
}

#[test]
fn to_16k_mono_refuses_low_rates_and_over_duration_before_conversion() {
    // 1 Hz PCM with 64 frames would expand to 1,024,000 samples at 16 kHz; it is refused
    // as Audio (rate out of range) with no resampling.
    let one_hz = AudioPcm {
        sample_rate: 1,
        channels: 1,
        pcm16: vec![100i16; 64],
    };
    match to_16k_mono(&one_hz) {
        Err(SpeechError::Audio(r)) => assert!(r.contains("unsupported input sample rate 1"), "{r}"),
        other => panic!("expected Audio error, got {:?}", other.map(|_| ())),
    }
    // 8 kHz input of 60 s + 1 frame: refused with Limit before downmix/resample.
    let frames = 8_000usize * 60 + 1;
    let audio = AudioPcm {
        sample_rate: 8_000,
        channels: 1,
        pcm16: vec![0i16; frames],
    };
    match to_16k_mono(&audio) {
        Err(SpeechError::Limit { what, limit, got }) => {
            assert!(what.contains("utterance samples at 16 kHz"), "{what}");
            assert_eq!(limit, MAX_PTT_SAMPLES);
            assert_eq!(got, frames * 2);
        }
        other => panic!("expected Limit error, got {:?}", other.map(|_| ())),
    }
    // 192,000 Hz mono of 61 s (11.7M samples, 23 MB) would also be refused; test the
    // boundary with a smaller rate (48 kHz mono 61 s = 2.9M samples, 5.8 MB).
    let audio = AudioPcm {
        sample_rate: 48_000,
        channels: 1,
        pcm16: vec![0i16; 48_000 * 61],
    };
    match to_16k_mono(&audio) {
        Err(SpeechError::Limit { limit, got, .. }) => {
            assert_eq!(limit, MAX_PTT_SAMPLES);
            assert_eq!(got, 976_000);
        }
        other => panic!("expected Limit error, got {:?}", other.map(|_| ())),
    }
    // 192,000 Hz is accepted at the rate bound (1 s -> 16,000 samples).
    let audio = AudioPcm {
        sample_rate: 192_000,
        channels: 1,
        pcm16: vec![500i16; 192_000],
    };
    let converted = to_16k_mono(&audio).unwrap();
    assert_eq!(converted.pcm16.len(), 16_000);
    assert!(converted.pcm16.iter().all(|&s| s == 500));
}

proptest! {
    #[test]
    fn resample_output_length_and_range_are_bounded(
        samples in prop::collection::vec(any::<i16>(), 0..600),
        from_rate in prop::sample::select(vec![8000u32, 11025, 16000, 22050, 44100, 48000]),
        to_rate in prop::sample::select(vec![8000u32, 11025, 16000, 22050, 44100, 48000]),
    ) {
        let out = resample_linear(&samples, from_rate, to_rate).unwrap();
        if samples.is_empty() {
            prop_assert!(out.is_empty());
        } else {
            let expected = ((samples.len() as u128 * to_rate as u128 + (from_rate as u128) / 2) / from_rate as u128).max(1) as usize;
            prop_assert_eq!(out.len(), expected);
        }
        // Output is in the [min, max] range of the input (linear interpolation cannot overshoot).
        if !samples.is_empty() {
            let min = *samples.iter().min().unwrap();
            let max = *samples.iter().max().unwrap();
            prop_assert!(out.iter().all(|&s| s >= min && s <= max));
        }
    }

    #[test]
    fn to_16k_mono_never_panics_and_has_expected_length(
        samples in prop::collection::vec(any::<i16>(), 0..4000),
        rate in prop::sample::select(vec![8000u32, 16000, 22050, 44100, 48000]),
        channels in prop::sample::select(vec![1u8, 2, 3]),
    ) {
        let frames = samples.len() / channels as usize;
        let trimmed = samples[..frames * channels as usize].to_vec();
        let audio = AudioPcm { sample_rate: rate, channels, pcm16: trimmed };
        let converted = to_16k_mono(&audio).unwrap();
        prop_assert_eq!(converted.channels, 1);
        prop_assert_eq!(converted.sample_rate, 16_000);
        let expected = if frames == 0 { 0 } else { ((frames as u128 * 16000 + (rate as u128) / 2) / rate as u128).max(1) as usize };
        prop_assert_eq!(converted.pcm16.len(), expected);
    }

    #[test]
    fn trim_returns_a_subslice_of_the_input(
        samples in prop::collection::vec(any::<i16>(), 0..2000),
        threshold in prop::sample::select(vec![0.0f32, 1.0, 100.0, 5000.0, 40000.0]),
    ) {
        let trimmed = trim_silence(&samples, threshold);
        prop_assert!(trimmed.len() <= samples.len());
        // Must be a contiguous subslice somewhere in the input (empty counts as a subslice,
        // including of an empty input).
        let found = trimmed.is_empty() || samples.windows(trimmed.len()).any(|w| w == trimmed);
        prop_assert!(found);
        // Non-empty trims start and end on frame boundaries that actually had energy:
        // trimming is idempotent on the result.
        prop_assert_eq!(trim_silence(trimmed, threshold), trimmed);
    }
}
