//! Independent property tests for `scarpa-speech`: cleanup number/operator invariants across
//! Unicode and punctuation, TTS prep bounds/SSML, WAV fuzz + roundtrip, resample/downmix
//! bounds, model URL rules, and SCV1 chunk/header roundtrips.

use proptest::prelude::*;
use scarpa_speech::cleanup::{cleanup, CleanupOptions, CleanupStyle};
use scarpa_speech::dsp::{
    downmix_to_mono, resample_linear, to_16k_mono, MAX_AUDIO_SAMPLE_RATE,
    MAX_RESAMPLE_OUTPUT_SAMPLES, MIN_AUDIO_SAMPLE_RATE,
};
use scarpa_speech::models::validate_model_url;
use scarpa_speech::scv1::{
    chunk_pcm16_16k, decode_scv1, encode_scv1, Scv1Frame, Scv1Header, MAX_SCV1_PAYLOAD_BYTES,
    SCV1_CODEC_OPUS, SCV1_CODEC_PCM16,
};
use scarpa_speech::tts_prep::{prepare_tts_text, text_to_ssml, TtsPrepOptions};
use scarpa_speech::wav::{decode_wav, encode_wav};
use scarpa_speech::{AudioPcm, SpeechError, TARGET_SAMPLE_RATE};
use std::collections::HashSet;

fn digit_runs(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len()
            && (chars[i].is_ascii_digit()
                || (chars[i] == '.'
                    && i + 1 < chars.len()
                    && chars[i + 1].is_ascii_digit()))
        {
            i += 1;
        }
        out.push(chars[start..i].iter().collect());
    }
    out
}

fn is_subsequence(needle: &[String], haystack: &[String]) -> bool {
    let mut it = haystack.iter();
    needle.iter().all(|n| it.any(|h| h == n))
}

fn alnum_words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter_map(|tok| {
            let core: String = tok
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase();
            if core.is_empty() {
                None
            } else {
                Some(core)
            }
        })
        .collect()
}

fn cleanup_token() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "wall", "soffit", "the", "and", "um", "uh", "hmm", "er", "ER", "new", "line", "bullet",
        "point", "paragraph", "next", "actually", "no", "wait", "i", "mean", "three", "p.m.",
        "four", "two", "forty", "metres", "2", "3.5", "50%", "1,000", "12:30", "-12.5",
        "2*3", "4.5*2", "1~2", "3-2=1", "2*3+4/5", "墙体", "你好", "😀", "e\u{301}", "x\u{0000}y",
        "a\r\nb", "\u{200b}", "",
    ])
    .prop_map(|s| s.to_string())
}

