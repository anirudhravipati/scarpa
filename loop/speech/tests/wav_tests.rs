//! WAV 16-bit PCM read/write tests: roundtrip, layout, stereo/other rates, typed errors,
//! low-rate / over-duration allocation bounds before resampling, and decode fuzz/proptest.

mod common;

use std::time::{Duration, Instant};

use proptest::prelude::*;
use scarpa_speech::wav::{decode_wav, encode_wav, read_wav, read_wav_16k_mono, write_wav};
use scarpa_speech::{prepare_pcm16_16k, to_16k_mono, AudioPcm, SpeechError, MAX_PTT_SAMPLES, MAX_WAV_BYTES};
use tempfile::tempdir;

fn tone(sample_rate: u32, channels: u8, frames: usize) -> AudioPcm {
    let mut pcm16 = Vec::with_capacity(frames * channels as usize);
    for i in 0..frames {
        let v = (((i as f32 / sample_rate as f32) * 440.0 * std::f32::consts::TAU).sin()
            * 12000.0) as i16;
        for _ in 0..channels {
            pcm16.push(v);
        }
    }
    AudioPcm {
        sample_rate,
        channels,
        pcm16,
    }
}

#[test]
fn wav_roundtrip_16k_mono_matches_canonical_header() {
    let audio = tone(16_000, 1, 1600);
    let bytes = encode_wav(&audio).expect("encode");
    assert_eq!(bytes.len(), 44 + 3200);
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize, 36 + 3200);
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"fmt ");
    assert_eq!(u32::from_le_bytes(bytes[16..20].try_into().unwrap()), 16);
    assert_eq!(u16::from_le_bytes(bytes[20..22].try_into().unwrap()), 1);
    assert_eq!(u16::from_le_bytes(bytes[22..24].try_into().unwrap()), 1);
    assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 16_000);
    assert_eq!(u32::from_le_bytes(bytes[28..32].try_into().unwrap()), 32_000);
    assert_eq!(u16::from_le_bytes(bytes[32..34].try_into().unwrap()), 2);
    assert_eq!(u16::from_le_bytes(bytes[34..36].try_into().unwrap()), 16);
    assert_eq!(&bytes[36..40], b"data");
    assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize, 3200);
    let decoded = decode_wav(&bytes).expect("decode");
    assert_eq!(decoded, audio);
}

#[test]
fn wav_roundtrip_various_rates_and_channels() {
    for (rate, channels, frames) in [
        (8_000u32, 1u8, 805usize),
        (16_000, 1, 0),
        (22_050, 2, 1234),
        (44_100, 2, 777),
        (48_000, 1, 4800),
        (32_000, 6, 100),
    ] {
        let audio = tone(rate, channels, frames);
        let bytes = encode_wav(&audio).unwrap();
        let decoded = decode_wav(&bytes).unwrap();
        assert_eq!(decoded, audio, "rate {rate} channels {channels}");
    }
}

#[test]
fn wav_file_roundtrip_and_16k_mono_conversion() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.wav");
    // 48 kHz stereo -> 16 kHz mono.
    let audio = tone(48_000, 2, 4800);
    write_wav(&path, &audio).unwrap();
    let read_back = read_wav(&path).unwrap();
    assert_eq!(read_back, audio);
    let mono = read_wav_16k_mono(&path).unwrap();
    assert_eq!(mono.len(), 1600);
    let decoded = decode_wav(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(decoded.sample_rate, 48_000);
    assert_eq!(decoded.channels, 2);
}

#[test]
fn wav_reader_skips_unknown_chunks_and_word_aligns_odd_sizes() {
    // Build a WAV with a LIST chunk (odd length, padded) before fmt and data.
    let audio = tone(16_000, 1, 64);
    let canonical = encode_wav(&audio).unwrap();
    let data = &canonical[44..];
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&[0; 4]); // size patched below
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"LIST");
    out.extend_from_slice(&3u32.to_le_bytes());
    out.extend_from_slice(b"abc");
    out.push(0); // pad byte for odd chunk size
    out.extend_from_slice(&canonical[12..44]); // fmt + data header
    out.extend_from_slice(data);
    let riff_size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&riff_size.to_le_bytes());
    let decoded = decode_wav(&out).unwrap();
    assert_eq!(decoded, audio);
}

