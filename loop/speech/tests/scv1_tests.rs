//! SCV1 frame layout, caps, chunking roundtrip and cross-check against the relay's
//! protocol implementation (`loop/relay/src/protocol.rs`, read-only dev-dependency).

use scarpa_relay::protocol as relay;
use scarpa_speech::{
    chunk_pcm16_16k, chunk_pcm16_16k_encoded, decode_scv1, encode_scv1, encode_scv1_pcm16,
    Scv1Frame, Scv1Header, SpeechError, DEFAULT_TTS_CHUNK_SAMPLES, MAX_SCV1_PAYLOAD_BYTES,
    MAX_TTS_CHUNK_BYTES, SCV1_CODEC_OPUS, SCV1_CODEC_PCM16, SCV1_HEADER_LEN, SCV1_MAGIC,
};

#[test]
fn scv1_header_is_exactly_the_relay_layout() {
    let samples: Vec<i16> = (0..100).map(|i| (i * 100 - 2000) as i16).collect();
    let bytes = encode_scv1_pcm16(0x0102_0304, 0x0506_0708_090a_0b0c, 16_000, &samples).unwrap();
    assert_eq!(SCV1_HEADER_LEN, 25);
    assert_eq!(bytes.len(), 25 + 200);
    assert_eq!(&bytes[0..4], b"SCV1");
    assert_eq!(&bytes[4..8], &[0x04, 0x03, 0x02, 0x01]); // seq LE
    assert_eq!(
        &bytes[8..16],
        &[0x0c, 0x0b, 0x0a, 0x09, 0x08, 0x07, 0x06, 0x05]
    ); // timestamp_us LE
    assert_eq!(bytes[16], 0); // codec PCM16
    assert_eq!(&bytes[17..21], &16000u32.to_le_bytes());
    assert_eq!(&bytes[21..25], &200u32.to_le_bytes());
    // Payload is little-endian i16.
    assert_eq!(&bytes[25..27], &(-2000i16).to_le_bytes());
    assert_eq!(&bytes[27..29], &(-1900i16).to_le_bytes());

    // Constant cross-check against relay constants.
    assert_eq!(SCV1_HEADER_LEN, relay::SCV1_HEADER_LEN);
    assert_eq!(SCV1_MAGIC, relay::SCV1_MAGIC);
    assert_eq!(MAX_SCV1_PAYLOAD_BYTES, relay::MAX_TTS_BYTES);
}

#[test]
fn our_frames_decode_with_relay_encoder_and_decoder() {
    let samples: Vec<i16> = (0..7777).map(|i| ((i * 37) % 30_000 - 15_000) as i16).collect();
    let frames = chunk_pcm16_16k(&samples, DEFAULT_TTS_CHUNK_SAMPLES, 1, 1_000_000).unwrap();
    assert_eq!(frames.len(), 3); // 3200 + 3200 + 1377
    let mut rebuilt = Vec::new();
    for frame in &frames {
        // Our encoding.
        let ours = frame.encode().unwrap();
        // Relay strict decoder accepts it and sees the same header.
        let decoded = relay::decode_scv1(&ours).expect("relay decode_scv1 accepts our frame");
        assert_eq!(decoded.header.seq, frame.header.seq);
        assert_eq!(decoded.header.timestamp_us, frame.header.timestamp_us);
        assert_eq!(decoded.header.codec, relay::TtsCodec::Pcm16);
        assert_eq!(decoded.header.sample_rate, 16_000);
        assert_eq!(decoded.header.payload_len as usize, frame.payload.len());
        assert_eq!(decoded.payload, frame.payload.as_slice());

        // Relay encoder -> our decoder.
        let relay_bytes = relay::encode_scv1(
            relay::Scv1Header {
                seq: frame.header.seq,
                timestamp_us: frame.header.timestamp_us,
                codec: relay::TtsCodec::Pcm16,
                sample_rate: frame.header.sample_rate,
                payload_len: frame.header.payload_len,
            },
            &frame.payload,
        )
        .unwrap();
        assert_eq!(relay_bytes, ours, "byte-identical encoding");
        let back = decode_scv1(&relay_bytes).unwrap();
        assert_eq!(&back, frame);
        let pcm = back.pcm16_samples().unwrap();
        rebuilt.extend_from_slice(&pcm);
    }
    assert_eq!(rebuilt, samples);
}

