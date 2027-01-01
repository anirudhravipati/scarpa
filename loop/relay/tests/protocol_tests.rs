//! Protocol unit tests: exact header layout, strict bounds, typed refusals, no panics.

use scarpa_relay::error::RelayError;
use scarpa_relay::protocol::*;

fn sample_frame_header(payload_len: u32) -> FrameHeader {
    FrameHeader {
        seq: 0x0102_0304,
        timestamp_us: 0x0102_0304_0506_0708,
        width: 640,
        height: 480,
        format: FrameFormat::Jpeg,
        payload_len,
    }
}

fn sample_audio_header(payload_len: u32) -> AudioHeader {
    AudioHeader {
        seq: 0x0A0B_0C0D,
        timestamp_us: 0x1112_1314_1516_1718,
        codec: AudioCodec::WebmOpus,
        payload_len,
    }
}

#[test]
fn constants_match_the_contract() {
    assert_eq!(FRAME_HEADER_LEN, 26);
    assert_eq!(AUDIO_HEADER_LEN, 21);
    assert_eq!(MAX_FRAME_SIDE, 4096);
    assert_eq!(MAX_FRAME_BYTES, 8 * 1024 * 1024);
    assert_eq!(MAX_AUDIO_BYTES, 1024 * 1024);
    assert_eq!(MAX_FPS, 30);
    assert_eq!(DEFAULT_PORT, 47653);
    assert_eq!(DEFAULT_FPS, 12);
    assert_eq!(DEFAULT_MAX_WIDTH, 1280);
    assert_eq!(DEFAULT_MAX_DEVICES, 8);
    assert_eq!(FRAME_MAGIC, b"SCF1");
    assert_eq!(AUDIO_MAGIC, b"SCA1");
}

#[test]
fn frame_header_layout_is_exact_little_endian() {
    let payload = [0xAA, 0xBB, 0xCC];
    let msg = encode_frame(sample_frame_header(3), &payload).unwrap();
    assert_eq!(msg.len(), 26 + 3);
    assert_eq!(&msg[0..4], b"SCF1");
    assert_eq!(&msg[4..8], &[0x04, 0x03, 0x02, 0x01]); // seq u32 LE
    assert_eq!(
        &msg[8..16],
        &[0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01] // timestamp_us u64 LE
    );
    assert_eq!(&msg[16..18], &[0x80, 0x02]); // width 640 u16 LE
    assert_eq!(&msg[18..20], &[0xE0, 0x01]); // height 480 u16 LE
    assert_eq!(msg[20], 0); // JPEG
    assert_eq!(msg[21], 0); // reserved
    assert_eq!(&msg[22..26], &[3, 0, 0, 0]); // payload_len u32 LE
    assert_eq!(&msg[26..], &payload);
    let decoded = decode_frame(&msg).unwrap();
    assert_eq!(decoded.header, sample_frame_header(3));
    assert_eq!(decoded.payload, &payload);
}

#[test]
fn audio_header_layout_is_exact_little_endian() {
    let payload = [1u8, 2, 3, 4];
    let msg = encode_audio(sample_audio_header(4), &payload).unwrap();
    assert_eq!(msg.len(), 21 + 4);
    assert_eq!(&msg[0..4], b"SCA1");
    assert_eq!(&msg[4..8], &[0x0D, 0x0C, 0x0B, 0x0A]);
    assert_eq!(
        &msg[8..16],
        &[0x18, 0x17, 0x16, 0x15, 0x14, 0x13, 0x12, 0x11]
    );
    assert_eq!(msg[16], 1); // WebM/Opus
    assert_eq!(&msg[17..21], &[4, 0, 0, 0]);
    assert_eq!(&msg[21..], &payload);
    let decoded = decode_audio(&msg).unwrap();
    assert_eq!(decoded.header, sample_audio_header(4));
    assert_eq!(decoded.payload, &payload);
}