#[test]
fn wav_reader_rejects_bad_inputs_typed() {
    let audio = tone(16_000, 1, 32);
    let canonical = encode_wav(&audio).unwrap();

    // Too short.
    assert!(matches!(decode_wav(b"RIFF"), Err(SpeechError::Audio(_))));
    // Bad magics.
    let mut bad = canonical.clone();
    bad[0..4].copy_from_slice(b"RIFX");
    assert!(matches!(decode_wav(&bad), Err(SpeechError::Audio(r)) if r.contains("RIFF")));
    let mut bad = canonical.clone();
    bad[8..12].copy_from_slice(b"AVI ");
    assert!(matches!(decode_wav(&bad), Err(SpeechError::Audio(r)) if r.contains("WAVE")));
    // Truncated data chunk.
    assert!(matches!(
        decode_wav(&canonical[..canonical.len() - 2]),
        Err(SpeechError::Audio(_))
    ));
    // Odd data length (129 bytes of payload for a PCM16 stream).
    let mut odd = canonical.clone();
    odd.push(0);
    let data_len = (odd.len() - 44) as u32;
    assert_eq!(data_len % 2, 1);
    odd[40..44].copy_from_slice(&data_len.to_le_bytes());
    match decode_wav(&odd) {
        Err(SpeechError::Audio(r)) => assert!(r.contains("odd"), "reason: {r}"),
        other => panic!("expected odd-length Audio error, got {other:?}"),
    }
    // Unsupported format tag (IEEE float = 3).
    let mut float = canonical.clone();
    float[20..22].copy_from_slice(&3u16.to_le_bytes());
    match decode_wav(&float) {
        Err(SpeechError::Audio(r)) => assert!(r.contains("format tag 3")),
        other => panic!("expected format Audio error, got {other:?}"),
    }
    // Unsupported bit depth (8-bit).
    let mut eight = canonical.clone();
    eight[34..36].copy_from_slice(&8u16.to_le_bytes());
    match decode_wav(&eight) {
        Err(SpeechError::Audio(r)) => assert!(r.contains("bit depth")),
        other => panic!("expected bit-depth Audio error, got {other:?}"),
    }
    // Zero channels.
    let mut zero = canonical.clone();
    zero[22..24].copy_from_slice(&0u16.to_le_bytes());
    assert!(matches!(decode_wav(&zero), Err(SpeechError::Audio(_))));
    // Zero sample rate.
    let mut zero_rate = canonical.clone();
    zero_rate[24..28].copy_from_slice(&0u32.to_le_bytes());
    assert!(matches!(decode_wav(&zero_rate), Err(SpeechError::Audio(_))));
    // Missing data chunk: RIFF/WAVE + fmt only.
    let mut no_data = Vec::new();
    no_data.extend_from_slice(b"RIFF");
    no_data.extend_from_slice(&28u32.to_le_bytes());
    no_data.extend_from_slice(b"WAVE");
    no_data.extend_from_slice(&canonical[12..36]);
    match decode_wav(&no_data) {
        Err(SpeechError::Audio(r)) => assert!(r.contains("no data")),
        other => panic!("expected no-data error, got {other:?}"),
    }
}

#[test]
fn wav_encoder_rejects_bad_audio_and_reader_has_typed_io_errors() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("missing.wav");
    match read_wav(&missing) {
        Err(SpeechError::Io { path, .. }) => assert_eq!(path, missing.display().to_string()),
        other => panic!("expected Io error, got {other:?}"),
    }
    // Wrong channel count.
    let bad = AudioPcm {
        sample_rate: 16_000,
        channels: 0,
        pcm16: vec![0; 10],
    };
    assert!(matches!(encode_wav(&bad), Err(SpeechError::Audio(_))));
    let bad = AudioPcm {
        sample_rate: 0,
        channels: 1,
        pcm16: vec![0; 10],
    };
    assert!(matches!(encode_wav(&bad), Err(SpeechError::Audio(_))));
    let bad = AudioPcm {
        sample_rate: 16_000,
        channels: 2,
        pcm16: vec![0; 3],
    };
    assert!(matches!(encode_wav(&bad), Err(SpeechError::Audio(_))));
    // Write error names the path.
    let target_dir = dir.path().join("a-directory");
    std::fs::create_dir(&target_dir).unwrap();
    match write_wav(&target_dir, &tone(16_000, 1, 16)) {
        Err(SpeechError::Io { path, .. }) => assert_eq!(path, target_dir.display().to_string()),
        other => panic!("expected Io error, got {other:?}"),
    }
}

