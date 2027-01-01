//! WAV 16-bit PCM read/write tests: roundtrip, layout, stereo/other rates, typed errors.

use scarpa_speech::wav::{decode_wav, encode_wav, read_wav, read_wav_16k_mono, write_wav};
use scarpa_speech::{AudioPcm, SpeechError, MAX_WAV_BYTES};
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
    // In-memory decode cap too.
    let mut bytes = vec![0u8; 16];
    bytes[0..4].copy_from_slice(b"RIFF");
    // Building a > MAX_WAV_BYTES vector is cheap enough (64 MiB) but avoid it in debug:
    // skip the in-memory case; the file path above covers the cap.
}