#[test]
fn chunking_bounds_timestamps_and_sequence() {
    let samples: Vec<i16> = (0..10_000).map(|i| i as i16).collect();
    let frames = chunk_pcm16_16k(&samples, 3200, 7, 5_000_000).unwrap();
    assert_eq!(frames.len(), 4); // 3200*3 + 400
    assert_eq!(frames[0].header.seq, 7);
    assert_eq!(frames[3].header.seq, 10);
    assert_eq!(frames[0].header.timestamp_us, 5_000_000);
    assert_eq!(frames[1].header.timestamp_us, 5_000_000 + 200_000);
    assert_eq!(frames[2].header.timestamp_us, 5_000_000 + 400_000);
    assert_eq!(frames[3].header.timestamp_us, 5_000_000 + 600_000);
    assert_eq!(frames[3].payload.len(), 800);
    for f in &frames {
        assert!(f.payload.len() <= MAX_TTS_CHUNK_BYTES);
        assert_eq!(f.header.payload_len as usize, f.payload.len());
        assert_eq!(f.header.codec, SCV1_CODEC_PCM16);
        assert_eq!(f.header.sample_rate, 16_000);
    }
    // Encoded helper produces the same bytes as encoding the frames.
    let encoded = chunk_pcm16_16k_encoded(&samples, 3200, 7, 5_000_000).unwrap();
    assert_eq!(encoded.len(), frames.len());
    for (bytes, frame) in encoded.iter().zip(&frames) {
        assert_eq!(bytes, &frame.encode().unwrap());
    }
    // A single chunk exactly the size of the input, and a 1-sample chunk.
    let one = chunk_pcm16_16k(&[42], 3200, 1, 0).unwrap();
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].encode().unwrap().len(), 27);
    let tiny = chunk_pcm16_16k(&[1, 2, 3], 1, u32::MAX - 2, 0).unwrap();
    assert_eq!(tiny.len(), 3);
    assert_eq!(tiny[2].header.seq, u32::MAX);
    // 3 samples at 1-sample chunks need seq u32::MAX-2, -1, 0 -> the third overflows.
    assert!(chunk_pcm16_16k(&[1, 2, 3], 1, u32::MAX - 1, 0).is_err());
}

#[test]
fn chunking_rejects_bad_inputs() {
    assert!(matches!(
        chunk_pcm16_16k(&[], 3200, 1, 0),
        Err(SpeechError::Audio(_))
    ));
    assert!(matches!(
        chunk_pcm16_16k(&[1, 2], 0, 1, 0),
        Err(SpeechError::Config(_))
    ));
    let too_big = MAX_TTS_CHUNK_BYTES / 2 + 1;
    match chunk_pcm16_16k(&[1], too_big, 1, 0) {
        Err(SpeechError::Limit { limit, .. }) => assert_eq!(limit, MAX_TTS_CHUNK_BYTES),
        other => panic!("expected Limit error, got {other:?}"),
    }
    // Max allowed chunk size is accepted.
    assert!(chunk_pcm16_16k(&[1], MAX_TTS_CHUNK_BYTES / 2, 1, 0).is_ok());
}