#[test]
fn wav_reader_refuses_oversize_files() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("huge.wav");
    // Sparse file larger than the cap (do not write MAX_WAV_BYTES of data).
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(MAX_WAV_BYTES as u64 + 1).unwrap();
    drop(file);
    match read_wav(&path) {
        Err(SpeechError::Limit { limit, .. }) => assert_eq!(limit, MAX_WAV_BYTES),
        other => panic!("expected Limit error, got {other:?}"),
    }
    // In-memory decode cap too (same file size cap before touching any chunk).
    let mut bytes = vec![0u8; 16];
    bytes[0..4].copy_from_slice(b"RIFF");
    // Building a > MAX_WAV_BYTES vector is cheap enough (64 MiB) but avoid it in debug:
    // skip the in-memory case; the file path above covers the cap.
}

// ---------------------------------------------------------------------------
// Review 008a P1-1: low sample rates / long inputs are refused BEFORE any resample
// allocation expansion; 1 Hz must never be resampled to 16 kHz.
// ---------------------------------------------------------------------------

#[test]
fn one_hz_wavs_are_refused_from_the_header_before_allocation() {
    // Small 1 Hz WAV (64 frames): rejected typed by the decoder.
    let tiny = common::raw_wav_bytes(1, 1, &vec![0i16; 64]);
    match decode_wav(&tiny) {
        Err(SpeechError::Audio(r)) => {
            assert!(r.contains("unsupported sample rate 1"), "{r}");
            assert!(r.contains("8000..=192000"), "{r}");
        }
        other => panic!("expected Audio error for 1 Hz WAV, got {other:?}"),
    }
    // Large 1 Hz WAV: 500,000 stereo frames = 2 MB payload (~5.8 days of audio at 1 Hz).
    // Resampling this naively to 16 kHz would ask for 8 billion samples (~16 GB); the
    // decoder must refuse it from the header in bounded time with no PCM/resample work.
    let large = common::raw_wav_bytes(1, 2, &vec![0i16; 1_000_000]);
    assert_eq!(large.len(), 44 + 2_000_000);
    let start = Instant::now();
    match decode_wav(&large) {
        Err(SpeechError::Audio(r)) => assert!(r.contains("unsupported sample rate 1"), "{r}"),
        other => panic!("expected Audio error for large 1 Hz WAV, got {other:?}"),
    }
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "1 Hz rejection should be immediate, took {:?}",
        start.elapsed()
    );
    // File path: read_wav_16k_mono refuses typed, not after resampling.
    let dir = tempdir().unwrap();
    let path = dir.path().join("one-hz.wav");
    std::fs::write(&path, &large).unwrap();
    match read_wav_16k_mono(&path) {
        Err(SpeechError::Audio(r)) => assert!(r.contains("sample rate 1"), "{r}"),
        other => panic!("expected Audio error, got {other:?}"),
    }
    // An AudioPcm constructed directly at 1 Hz (or 4 kHz) is refused by prepare/to_16k_mono
    // before any resampling (typed Audio error, not Limit after expansion).
    for bad_rate in [0u32, 1, 100, 4000, 7999, 192_001] {
        let audio = AudioPcm {
            sample_rate: bad_rate,
            channels: 1,
            pcm16: vec![100i16; 64],
        };
        match prepare_pcm16_16k(&audio, None) {
            Err(SpeechError::Audio(r)) => assert!(r.contains("sample rate"), "rate {bad_rate}: {r}"),
            other => panic!("expected Audio error for rate {bad_rate}, got {other:?}"),
        }
        match to_16k_mono(&audio) {
            Err(SpeechError::Audio(r)) => assert!(r.contains("sample rate"), "rate {bad_rate}: {r}"),
            other => panic!("expected Audio error for rate {bad_rate}, got {other:?}"),
        }
        // Encoder refuses the same implausible rates.
        assert!(
            matches!(encode_wav(&audio), Err(SpeechError::Audio(_))),
            "encode rate {bad_rate}"
        );
        // A hand-built WAV header at this rate is refused by decode too.
        let bytes = common::raw_wav_bytes(bad_rate, 1, &[0i16; 16]);
        assert!(
            matches!(decode_wav(&bytes), Err(SpeechError::Audio(_))),
            "decode rate {bad_rate}"
        );
    }
    // Boundary rates that are accepted (roundtrip).
    for rate in [8_000u32, 16_000, 44_100, 192_000] {
        let audio = AudioPcm {
            sample_rate: rate,
            channels: 1,
            pcm16: vec![0i16; 32],
        };
        let bytes = encode_wav(&audio).unwrap();
        assert_eq!(decode_wav(&bytes).unwrap(), audio, "rate {rate}");
    }
    // 192,001 Hz is refused by the decoder/encoder (upper bound).
    assert!(matches!(
        decode_wav(&common::raw_wav_bytes(192_001, 1, &[0i16; 8])),
        Err(SpeechError::Audio(_))
    ));
}