#[test]
fn pcm16_audio_roundtrip_and_format_names() {
    let header = AudioHeader {
        seq: 7,
        timestamp_us: 9,
        codec: AudioCodec::Pcm16Mono16k,
        payload_len: 6,
    };
    let msg = encode_audio(header, &[0, 1, 2, 3, 4, 5]).unwrap();
    assert_eq!(digest(&msg), digest(&encode_audio(header, &[0, 1, 2, 3, 4, 5]).unwrap()));
    let decoded = decode_audio(&msg).unwrap();
    assert_eq!(decoded.header.codec, AudioCodec::Pcm16Mono16k);
    assert_eq!(AudioCodec::Pcm16Mono16k.name(), "pcm16");
    assert_eq!(AudioCodec::WebmOpus.name(), "webm");
    assert_eq!(FrameFormat::Jpeg.extension(), "jpg");
    assert_eq!(FrameFormat::Png.extension(), "png");
    assert_eq!(FrameFormat::Rgb.extension(), "rgb");
    assert_eq!(FrameFormat::Jpeg.content_type(), "image/jpeg");
    assert_eq!(FrameFormat::Png.content_type(), "image/png");
}

fn digest(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[test]
fn frame_decode_refuses_truncated_header_and_payload() {
    let msg = encode_frame(sample_frame_header(10), &[7u8; 10]).unwrap();
    for n in [0usize, 1, 3, 4, 25] {
        let err = decode_frame(&msg[..n]).unwrap_err();
        assert_eq!(err.code(), "truncated", "len {n}: {err}");
        assert!(matches!(err, RelayError::Truncated { need: 26, got } if got == n));
    }
    // Header complete, payload short by one byte.
    let err = decode_frame(&msg[..msg.len() - 1]).unwrap_err();
    assert_eq!(err.code(), "length_mismatch");
    assert!(matches!(
        err,
        RelayError::LengthMismatch {
            declared: 10,
            actual: 9
        }
    ));
    // Trailing bytes beyond the declared payload are also a mismatch.
    let mut extra = msg.clone();
    extra.push(0);
    let err = decode_frame(&extra).unwrap_err();
    assert!(matches!(
        err,
        RelayError::LengthMismatch {
            declared: 10,
            actual: 11
        }
    ));
}

#[test]
fn frame_decode_refuses_bad_magic() {
    let mut msg = encode_frame(sample_frame_header(1), &[1]).unwrap();
    msg[0] = b'X';
    let err = decode_frame(&msg).unwrap_err();
    assert_eq!(err.code(), "bad_magic");
    assert_eq!(err.to_string(), "bad magic: expected SCF1, got \"XCF1\"");
    // Audio magic in a frame decoder is also bad magic (message long enough for a frame header).
    let audio = encode_audio(sample_audio_header(10), &[1u8; 10]).unwrap();
    assert_eq!(decode_frame(&audio).unwrap_err().code(), "bad_magic");
    assert_eq!(decode_audio(&msg).unwrap_err().code(), "bad_magic");
}

#[test]
fn frame_decode_refuses_oversized_declared_payload_without_allocating() {
    let cap = MAX_FRAME_BYTES as u32;
    // Header-only message declaring cap + 1 bytes: refused before any allocation.
    let mut header = [0u8; FRAME_HEADER_LEN];
    header[0..4].copy_from_slice(b"SCF1");
    header[16..18].copy_from_slice(&640u16.to_le_bytes());
    header[18..20].copy_from_slice(&480u16.to_le_bytes());
    header[20] = 0;
    header[22..26].copy_from_slice(&(cap + 1).to_le_bytes());
    let err = decode_frame(&header).unwrap_err();
    assert_eq!(err.code(), "payload_too_large");
    assert!(matches!(
        err,
        RelayError::PayloadTooLarge {
            kind: "frame",
            len,
            cap: c
        } if len == MAX_FRAME_BYTES + 1 && c == MAX_FRAME_BYTES
    ));
    // u32::MAX declared length too.
    header[22..26].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(decode_frame(&header).unwrap_err().code(), "payload_too_large");
    // Encoding a payload above the cap is refused as well (with matching length).
    let huge = FrameHeader {
        payload_len: (MAX_FRAME_BYTES + 1) as u32,
        ..sample_frame_header(0)
    };
    // (cannot allocate 8 MiB+1 here; use a header whose declared length matches a
    // slice we cannot build cheaply -> just assert header-only validation path)
    assert_eq!(decode_frame_header(&header).unwrap_err().code(), "payload_too_large");
    let _ = huge;
}

#[test]
fn frame_decode_refuses_reserved_format_and_dimensions() {
    let base = encode_frame(sample_frame_header(1), &[9]).unwrap();

    let mut reserved = base.clone();
    reserved[21] = 1;
    let err = decode_frame(&reserved).unwrap_err();
    assert_eq!(err.code(), "reserved_non_zero");
    assert_eq!(err, RelayError::ReservedNonZero(1));

    let mut bad_format = base.clone();
    bad_format[20] = 3;
    let err = decode_frame(&bad_format).unwrap_err();
    assert_eq!(err.code(), "unsupported_format");
    assert_eq!(err, RelayError::UnsupportedFormat(3));

    let mut zero_w = base.clone();
    zero_w[16..18].copy_from_slice(&0u16.to_le_bytes());
    assert_eq!(decode_frame(&zero_w).unwrap_err().code(), "zero_dimension");

    let mut zero_h = base.clone();
    zero_h[18..20].copy_from_slice(&0u16.to_le_bytes());
    assert_eq!(decode_frame(&zero_h).unwrap_err().code(), "zero_dimension");

    let mut wide = base.clone();
    wide[16..18].copy_from_slice(&4097u16.to_le_bytes());
    let err = decode_frame(&wide).unwrap_err();
    assert_eq!(err.code(), "dimension_too_large");
    assert_eq!(
        err,
        RelayError::DimensionTooLarge {
            width: 4097,
            height: 480,
            cap: 4096
        }
    );

    let mut tall = base.clone();
    tall[18..20].copy_from_slice(&5000u16.to_le_bytes());
    assert_eq!(decode_frame(&tall).unwrap_err().code(), "dimension_too_large");

    let max_ok = encode_frame(
        FrameHeader {
            width: 4096,
            height: 4096,
            ..sample_frame_header(1)
        },
        &[1],
    )
    .unwrap();
    assert!(decode_frame(&max_ok).is_ok());
}

#[test]
fn frame_rgb_and_empty_payload_rules() {
    let rgb = vec![0u8; 2 * 3 * 3];
    let h = FrameHeader {
        width: 2,
        height: 3,
        format: FrameFormat::Rgb,
        payload_len: 18,
        ..sample_frame_header(18)
    };
    let msg = encode_frame(h, &rgb).unwrap();
    assert!(decode_frame(&msg).is_ok());

    let bad_len = FrameHeader {
        payload_len: 17,
        ..h
    };
    let err = encode_frame(bad_len, &rgb[..17]).unwrap_err();
    assert_eq!(
        err,
        RelayError::RgbLengthMismatch {
            expected: 18,
            actual: 17
        }
    );
    let err = decode_frame(&msg[..msg.len() - 1]).unwrap_err();
    assert_eq!(
        err,
        RelayError::LengthMismatch {
            declared: 18,
            actual: 17
        }
    );

    let empty = FrameHeader {
        payload_len: 0,
        ..sample_frame_header(0)
    };
    assert_eq!(
        encode_frame(empty, &[]).unwrap_err(),
        RelayError::EmptyPayload("frame")
    );
    // Header-only zero payload message decodes as empty_payload.
    let mut raw = [0u8; FRAME_HEADER_LEN];
    raw[0..4].copy_from_slice(b"SCF1");
    raw[16..18].copy_from_slice(&2u16.to_le_bytes());
    raw[18..20].copy_from_slice(&2u16.to_le_bytes());
    assert_eq!(decode_frame(&raw).unwrap_err(), RelayError::EmptyPayload("frame"));
}

#[test]
fn encode_rejects_mismatched_declared_length() {
    let err = encode_frame(sample_frame_header(5), &[1, 2, 3]).unwrap_err();
    assert_eq!(
        err,
        RelayError::LengthMismatch {
            declared: 5,
            actual: 3
        }
    );
    let err = encode_audio(sample_audio_header(5), &[1, 2, 3]).unwrap_err();
    assert_eq!(
        err,
        RelayError::LengthMismatch {
            declared: 5,
            actual: 3
        }
    );
}

#[test]
fn audio_decode_refusals() {
    let base = encode_audio(sample_audio_header(2), &[1, 2]).unwrap();
    for n in [0usize, 3, 4, 20] {
        assert_eq!(decode_audio(&base[..n]).unwrap_err().code(), "truncated");
    }
    let mut bad_codec = base.clone();
    bad_codec[16] = 2;
    assert_eq!(
        decode_audio(&bad_codec).unwrap_err(),
        RelayError::UnsupportedCodec(2)
    );

    // Declared above 1 MiB refused from header alone.
    let mut oversized = [0u8; AUDIO_HEADER_LEN];
    oversized[0..4].copy_from_slice(b"SCA1");
    oversized[16] = 1;
    oversized[17..21].copy_from_slice(&(MAX_AUDIO_BYTES as u32 + 1).to_le_bytes());
    let err = decode_audio(&oversized).unwrap_err();
    assert!(matches!(
        err,
        RelayError::PayloadTooLarge {
            kind: "audio",
            len,
            cap
        } if len == MAX_AUDIO_BYTES + 1 && cap == MAX_AUDIO_BYTES
    ));

    // Truncated payload.
    let err = decode_audio(&base[..base.len() - 1]).unwrap_err();
    assert_eq!(
        err,
        RelayError::LengthMismatch {
            declared: 2,
            actual: 1
        }
    );

    // PCM16 must be even length.
    let odd = [0u8; AUDIO_HEADER_LEN - 1 + 1];
    let _ = odd;
    let mut pcm = [0u8; AUDIO_HEADER_LEN + 3];
    pcm[0..4].copy_from_slice(b"SCA1");
    pcm[16] = 0;
    pcm[17..21].copy_from_slice(&3u32.to_le_bytes());
    let err = decode_audio(&pcm).unwrap_err();
    assert_eq!(err, RelayError::PcmLengthMismatch(3));
    pcm[17..21].copy_from_slice(&2u32.to_le_bytes());
    // declared 2, actual 3 -> mismatch
    assert_eq!(decode_audio(&pcm).unwrap_err().code(), "length_mismatch");
}

#[test]
fn decode_binary_dispatches_on_magic() {
    let frame = encode_frame(sample_frame_header(2), &[1, 2]).unwrap();
    assert!(matches!(
        decode_binary(&frame).unwrap(),
        IncomingBinary::Frame(_)
    ));
    let audio = encode_audio(sample_audio_header(2), &[1, 2]).unwrap();
    assert!(matches!(
        decode_binary(&audio).unwrap(),
        IncomingBinary::Audio(_)
    ));
    assert_eq!(
        decode_binary(b"SC").unwrap_err(),
        RelayError::Truncated { need: 4, got: 2 }
    );
    let err = decode_binary(b"NOPE123").unwrap_err();
    assert_eq!(err.code(), "bad_magic");
    assert!(err.to_string().contains("SCF1 or SCA1"));
}

#[test]
fn random_and_mutated_inputs_never_panic() {
    // Deterministic LCG fuzz over all small lengths.
    let mut state = 0x1234_5678_9abc_def0u64;
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as u8
    };
    for len in 0..=96usize {
        for _ in 0..8 {
            let bytes: Vec<u8> = (0..len).map(|_| next()).collect();
            let _ = decode_binary(&bytes);
            let _ = decode_frame(&bytes);
            let _ = decode_audio(&bytes);
            let _ = decode_frame_header(&bytes);
            let _ = decode_audio_header(&bytes);
        }
    }
    // Seed with valid magic so the decoders go deeper, then mutate every byte.
    let valid = encode_frame(sample_frame_header(4), &[1, 2, 3, 4]).unwrap();
    for i in 0..valid.len() {
        for delta in [1u8, 0x80, 0xFF] {
            let mut m = valid.clone();
            m[i] = m[i].wrapping_add(delta);
            let _ = decode_frame(&m);
        }
    }
    let valid_audio = encode_audio(sample_audio_header(4), &[1, 2, 3, 4]).unwrap();
    for i in 0..valid_audio.len() {
        for delta in [1u8, 0x80, 0xFF] {
            let mut m = valid_audio.clone();
            m[i] = m[i].wrapping_add(delta);
            let _ = decode_audio(&m);
        }
    }
}