#[test]
fn encode_decode_validation_matches_relay_caps() {
    let payload = vec![0u8; 100];
    let base = Scv1Header {
        seq: 1,
        timestamp_us: 0,
        codec: SCV1_CODEC_PCM16,
        sample_rate: 16_000,
        payload_len: 100,
    };
    let ok = encode_scv1(&base, &payload).unwrap();
    assert_eq!(decode_scv1(&ok).unwrap().payload, payload);

    // Truncated header.
    assert!(matches!(decode_scv1(&ok[..24]), Err(SpeechError::Audio(_))));
    // Bad magic.
    let mut bad = ok.clone();
    bad[0..4].copy_from_slice(b"SCA1");
    assert!(matches!(decode_scv1(&bad), Err(SpeechError::Audio(r)) if r.contains("magic")));
    // Unknown codec.
    let mut bad = ok.clone();
    bad[16] = 9;
    assert!(matches!(decode_scv1(&bad), Err(SpeechError::Unsupported(_))));
    // Sample rate below/above the relay window.
    for rate in [7_999u32, 48_001] {
        let mut h = base;
        h.sample_rate = rate;
        assert!(matches!(encode_scv1(&h, &payload), Err(SpeechError::Config(_))));
        let mut bad = ok.clone();
        bad[17..21].copy_from_slice(&rate.to_le_bytes());
        assert!(matches!(decode_scv1(&bad), Err(SpeechError::Config(_))));
    }
    for rate in [8_000u32, 48_000, 16_000, 22_050] {
        let mut h = base;
        h.sample_rate = rate;
        assert!(encode_scv1(&h, &payload).is_ok());
    }
    // Empty payload refused (relay refuses too).
    let mut h = base;
    h.payload_len = 0;
    assert!(matches!(encode_scv1(&h, &[]), Err(SpeechError::Audio(_))));
    // Odd PCM16 payload refused.
    let mut h = base;
    h.payload_len = 3;
    assert!(matches!(encode_scv1(&h, &[1, 2, 3]), Err(SpeechError::Audio(_))));
    // Opus payload may be odd-length.
    let mut h = base;
    h.codec = SCV1_CODEC_OPUS;
    h.payload_len = 3;
    assert!(encode_scv1(&h, &[1, 2, 3]).is_ok());
    // Declared length mismatch.
    let mut h = base;
    h.payload_len = 98;
    assert!(matches!(encode_scv1(&h, &payload), Err(SpeechError::Audio(r)) if r.contains("mismatch")));
    let mut bad = ok.clone();
    bad.pop();
    assert!(matches!(decode_scv1(&bad), Err(SpeechError::Audio(r)) if r.contains("mismatch")));
    let mut extra = ok.clone();
    extra.push(0);
    assert!(matches!(decode_scv1(&extra), Err(SpeechError::Audio(r)) if r.contains("mismatch")));
    // Declared oversize is refused (also by the relay).
    let mut h = base;
    h.payload_len = (MAX_SCV1_PAYLOAD_BYTES + 2) as u32;
    let oversize_payload = vec![0u8; MAX_SCV1_PAYLOAD_BYTES + 2];
    assert!(matches!(encode_scv1(&h, &oversize_payload), Err(SpeechError::Limit { .. })));
    // A truncated buffer declaring an oversize payload is refused typed by decode without
    // trusting the declared length.
    let mut crafted = ok.clone();
    crafted[21..25].copy_from_slice(&((MAX_SCV1_PAYLOAD_BYTES + 2) as u32).to_le_bytes());
    assert!(matches!(decode_scv1(&crafted), Err(SpeechError::Limit { .. })));
    assert!(relay::decode_scv1(&crafted).is_err());

    // Layout of the max-size frame is accepted by both encoders.
    let max_payload = vec![0u8; MAX_SCV1_PAYLOAD_BYTES];
    let mut h = base;
    h.payload_len = MAX_SCV1_PAYLOAD_BYTES as u32;
    let ours = encode_scv1(&h, &max_payload).unwrap();
    assert!(relay::decode_scv1(&ours).is_ok());
    let mut relay_h = relay::Scv1Header {
        seq: 1,
        timestamp_us: 0,
        codec: relay::TtsCodec::Pcm16,
        sample_rate: 16_000,
        payload_len: MAX_SCV1_PAYLOAD_BYTES as u32,
    };
    let relay_bytes = relay::encode_scv1(relay_h, &max_payload).unwrap();
    assert_eq!(relay_bytes, ours);
    // One byte over the relay cap is refused by both.
    relay_h.payload_len = (MAX_SCV1_PAYLOAD_BYTES + 1) as u32;
    assert!(relay::encode_scv1(relay_h, &vec![0u8; MAX_SCV1_PAYLOAD_BYTES + 1]).is_err());
    h.payload_len = (MAX_SCV1_PAYLOAD_BYTES + 1) as u32;
    assert!(encode_scv1(&h, &vec![0u8; MAX_SCV1_PAYLOAD_BYTES + 1]).is_err());
}

#[test]
fn opus_frame_pcm16_samples_is_unsupported_and_frame_helpers_work() {
    let header = Scv1Header {
        seq: 2,
        timestamp_us: 10,
        codec: SCV1_CODEC_OPUS,
        sample_rate: 16_000,
        payload_len: 3,
    };
    let frame = Scv1Frame {
        header,
        payload: vec![1, 2, 3],
    };
    assert!(matches!(frame.pcm16_samples(), Err(SpeechError::Unsupported(_))));
    let bytes = frame.encode().unwrap();
    assert_eq!(decode_scv1(&bytes).unwrap(), frame);
    let relay_ok = relay::decode_scv1(&bytes).unwrap();
    assert_eq!(relay_ok.header.codec, relay::TtsCodec::Opus);
}