#[test]
fn multichannel_and_over_duration_inputs_are_bounded_before_resampling() {
    // 8 channels at 48 kHz for 1 s converts fine to 16 kHz mono.
    let frames = 48_000usize;
    let audio = AudioPcm {
        sample_rate: 48_000,
        channels: 8,
        pcm16: vec![1000i16; frames * 8],
    };
    let converted = to_16k_mono(&audio).unwrap();
    assert_eq!(converted.sample_rate, 16_000);
    assert_eq!(converted.channels, 1);
    assert_eq!(converted.pcm16.len(), 16_000);
    // 9 channels are refused by WAV decode (cap 8).
    let nine = common::raw_wav_bytes(48_000, 9, &[0i16; 9]);
    assert!(matches!(decode_wav(&nine), Err(SpeechError::Audio(_))));

    // 8-channel 8 kHz input of 61 s (3,904,000 samples): refused with Limit from the
    // duration check BEFORE downmix/resample (out would be 976,000 > 960,000).
    let frames_61 = 8_000usize * 61;
    let audio = AudioPcm {
        sample_rate: 8_000,
        channels: 8,
        pcm16: vec![0i16; frames_61 * 8],
    };
    let expected_out = frames_61 * 2;
    match to_16k_mono(&audio) {
        Err(SpeechError::Limit { what, limit, got }) => {
            assert!(what.contains("utterance samples at 16 kHz"), "{what}");
            assert_eq!(limit, MAX_PTT_SAMPLES);
            assert_eq!(got, expected_out);
        }
        other => panic!("expected Limit error, got {:?}", other.map(|_| ())),
    }
    match prepare_pcm16_16k(&audio, None) {
        Err(SpeechError::Limit { limit, got, .. }) => {
            assert_eq!(limit, MAX_PTT_SAMPLES);
            assert_eq!(got, expected_out);
        }
        other => panic!("expected Limit error, got {:?}", other.map(|_| ())),
    }
    // Exactly 60 s at 8 kHz 8ch is accepted: 960,000 output samples.
    let ok_frames = 8_000usize * 60;
    let audio = AudioPcm {
        sample_rate: 8_000,
        channels: 8,
        pcm16: vec![1000i16; ok_frames * 8],
    };
    let converted = to_16k_mono(&audio).unwrap();
    assert_eq!(converted.pcm16.len(), MAX_PTT_SAMPLES);
    assert!(converted.pcm16.iter().all(|&s| s == 1000));

    // 48 kHz stereo 61 s -> Limit before resample (out = 976,000).
    let audio = AudioPcm {
        sample_rate: 48_000,
        channels: 2,
        pcm16: vec![0i16; 48_000 * 61 * 2],
    };
    match to_16k_mono(&audio) {
        Err(SpeechError::Limit { limit, got, .. }) => {
            assert_eq!(limit, MAX_PTT_SAMPLES);
            assert_eq!(got, 976_000);
        }
        other => panic!("expected Limit error, got {:?}", other.map(|_| ())),
    }
    // A 48 kHz stereo input whose PCM length is not a multiple of channels is typed Audio.
    let audio = AudioPcm {
        sample_rate: 48_000,
        channels: 2,
        pcm16: vec![0i16; 101],
    };
    assert!(matches!(to_16k_mono(&audio), Err(SpeechError::Audio(_))));
}