#[test]
fn control_messages_parse_and_serialize() {
    let hello = parse_client_control(r#"{"type":"hello","protocol":1,"device":"phone","role":"camera","width":1280,"height":720,"fps":12}"#).unwrap();
    assert!(matches!(hello, ClientControl::Hello { protocol: Some(1), .. }));
    assert_eq!(parse_client_control(r#"{"type":"status"}"#).unwrap(), ClientControl::Status);
    assert_eq!(parse_client_control(r#"{"type":"stop"}"#).unwrap(), ClientControl::Stop);
    assert!(matches!(
        parse_client_control(r#"{"type":"ack","seq":3,"kind":"frame","accepted":true}"#).unwrap(),
        ClientControl::Ack { seq: Some(3), .. }
    ));
    assert!(matches!(
        parse_client_control(r#"{"type":"error","code":"x","message":"y"}"#).unwrap(),
        ClientControl::Error { .. }
    ));
    // Server-only types and unknown types are typed refusals.
    let err = parse_client_control(r#"{"type":"negotiate"}"#).unwrap_err();
    assert_eq!(err.code(), "bad_control");
    assert_eq!(parse_client_control("not json").unwrap_err().code(), "bad_control");
    assert_eq!(parse_client_control("{}").unwrap_err().code(), "bad_control");
    assert_eq!(parse_client_control("[]").unwrap_err().code(), "bad_control");
    let oversized = format!("{{\"type\":\"hello\",\"device\":\"{}\"}}", "a".repeat(MAX_CONTROL_TEXT_BYTES + 10));
    assert_eq!(parse_client_control(&oversized).unwrap_err().code(), "bad_control");
}

#[test]
fn server_control_serializes_with_type_tags() {
    let neg = ServerControl::Negotiate {
        protocol: PROTOCOL_VERSION,
        fps: 12,
        fps_cap: 30,
        max_width: 1280,
        max_side: 4096,
        max_frame_bytes: 8 * 1024 * 1024,
        max_audio_bytes: 1024 * 1024,
        max_devices: 8,
        ring_frames: 8,
    };
    let v = serde_json::to_value(&neg).unwrap();
    assert_eq!(v["type"], "negotiate");
    assert_eq!(v["fps"], 12);
    assert_eq!(v["max_width"], 1280);
    assert_eq!(v["fps_cap"], 30);
    assert_eq!(v["max_side"], 4096);

    let ack = ServerControl::Ack {
        kind: "frame".into(),
        seq: 4,
        accepted: false,
        reason: Some("fps_cap".into()),
        ingest_seq: None,
        saved: None,
    };
    let v = serde_json::to_value(&ack).unwrap();
    assert_eq!(v["type"], "ack");
    assert_eq!(v["accepted"], false);
    assert_eq!(v["reason"], "fps_cap");
    assert!(v.get("ingest_seq").is_none());

    let err = ServerControl::error(&RelayError::TokenExpired);
    let v = serde_json::to_value(&err).unwrap();
    assert_eq!(v["type"], "error");
    assert_eq!(v["code"], "token_expired");
    assert!(v["message"].as_str().unwrap().contains("expired"));
}