fn tts_token() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "wall", "soffit", "the", "and", "2*3", "4.5*2", "1~2", "3.5m", "50%", "20°C", "5 m",
        "e.g.", "etc.", "A", "B", "&", "→", "**bold**", "`code`", "_em_", "~~s~~", "a|b", "墙体",
        "😀", "x\u{0000}y", "3.5", "2", "1,000",
    ])
    .prop_map(|s| s.to_string())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn cleanup_preserves_number_runs_words_and_raw_for_random_token_streams(
        tokens in prop::collection::vec(cleanup_token(), 0..18),
        sep in prop::sample::select(vec![" ", "  ", "\t", "\n", " \r\n "]),
        style_idx in 0usize..4,
    ) {
        let raw = tokens.join(sep);
        let style = CleanupStyle::ALL[style_idx];
        let opts = CleanupOptions::new(style);
        let r = cleanup(&raw, &opts);
        prop_assert_eq!(&r.raw, &raw);
        // Default options (no opt-in rules) never change digit runs.
        prop_assert_eq!(digit_runs(&r.cleaned), digit_runs(&raw), "raw={:?} cleaned={:?}", raw, r.cleaned);
        // Never adds or reorders words (only deletes fillers/commands/self-corrections).
        let input_words = alnum_words(&raw);
        let output_words = alnum_words(&r.cleaned);
        prop_assert!(is_subsequence(&output_words, &input_words), "raw={:?} cleaned={:?}", raw, r.cleaned);
        // No duplicate rules; no double spaces or surrounding whitespace for non-verbatim.
        let mut seen = HashSet::new();
        for rule in &r.rules {
            prop_assert!(seen.insert(*rule));
        }
        if style == CleanupStyle::Verbatim {
            prop_assert_eq!(&r.cleaned, &raw);
            prop_assert!(r.rules.is_empty());
        } else {
            prop_assert!(!r.cleaned.contains("  "), "cleaned={:?}", r.cleaned);
            prop_assert_eq!(r.cleaned.trim(), r.cleaned.as_str());
            prop_assert_eq!(r.formatted_times, 0);
            prop_assert_eq!(r.resolved_self_corrections, 0);
            prop_assert_eq!(r.removed_restarts, 0);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn cleanup_operator_expressions_survive_verbatim_as_tokens(
        a in 0u32..10_000,
        b in 1u32..10_000,
        op in prop::sample::select(vec!["*", "+", "-", "/", "=", "~", "%", "x", "°"]),
        style_idx in 0usize..3,
    ) {
        let expr = format!("{a}{op}{b}");
        let raw = format!("wall {expr} soffit");
        let style = [CleanupStyle::Polished, CleanupStyle::Casual, CleanupStyle::Notes][style_idx % 3];
        let r = cleanup(&raw, &CleanupOptions::new(style));
        prop_assert!(
            r.cleaned.contains(&expr),
            "expression {:?} was altered in style {}: {:?}",
            expr,
            style.label(),
            r.cleaned
        );
        prop_assert_eq!(digit_runs(&r.cleaned), vec![a.to_string(), b.to_string()]);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn tts_prep_numbers_chunks_and_ssml_are_bounded_and_lossless_in_digits(
        tokens in prop::collection::vec(tts_token(), 0..30),
        chunk_limit in 9usize..90,
        total_limit in 8usize..300,
        expand in any::<bool>(),
    ) {
        let raw = tokens.join(" ");
        let opts = TtsPrepOptions {
            max_chars_per_chunk: chunk_limit,
            max_total_chars: total_limit,
            expand_abbreviations: expand,
        };
        let r = prepare_tts_text(&raw, &opts);
        let c_limit = chunk_limit.clamp(1, 4000);
        let t_limit = total_limit.clamp(1, 4000);
        prop_assert!(r.spoken.chars().count() <= t_limit, "spoken over total limit: {:?}", r.spoken);
        let mut joined = String::new();
        for (i, chunk) in r.chunks.iter().enumerate() {
            prop_assert!(!chunk.text.is_empty());
            prop_assert!(chunk.text.chars().count() <= c_limit, "chunk {:?} over {} ", chunk.text, c_limit);
            prop_assert_eq!(chunk.text.trim(), chunk.text.as_str());
            prop_assert_eq!(&chunk.ssml, &text_to_ssml(&chunk.text));
            if i > 0 {
                joined.push(' ');
            }
            joined.push_str(&chunk.text);
        }
        prop_assert_eq!(&joined, &r.spoken, "chunks must reconstruct spoken exactly");
        // Digits are never changed, merged, dropped or reordered by markdown/unit expansion;
        // truncation only cuts a suffix of whole words.
        let raw_digits = digit_runs(&raw);
        let spoken_digits = digit_runs(&r.spoken);
        if r.truncated {
            prop_assert!(raw_digits.starts_with(&spoken_digits), "truncated digits changed: raw={:?} spoken={:?}", raw_digits, spoken_digits);
        } else {
            prop_assert_eq!(spoken_digits, raw_digits, "raw={:?} spoken={:?}", raw, r.spoken);
        }
        // A single digit run never becomes two merged adjacent runs without a separator: for any
        // token with a decimal number, the decimal sequence survives as one run.
        for tok in &tokens {
            if tok == "2*3" || tok == "4.5*2" || tok == "1~2" {
                prop_assert!(!r.spoken.contains("23"));
                prop_assert!(!r.spoken.contains("4.52"));
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn ssml_escapes_every_reserved_character_and_roundtrips_text(text in ".*") {
        let ssml = text_to_ssml(&text);
        let prefix = "<speak version=\"1.0\" xmlns=\"http://www.w3.org/2001/10/synthesis\" xml:lang=\"en-US\">";
        prop_assert!(ssml.starts_with(prefix));
        prop_assert!(ssml.ends_with("</speak>"));
        let inner = &ssml[prefix.len()..ssml.len() - "</speak>".len()];
        // No unescaped reserved markup characters in the payload.
        prop_assert!(!inner.contains('<'));
        prop_assert!(!inner.contains('>'));
        // Decode the five entities and check exact equality with the input.
        let mut decoded = String::new();
        let mut rest = inner;
        while let Some(pos) = rest.find('&') {
            decoded.push_str(&rest[..pos]);
            let tail = &rest[pos..];
            let (entity, replacement) = if tail.starts_with("&amp;") {
                ("&amp;", '&')
            } else if tail.starts_with("&lt;") {
                ("&lt;", '<')
            } else if tail.starts_with("&gt;") {
                ("&gt;", '>')
            } else if tail.starts_with("&quot;") {
                ("&quot;", '"')
            } else if tail.starts_with("&apos;") {
                ("&apos;", '\'')
            } else {
                prop_assert!(false, "unexpected entity in {:?}", tail);
                ("", ' ')
            };
            decoded.push(replacement);
            rest = &tail[entity.len()..];
        }
        decoded.push_str(rest);
        prop_assert_eq!(decoded, text);
    }
}

fn wav_header(tag: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
    let block_align = channels.wrapping_mul(bits / 8);
    let byte_rate = rate.wrapping_mul(block_align as u32);
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32.wrapping_add(data.len() as u32)).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    #[test]
    fn decode_wav_never_panics_on_arbitrary_bytes_and_roundtrips_valid_audio(
        bytes in prop::collection::vec(any::<u8>(), 0..1200),
    ) {
        if let Ok(audio) = decode_wav(&bytes) {
            prop_assert!((MIN_AUDIO_SAMPLE_RATE..=MAX_AUDIO_SAMPLE_RATE).contains(&audio.sample_rate));
            prop_assert!((1..=8).contains(&audio.channels));
            // Canonical re-encode/decode is lossless for whole-frame PCM.
            if audio.pcm16.len() % audio.channels as usize == 0 {
                let canonical = encode_wav(&audio).expect("decoded whole-frame audio re-encodes");
                let again = decode_wav(&canonical).expect("canonical WAV decodes");
                prop_assert_eq!(again, audio);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    #[test]
    fn structured_wav_headers_are_accepted_exactly_when_well_formed(
        tag in prop::sample::select(vec![0u16, 1, 2, 3, 0xFFFF]),
        channels in 0u16..12,
        rate in prop::sample::select(vec![0u32, 1, 7999, 8000, 16_000, 44_100, 192_000, 192_001, u32::MAX]),
        bits in prop::sample::select(vec![0u16, 8, 16, 24, 32]),
        data_len in 0usize..24,
        byte in any::<u8>(),
    ) {
        let data = vec![byte; data_len];
        let bytes = wav_header(tag, channels, rate, bits, &data);
        let res = decode_wav(&bytes);
        let well_formed = tag == 1
            && (1..=8).contains(&channels)
            && (MIN_AUDIO_SAMPLE_RATE..=MAX_AUDIO_SAMPLE_RATE).contains(&rate)
            && bits == 16
            && data_len % (channels as usize * 2) == 0;
        if well_formed {
            let audio = res.expect("well-formed header must decode");
            prop_assert_eq!(audio.sample_rate, rate);
            prop_assert_eq!(audio.channels as u16, channels);
            prop_assert_eq!(audio.pcm16.len(), data_len / 2);
            // Decoded PCM is whole frames aligned to channels * 2 bytes.
            let frame_bytes = channels as usize * 2;
            prop_assert_eq!(data_len % frame_bytes, 0);
            prop_assert_eq!(audio.pcm16.len() % channels as usize, 0);
            prop_assert_eq!(audio.frames(), data_len / frame_bytes);
        } else {
            match res {
                Err(SpeechError::Audio(_)) => {}
                other => prop_assert!(false, "malformed header decoded: {:?}", other),
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn resample_and_to_16k_mono_are_bounded_and_consistent(
        from_rate in prop::sample::select(vec![0u32, 1, 7999, 8000, 11_025, 16_000, 22_050, 44_100, 48_000, 96_000, 192_000, 192_001]),
        to_rate in prop::sample::select(vec![0u32, 1, 7999, 8000, 16_000, 48_000, 192_000, 192_001]),
        len in 0usize..300,
        sample in any::<i16>(),
        channels in 1u8..=8,
        frames in 0usize..120,
    ) {
        let input = vec![sample; len];
        let out = resample_linear(&input, from_rate, to_rate);
        let rates_ok = (MIN_AUDIO_SAMPLE_RATE..=MAX_AUDIO_SAMPLE_RATE).contains(&from_rate)
            && (MIN_AUDIO_SAMPLE_RATE..=MAX_AUDIO_SAMPLE_RATE).contains(&to_rate);
        if !rates_ok {
            prop_assert!(matches!(out, Err(SpeechError::Audio(_))));
        } else {
            let out = out.expect("valid rates within bounds must resample");
            if len == 0 {
                prop_assert!(out.is_empty());
            } else {
                let expected = ((len as u128 * to_rate as u128 + from_rate as u128 / 2) / from_rate as u128).max(1) as usize;
                prop_assert!(expected <= MAX_RESAMPLE_OUTPUT_SAMPLES);
                prop_assert_eq!(out.len(), expected);
                // Constant signal stays constant (exact linear interpolation).
                prop_assert!(out.iter().all(|&s| s == sample), "constant signal changed");
                if from_rate == to_rate {
                    prop_assert_eq!(out, input.clone());
                }
            }
        }

        let pcm: Vec<i16> = vec![sample; frames * channels as usize];
        let mono = downmix_to_mono(&pcm, channels).expect("valid channel count/frame alignment");
        prop_assert_eq!(mono.len(), frames);
        prop_assert!(mono.iter().all(|&s| s == sample), "constant channel average changed");

        if (MIN_AUDIO_SAMPLE_RATE..=MAX_AUDIO_SAMPLE_RATE).contains(&from_rate) {
            let audio = AudioPcm { sample_rate: from_rate, channels, pcm16: pcm };
            let conv = to_16k_mono(&audio).expect("small audio converts");
            prop_assert_eq!(conv.sample_rate, TARGET_SAMPLE_RATE);
            prop_assert_eq!(conv.channels, 1);
            let expected = ((frames as u128 * TARGET_SAMPLE_RATE as u128 + from_rate as u128 / 2) / from_rate as u128) as usize;
            let expected = if frames == 0 { 0 } else { expected.max(1) };
            prop_assert!(expected <= 960_000);
            prop_assert_eq!(conv.pcm16.len(), expected);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn model_url_validation_allows_only_https_or_exact_loopback_authorities(
        scheme in prop::sample::select(vec!["http", "https", "ftp", "file", "", "HTTP"]),
        host in prop::sample::select(vec![
            "localhost", "127.0.0.1", "[::1]", "localhost.evil.com", "127.0.0.1.evil.com",
            "localhost.", "127.0.0.2", "evil.com", "user@localhost", "user@evil.com", "", "[::1].evil",
        ]),
        port in prop::sample::select(vec!["", ":0", ":80", ":65535", ":65536", ":abc", ":80@evil.com"]),
        path in prop::sample::select(vec!["", "/a.gguf", "/a b", "/x?y=1", "/x#f"]),
    ) {
        let url = format!("{scheme}://{host}{port}{path}");
        let ok = validate_model_url(&url).is_ok();
        let no_ws = url.chars().all(|c| !c.is_whitespace() && !c.is_control());
        let display_ok = no_ws
            && scheme == "https"
            && !host.is_empty()
            && !url["https://".len()..].split('/').next().unwrap_or("").is_empty()
            && !url["https://".len()..].split('/').next().unwrap_or("").contains('@')
            && !url["https://".len()..].split('/').next().unwrap_or("").starts_with(':');
        let loop_ok = no_ws
            && scheme == "http"
            && (host == "localhost" || host == "127.0.0.1" || host == "[::1]")
            && (port.is_empty()
                || port
                    .strip_prefix(':')
                    .map(|p| p.parse::<u16>().map(|n| n > 0).unwrap_or(false))
                    .unwrap_or(false));
        let expected = display_ok || loop_ok;
        prop_assert_eq!(ok, expected, "url={:?}", url);
        if ok {
            // Never accepts remote plain http or lookalike hosts / embedded credentials.
            if url.starts_with("http://") {
                prop_assert!(host == "localhost" || host == "127.0.0.1" || host == "[::1]", "url={:?}", url);
                prop_assert!(!url.contains('@'));
            } else {
                prop_assert!(url.starts_with("https://"));
                prop_assert!(!url["https://".len()..].split('/').next().unwrap_or("").contains('@'));
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn scv1_headers_roundtrip_and_arbitrary_bytes_never_panic(
        codec_idx in 0usize..2,
        rate in prop::sample::select(vec![7999u32, 8000, 16_000, 48_000, 48_001]),
        len in 0usize..300,
        payload in prop::collection::vec(any::<u8>(), 0..64),
        seq in any::<u32>(),
        ts in any::<u64>(),
    ) {
        let codec = [SCV1_CODEC_PCM16, SCV1_CODEC_OPUS][codec_idx % 2];
        let valid_len = len.min(payload.len());
        let payload = payload[..valid_len].to_vec();
        let header = Scv1Header {
            seq,
            timestamp_us: ts,
            codec,
            sample_rate: rate,
            payload_len: payload.len() as u32,
        };
        let well_formed = (8000..=48_000).contains(&rate)
            && !payload.is_empty()
            && payload.len() <= MAX_SCV1_PAYLOAD_BYTES
            && (codec != SCV1_CODEC_PCM16 || payload.len() % 2 == 0);
        let res = encode_scv1(&header, &payload);
        if well_formed {
            let wire = res.expect("well-formed SCV1 frame encodes");
            let frame = decode_scv1(&wire).expect("well-formed SCV1 frame decodes");
            prop_assert_eq!(frame, Scv1Frame { header, payload });
        } else {
            match res {
                Err(SpeechError::Audio(_) | SpeechError::Config(_) | SpeechError::Limit { .. } | SpeechError::Unsupported(_)) => {}
                other => prop_assert!(false, "malformed SCV1 frame encoded: {:?}", other),
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn scv1_chunking_preserves_samples_bounds_and_timestamps(
        samples in prop::collection::vec(any::<i16>(), 1..400),
        chunk_samples in 1usize..=200,
        start_seq in 0u32..1_000_000,
        start_ts in 0u64..1_000_000_000,
    ) {
        let frames = chunk_pcm16_16k(&samples, chunk_samples, start_seq, start_ts).unwrap();
        let expected_frames = samples.len().div_ceil(chunk_samples);
        prop_assert_eq!(frames.len(), expected_frames);
        let mut offset = 0usize;
        let mut concatenated: Vec<i16> = Vec::new();
        for (k, frame) in frames.iter().enumerate() {
            let end = (offset + chunk_samples).min(samples.len());
            let expected_slice = &samples[offset..end];
            prop_assert_eq!(frame.header.seq, start_seq + k as u32);
            prop_assert_eq!(frame.header.timestamp_us, start_ts + (offset as u64 * 125) / 2);
            prop_assert_eq!(frame.header.codec, SCV1_CODEC_PCM16);
            prop_assert_eq!(frame.header.sample_rate, 16_000);
            prop_assert_eq!(frame.payload.len(), expected_slice.len() * 2);
            prop_assert!(frame.payload.len() <= chunk_samples * 2);
            prop_assert_eq!(frame.pcm16_samples().unwrap(), expected_slice);
            let wire = frame.encode().unwrap();
            prop_assert_eq!(decode_scv1(&wire).unwrap(), frame.clone());
            concatenated.extend_from_slice(expected_slice);
            offset = end;
        }
        prop_assert_eq!(concatenated, samples);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    #[test]
    fn decode_scv1_never_panics_on_arbitrary_bytes(bytes in prop::collection::vec(any::<u8>(), 0..160)) {
        match decode_scv1(&bytes) {
            Ok(frame) => {
                prop_assert!(bytes.len() >= 25);
                prop_assert_eq!(frame.header.payload_len as usize, frame.payload.len());
                prop_assert_eq!(&bytes[0..4], b"SCV1");
                prop_assert!(frame.header.codec <= 1);
                prop_assert!((8000..=48_000).contains(&frame.header.sample_rate));
                prop_assert!(!frame.payload.is_empty());
            }
            Err(_) => {}
        }
    }
}