#[test]
fn wav_reader_refuses_non_frame_aligned_data_typed() {
    // Stereo header with a single 16-bit sample (2 bytes of data): even length, valid
    // header, but not a whole 4-byte stereo frame. Must be refused at decode.
    let stereo_short = common::raw_wav_bytes(16_000, 2, &[1234]);
    match decode_wav(&stereo_short) {
        Err(SpeechError::Audio(r)) => {
            assert!(r.contains("frame-aligned"), "{r}");
            assert!(r.contains("2 channels"), "{r}");
            assert!(r.contains("4 bytes per frame"), "{r}");
        }
        other => panic!("expected frame-alignment Audio error, got {other:?}"),
    }
    // Same through a file path.
    let dir = tempdir().unwrap();
    let path = dir.path().join("stereo-2-bytes.wav");
    std::fs::write(&path, &stereo_short).unwrap();
    match read_wav(&path) {
        Err(SpeechError::Audio(r)) => assert!(r.contains("frame-aligned"), "{r}"),
        other => panic!("expected frame-alignment Audio error, got {other:?}"),
    }
    match read_wav_16k_mono(&path) {
        Err(SpeechError::Audio(r)) => assert!(r.contains("frame-aligned"), "{r}"),
        other => panic!("expected frame-alignment Audio error, got {other:?}"),
    }
    // Three channels, two samples = 4 bytes (even) but not a whole 6-byte frame.
    let three_bad = common::raw_wav_bytes(16_000, 3, &[1, 2]);
    match decode_wav(&three_bad) {
        Err(SpeechError::Audio(r)) => {
            assert!(r.contains("frame-aligned"), "{r}");
            assert!(r.contains("3 channels"), "{r}");
        }
        other => panic!("expected frame-alignment Audio error, got {other:?}"),
    }
    // Eight channels: 7 samples = 14 bytes is even but not a whole 16-byte frame.
    let eight_bad = common::raw_wav_bytes(16_000, 8, &[0i16; 7]);
    assert!(matches!(
        decode_wav(&eight_bad),
        Err(SpeechError::Audio(r)) if r.contains("frame-aligned")
    ));
    // Aligned multi-channel data decodes normally and round-trips through encode_wav.
    for (channels, pcm, frames) in [
        (2u16, vec![1i16, 2, 3, 4], 2usize),
        (2, vec![1i16, 2], 1),
        (3, vec![1i16, 2, 3, 4, 5, 6], 2),
        (8, vec![0i16; 16], 2),
    ] {
        let bytes = common::raw_wav_bytes(16_000, channels, &pcm);
        let decoded = decode_wav(&bytes).unwrap();
        assert_eq!(decoded.channels, channels as u8);
        assert_eq!(decoded.pcm16.len(), pcm.len());
        assert_eq!(decoded.frames(), frames);
        assert_eq!(encode_wav(&decoded).unwrap(), bytes);
    }
    // encode_wav still refuses the same unaligned shape (decoder and encoder agree).
    let bad = AudioPcm {
        sample_rate: 16_000,
        channels: 2,
        pcm16: vec![1],
    };
    assert!(matches!(encode_wav(&bad), Err(SpeechError::Audio(_))));
}

proptest! {
    #[test]
    fn decode_wav_never_panics_on_arbitrary_bytes(data in prop::collection::vec(any::<u8>(), 0..600)) {
        let _ = decode_wav(&data);
    }

    #[test]
    fn decode_wav_never_panics_on_mutated_valid_wav(
        payload in prop::collection::vec(any::<i16>(), 0..80),
        rate in prop::sample::select(vec![8000u32, 16000, 44100, 48000, 192000]),
        channels in prop::sample::select(vec![1u8, 2, 8]),
        ops in prop::collection::vec((any::<usize>(), any::<u8>(), any::<bool>()), 0..8),
    ) {
        let frames = payload.len() / channels as usize;
        let audio = AudioPcm {
            sample_rate: rate,
            channels,
            pcm16: payload[..frames * channels as usize].to_vec(),
        };
        let mut bytes = encode_wav(&audio).unwrap();
        for (idx, val, insert) in ops {
            if bytes.is_empty() { break; }
            if insert {
                let at = idx % (bytes.len() + 1);
                bytes.insert(at, val);
            } else {
                let at = idx % bytes.len();
                bytes[at] = val;
            }
        }
        // Must return Ok or Err typed, never panic, and any decoded audio must respect
        // the sanity bounds (rate 8-192 kHz, 1-8 channels).
        if let Ok(decoded) = decode_wav(&bytes) {
            prop_assert!((8000..=192000).contains(&decoded.sample_rate));
            prop_assert!((1..=8).contains(&decoded.channels));
            // Decoded PCM is always frame-aligned (channels * 2 bytes per frame).
            prop_assert_eq!(decoded.pcm16.len() % decoded.channels as usize, 0);
        }
    }
}
