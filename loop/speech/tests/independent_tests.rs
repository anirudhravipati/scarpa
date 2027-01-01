//! Independent contract-derived tests for `scarpa-speech` (test/property pod; written from
//! `docs/paper-loop/speech.md` and the review findings, not from implementation test bodies).

mod common;

use sha2::{Digest, Sha256};
use scarpa_speech::cleanup::{
    cleanup, cleanup_default, filler_words, CleanupOptions, CleanupRule, CleanupStyle,
};
use scarpa_speech::dsp::{
    check_ptt_cap, check_reply_pcm, downmix_to_mono, prepare_pcm16_16k, resample_linear,
    to_16k_mono, trim_silence, MAX_AUDIO_SAMPLE_RATE, MAX_RESAMPLE_OUTPUT_SAMPLES,
    MIN_AUDIO_SAMPLE_RATE,
};
use scarpa_speech::models::catalog::{
    validate_model_url, ModelCatalog, ModelEntry, CATALOG_SCHEMA, EMBEDDED_CATALOG,
};
use scarpa_speech::models::store::{
    format_unix_utc, resolve_active_model, resolve_model, verify_installed, InstalledManifest,
    InstalledModel, INSTALLED_FILE, MANIFEST_SCHEMA,
};
use scarpa_speech::models::{
    cancel_download, download_entry_with_options, download_marker_path, list_installed,
    part_path_for, remove_installed, set_active, CancelToken, DownloadOptions, DownloadPhase,
    DownloadProgress,
};
use scarpa_speech::scv1::{
    chunk_pcm16_16k, chunk_pcm16_16k_encoded, decode_scv1, encode_scv1, encode_scv1_pcm16,
    validate_scv1_header, Scv1Header, MAX_SCV1_PAYLOAD_BYTES, MAX_TTS_CHUNK_BYTES,
    SCV1_CODEC_OPUS, SCV1_CODEC_PCM16, SCV1_HEADER_LEN,
};
use scarpa_speech::transcribe::{
    parse_transcribe_stdout, TranscribeCppAsr, DEFAULT_TRANSCRIBE_TIMEOUT_MS,
};
use scarpa_speech::tts::MAX_TTS_TEXT_CHARS;
use scarpa_speech::tts_prep::{prepare_tts_text, synthesize_reply, text_to_ssml, TtsPrepOptions};
use scarpa_speech::wav::{decode_wav, encode_wav, read_wav, write_wav};
use scarpa_speech::{
    AsrLanguage, AsrProvider, AudioPcm, MockTts, SpeechError, TtsProvider, MAX_PTT_SAMPLES,
    MAX_REPLY_SAMPLES_16K, MAX_WAV_BYTES, TARGET_SAMPLE_RATE,
};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tempfile::tempdir;

/// Maximal digit runs, keeping a single decimal point between digits ("3.5" -> "3.5").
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
        while i < chars.len() && (chars[i].is_ascii_digit() || (chars[i] == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit())) {
            i += 1;
        }
        out.push(chars[start..i].iter().collect());
    }
    out
}

// ============================================================================
// Cleanup invariants
// ============================================================================

#[test]
fn cleanup_preserves_operators_dimensions_and_number_runs_in_every_style() {
    let inputs = [
        "2*3",
        "4.5*2",
        "1~2",
        "2*3+4/5",
        "3-2=1",
        "10% of 20%",
        "2.4 m",
        "two point four metres",
        "offset two forty",
        "3.5m",
        "-12.5",
        "12:30",
        "1,000",
        "6 x 4 = 24",
    ];
    for style in CleanupStyle::ALL {
        let opts = CleanupOptions::new(style);
        for raw in inputs {
            let r = cleanup(raw, &opts);
            assert_eq!(r.raw, raw, "raw transcript must always be preserved");
            assert_eq!(
                digit_runs(&r.cleaned),
                digit_runs(raw),
                "style {} changed numeric runs for {:?}: {:?}",
                style.label(),
                raw,
                r.cleaned
            );
            assert_eq!(r.formatted_times, 0, "default options must never reformat numbers");
            match style {
                CleanupStyle::Verbatim => assert_eq!(r.cleaned, raw),
                CleanupStyle::Polished | CleanupStyle::Casual | CleanupStyle::Notes => {
                    assert!(!r.cleaned.contains("  "));
                    assert_eq!(r.cleaned.trim(), r.cleaned);
                }
            }
        }
    }
    // Hand-checked exact expressions: operators survive as tokens (never collapsed into digits).
    for (raw, expected) in [
        ("2*3", "2*3."),
        ("4.5*2", "4.5*2."),
        ("1~2", "1~2."),
        ("2*3+4/5", "2*3+4/5."),
        ("3-2=1", "3-2=1."),
        ("10% of 20%", "10% of 20%."),
        ("6 x 4 = 24", "6 x 4 = 24."),
    ] {
        assert_eq!(cleanup_default(raw).cleaned, expected, "raw={raw:?}");
    }
    for raw in ["two point four metres", "offset two forty", "2.4 m", "3.5m"] {
        let cleaned = cleanup_default(raw).cleaned.to_lowercase();
        assert!(cleaned.contains(&raw.to_lowercase()), "dimension changed: {raw:?} -> {cleaned:?}");
    }
    // Casual keeps operators and does not close the sentence.
    for raw in ["2*3", "4.5*2", "1~2"] {
        assert_eq!(cleanup(raw, &CleanupOptions::new(CleanupStyle::Casual)).cleaned, raw);
    }
}

#[test]
fn cleanup_style_behaviour_and_filler_edges() {
    // "er" is deliberately not a filler (real word/acronym); only standalone listed fillers go.
    assert!(!filler_words(Some("en")).contains(&"er"));
    let r = cleanup_default("um, ER is at 2*3");
    assert_eq!(r.removed_fillers, 1);
    assert_eq!(r.cleaned, "ER is at 2*3.");
    assert!(r.rules.contains(&CleanupRule::FillersRemoved));
    assert!(r.rules.contains(&CleanupRule::SentencesClosed));

    let r = cleanup_default("er um");
    assert_eq!(r.removed_fillers, 1);
    assert_eq!(r.cleaned, "Er.");
    let r = cleanup_default("umbrella uh");
    assert_eq!(r.removed_fillers, 1, "multi-letter words containing a filler are kept");
    assert_eq!(r.cleaned, "Umbrella.");
    let r = cleanup_default("um, uh, hmm");
    assert_eq!(r.removed_fillers, 3);
    assert_eq!(r.cleaned, "");
    assert_eq!(r.raw, "um, uh, hmm");

    // Casual keeps fillers, never adds sentence punctuation or question marks.
    let casual = CleanupOptions::new(CleanupStyle::Casual);
    let r = cleanup("um hello", &casual);
    assert_eq!(r.removed_fillers, 0);
    assert_eq!(r.cleaned, "Um hello");
    let r = cleanup("what time is it", &casual);
    assert_eq!(r.cleaned, "What time is it");
    assert!(!r.rules.contains(&CleanupRule::QuestionsRepaired));

    // Notes interprets voice commands, strips fillers and keeps note lines open.
    let notes = CleanupOptions::new(CleanupStyle::Notes);
    let r = cleanup(
        "new line walls new paragraph soffit bullet point mullion next bullet archivolt",
        &notes,
    );
    assert_eq!(r.cleaned, "Walls\n\nSoffit\n- Mullion\n- Archivolt");
    assert!(r.rules.contains(&CleanupRule::NotesFormatted));
    let r = cleanup("um walls", &notes);
    assert_eq!(r.removed_fillers, 1);
    assert_eq!(r.cleaned, "Walls", "notes style does not close sentences with a period");

    // Non-English language has no filler list and no question repair.
    let zh = CleanupOptions::new(CleanupStyle::Polished).with_language(Some("zh"));
    let r = cleanup("um 你好", &zh);
    assert_eq!(r.removed_fillers, 0);
    assert_eq!(r.cleaned, "Um 你好.");
    assert!(filler_words(Some("de")).is_empty());

    // Verbatim is byte-identical even for exotic Unicode and all opt-in rules on.
    let exotic = "a\u{0000}b\r\n\t\u{200b}مرحبا\u{0301}😀  e\u{301} \u{feff}";
    let mut verbatim = CleanupOptions::new(CleanupStyle::Verbatim);
    verbatim.format_numbers = true;
    verbatim.resolve_self_corrections = true;
    verbatim.collapse_restarts = true;
    let r = cleanup(exotic, &verbatim);
    assert_eq!(r.cleaned, exotic);
    assert_eq!(r.raw, exotic);
    assert!(r.rules.is_empty());
    assert_eq!((r.removed_fillers, r.removed_restarts, r.resolved_self_corrections, r.formatted_times), (0, 0, 0, 0));
}

#[test]
fn cleanup_opt_in_rules_are_scoped_and_dimensions_stay_untouched() {
    // Time formatting off by default keeps the words (only spacing/capitalisation/closing).
    let off = cleanup_default("three p.m., actually four");
    assert_eq!(off.resolved_self_corrections, 0);
    assert_eq!(off.formatted_times, 0);
    assert_eq!(off.cleaned, "Three p.m., actually four.");
    assert!(off.cleaned.to_lowercase().contains("three p.m."));

    let mut on = CleanupOptions::default();
    on.format_numbers = true;
    for (raw, expected_fragment) in [
        ("three p.m.", "3 p.m."),
        ("three thirty p.m.", "3:30 p.m."),
        ("three forty-five p.m. walls", "3:45 p.m."),
        ("three o'clock", "3 o'clock"),
        ("three o’clock", "3 o'clock"),
        ("two forty p.m.", "2:40 p.m."),
    ] {
        let r = cleanup(raw, &on);
        assert_eq!(r.formatted_times, 1, "raw={raw:?}: {:?}", r.cleaned);
        assert!(r.cleaned.contains(expected_fragment), "raw={raw:?}: {:?}", r.cleaned);
        assert_eq!(digit_runs(&r.cleaned).len() > 0, true);
    }
    for raw in [
        "three thirty metres",
        "thirteen p.m.",
        "two forty",
        "two point four metres",
        "offset two forty",
        "3.5 m",
        "three p.m. walls",
    ] {
        let r = cleanup(raw, &on);
        if raw == "three p.m. walls" {
            assert_eq!(r.formatted_times, 1);
            assert!(r.cleaned.contains("3 p.m."));
        } else {
            assert_eq!(r.formatted_times, 0, "raw={raw:?} must not be reformatted: {:?}", r.cleaned);
            let lowered = r.cleaned.to_lowercase();
            assert!(lowered.contains(&raw.to_lowercase()), "raw={raw:?} changed: {:?}", r.cleaned);
        }
    }

    // Self-correction resolution is opt-in and only acts when something precedes the marker.
    let mut sc = CleanupOptions::default();
    sc.resolve_self_corrections = true;
    let r = cleanup("three p.m., actually four", &sc);
    assert_eq!(r.resolved_self_corrections, 1);
    assert_eq!(r.cleaned, "Four.");
    assert!(r.rules.contains(&CleanupRule::SelfCorrectionResolved));
    let r = cleanup("three p.m., no wait four", &sc);
    assert_eq!(r.resolved_self_corrections, 1);
    assert_eq!(r.cleaned, "Four.");
    let r = cleanup("three p.m., i mean four", &sc);
    assert_eq!(r.resolved_self_corrections, 1);
    assert_eq!(r.cleaned, "Four.");
    let r = cleanup("actually four", &sc);
    assert_eq!(r.resolved_self_corrections, 0);
    assert_eq!(r.cleaned, "Actually four.");
    let r = cleanup("no wait", &sc);
    assert_eq!(r.resolved_self_corrections, 0);
    assert_eq!(r.cleaned, "No wait.");

    // Restart collapsing is off by default and only collapses immediately repeated plain words.
    let off = cleanup_default("the the wall");
    assert_eq!(off.removed_restarts, 0);
    assert_eq!(off.cleaned, "The the wall.");
    let mut cr = CleanupOptions::default();
    cr.collapse_restarts = true;
    let r = cleanup("the the wall", &cr);
    assert_eq!(r.removed_restarts, 1);
    assert_eq!(r.cleaned, "The wall.");
    let r = cleanup("the the.", &cr);
    assert_eq!(r.removed_restarts, 0, "punctuated repeats are not plain words");
    let r = cleanup("The the", &cr);
    assert_eq!(r.removed_restarts, 1);
    assert_eq!(r.cleaned, "The.");
}

// ============================================================================
// TTS preparation
// ============================================================================

#[test]
fn tts_prep_preserves_numbers_markdown_units_and_abbreviations() {
    let opts = TtsPrepOptions::default();
    let r = prepare_tts_text("2*3 3.5m 50%", &opts);
    assert_eq!(r.spoken, "2 3 3.5 metres 50 percent");
    assert_eq!(digit_runs(&r.spoken), digit_runs("2*3 3.5m 50%"));
    assert_eq!(r.expanded_abbreviations, 2);
    assert!(r.stripped_markdown);
    assert!(!r.spoken.contains("23"), "markdown markers must never merge digits: {:?}", r.spoken);

    for (raw, expected) in [
        ("2*3", "2 3"),
        ("4.5*2", "4.5 2"),
        ("1~2", "1 2"),
        ("`code` **bold** _em_ ~~strike~~ a|b", "code bold em strike a b"),
        ("**2*3**", "2 3"),
        ("H_2_O 2_3", "H 2 O 2 3"),
    ] {
        let r = prepare_tts_text(raw, &opts);
        assert_eq!(r.spoken, expected, "raw={raw:?}");
        assert_eq!(digit_runs(&r.spoken), digit_runs(raw), "raw={raw:?}");
        assert!(r.stripped_markdown, "raw={raw:?}");
    }

    // Fenced code blocks are dropped; prose around them survives.
    let r = prepare_tts_text("before\n```\nlet x = 1;\n```\nafter", &opts);
    assert_eq!(r.spoken, "before after");
    assert!(r.stripped_markdown);
    let r = prepare_tts_text("```\nlet x = 1;\n```", &opts);
    assert_eq!(r.spoken, "");
    assert!(r.chunks.is_empty());
    let r = prepare_tts_text("```\nunclosed fence 42", &opts);
    assert_eq!(r.spoken, "");
    assert_eq!(digit_runs(&r.spoken).len(), 0);

    // HTML comments/tags, links/images, headings, list markers, quotes, table separators.
    let r = prepare_tts_text("hello <b>world</b> <!-- secret --> <3", &opts);
    assert_eq!(r.spoken, "hello world <3");
    assert!(r.stripped_markdown);
    assert!(!r.spoken.to_lowercase().contains("secret"));
    let r = prepare_tts_text("[docs](https://example.com/a) and [more](https://x/y.png)", &opts);
    assert_eq!(r.spoken, "docs and more");
    assert!(!r.spoken.contains("http"));
    let r = prepare_tts_text("|---|:--:|\n|a|b|\n# Title\n- item\n12. ordered\n> quote\nhttps://bare.example/x", &opts);
    assert_eq!(r.spoken, "a b Title item ordered quote");
    assert!(r.stripped_markdown);
    assert!(!r.spoken.contains("http"));

    // Units expand only with a numeric prefix or numeric previous token.
    for (raw, expected) in [
        ("3.5m", "3.5 metres"),
        ("3.5mm", "3.5 millimetres"),
        ("2m²", "2 square metres"),
        ("20°C", "20 degrees Celsius"),
        ("20°F", "20 degrees Fahrenheit"),
        ("5kg", "5 kilograms"),
        ("250ml", "250 millilitres"),
        ("10ft", "10 feet"),
        ("50%", "50 percent"),
        ("3.5 m.", "3.5 metres."),
        ("5 m", "5 metres"),
        ("5 m, 2 kg.", "5 metres, 2 kilograms."),
    ] {
        let r = prepare_tts_text(raw, &opts);
        assert_eq!(r.spoken, expected, "raw={raw:?}");
        assert!(r.expanded_abbreviations >= 1, "raw={raw:?}");
        assert_eq!(digit_runs(&r.spoken), digit_runs(raw), "raw={raw:?}");
    }
    for raw in ["m alone", "the m", "5 miles", "5 x", "M", "3.5MB"] {
        let r = prepare_tts_text(raw, &opts);
        assert_eq!(r.spoken, raw, "raw={raw:?} must not be unit-expanded");
        assert_eq!(r.expanded_abbreviations, 0, "raw={raw:?}");
    }

    // Abbreviations/operators.
    for (raw, expected) in [
        ("e.g. walls", "for example walls"),
        ("etc.", "et cetera."),
        ("vs. A", "versus A"),
        ("A & B", "A and B"),
        ("3 → 4", "3 to 4"),
    ] {
        let r = prepare_tts_text(raw, &opts);
        assert_eq!(r.spoken, expected, "raw={raw:?}");
        assert_eq!(r.expanded_abbreviations, 1, "raw={raw:?}");
        assert_eq!(digit_runs(&r.spoken), digit_runs(raw), "raw={raw:?}");
    }

    // expand_abbreviations=false: only markdown/whitespace handling; units/abbrev untouched.
    let no_expand = TtsPrepOptions {
        max_chars_per_chunk: 220,
        max_total_chars: 2000,
        expand_abbreviations: false,
    };
    let r = prepare_tts_text("3.5m e.g. 2*3", &no_expand);
    assert_eq!(r.spoken, "3.5m e.g. 2 3");
    assert_eq!(r.expanded_abbreviations, 0);
    assert!(r.stripped_markdown);
    assert_eq!(digit_runs(&r.spoken), digit_runs("3.5m e.g. 2*3"));
}

#[test]
fn tts_prep_strips_markdown_image_bang_prefix() {
    // Markdown image syntax keeps the alt text and drops the URL and the `!` marker.
    let r = prepare_tts_text("see ![img](https://x/y.png) here", &TtsPrepOptions::default());
    assert!(!r.spoken.contains('!'), "image marker `!` leaked into spoken text: {:?}", r.spoken);
    assert!(!r.spoken.contains("http"));
    assert!(r.spoken.contains("img"));
    assert!(r.stripped_markdown);
}

#[test]
fn tts_prep_ssml_limits_chunking_and_reply_synthesis() {
    let escaped = text_to_ssml("a&b<c>\"d'e");
    assert_eq!(
        escaped,
        "<speak version=\"1.0\" xmlns=\"http://www.w3.org/2001/10/synthesis\" xml:lang=\"en-US\">a&amp;b&lt;c&gt;&quot;d&apos;e</speak>"
    );
    let inner = &escaped[escaped.find('>').unwrap() + 1..escaped.rfind("</speak>").unwrap()];
    assert!(!inner.contains('<') && !inner.contains('>'));
    let r = prepare_tts_text("a < b > c", &TtsPrepOptions::default());
    for chunk in &r.chunks {
        assert_eq!(chunk.ssml, text_to_ssml(&chunk.text));
        assert!(chunk.ssml.contains("&lt;"));
        assert!(chunk.ssml.contains("&gt;"));
        assert_eq!(chunk.ssml, text_to_ssml(&chunk.text));
    }

    // Limits clamp to 1..=MAX_TTS_TEXT_CHARS.
    let tiny = TtsPrepOptions {
        max_chars_per_chunk: 0,
        max_total_chars: 0,
        expand_abbreviations: true,
    };
    let r = prepare_tts_text("hello world", &tiny);
    assert_eq!(r.spoken, "h");
    assert!(r.truncated);
    assert_eq!(r.chunks.len(), 1);
    assert_eq!(r.chunks[0].text, "h");

    let huge_limits = TtsPrepOptions {
        max_chars_per_chunk: 100_000,
        max_total_chars: 100_000,
        expand_abbreviations: true,
    };
    let long = "word ".repeat(2000);
    let r = prepare_tts_text(&long, &huge_limits);
    assert!(r.spoken.chars().count() <= MAX_TTS_TEXT_CHARS);
    assert_eq!(r.spoken.chars().count(), MAX_TTS_TEXT_CHARS.min(3999));
    assert!(r.truncated);
    for chunk in &r.chunks {
        assert!(!chunk.text.is_empty());
        assert!(chunk.text.chars().count() <= MAX_TTS_TEXT_CHARS, "chunk over provider cap: {}", chunk.text.len());
        assert_eq!(chunk.text.trim(), chunk.text);
        assert_eq!(chunk.ssml, text_to_ssml(&chunk.text));
    }
    let joined = r.chunks.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ");
    assert_eq!(joined, r.spoken);

    // Total limit clamps to the provider cap while smaller chunk limit yields multiple chunks.
    let small_chunks = TtsPrepOptions {
        max_chars_per_chunk: 100,
        max_total_chars: usize::MAX,
        expand_abbreviations: true,
    };
    let r = prepare_tts_text(&long, &small_chunks);
    assert!(r.spoken.chars().count() <= MAX_TTS_TEXT_CHARS);
    assert!(r.truncated);
    assert!(r.chunks.len() >= 2, "expected multiple chunks, got {}", r.chunks.len());
    for chunk in &r.chunks {
        assert!(!chunk.text.is_empty());
        assert!(chunk.text.chars().count() <= 100, "chunk {} chars over 100", chunk.text.chars().count());
        assert_eq!(chunk.ssml, text_to_ssml(&chunk.text));
    }
    let joined = r.chunks.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ");
    assert_eq!(joined, r.spoken);

    // synthesize_reply: empty / whitespace / markdown-only typed Config; provider not called.
    let provider = MockTts::new();
    for (text, needle) in [
        ("", "text is empty"),
        ("   \n\t ", "text is empty"),
        ("```\ncode\n```", "text is empty after TTS preparation"),
    ] {
        match synthesize_reply(&provider, text, &TtsPrepOptions::default()) {
            Err(SpeechError::Config(reason)) => assert!(reason.contains(needle), "{reason}"),
            other => panic!("expected Config for {text:?}, got {other:?}"),
        }
    }
    let reply = synthesize_reply(&provider, "**Walls** 3.5m at 2*3.", &TtsPrepOptions::default()).unwrap();
    assert_eq!(reply.audio.sample_rate, 16_000);
    assert_eq!(reply.audio.channels, 1);
    assert!(!reply.audio.pcm16.is_empty());
    assert_eq!(reply.audio.pcm16.len(), reply.prepared.chunks.iter().map(|c| provider.planned_samples(&c.text)).sum::<usize>());
    assert!(reply.prepared.spoken.contains("3.5 metres"));
    assert!(reply.prepared.spoken.contains("2 3"));
    assert!(!reply.prepared.spoken.contains("23"));
    assert!(!reply.prepared.spoken.contains('*'));

    // Provider returning too much audio trips the 2 MiB reply cap typed.
    struct BigProvider;
    impl TtsProvider for BigProvider {
        fn synthesize(&self, _text: &str) -> Result<AudioPcm, SpeechError> {
            Ok(AudioPcm {
                sample_rate: 16_000,
                channels: 1,
                pcm16: vec![7i16; 600_000],
            })
        }
    }
    let opts = TtsPrepOptions {
        max_chars_per_chunk: 10,
        max_total_chars: 100,
        expand_abbreviations: true,
    };
    match synthesize_reply(&BigProvider, "One sentence. Two sentence.", &opts) {
        Err(SpeechError::Limit { limit, .. }) => assert_eq!(limit, MAX_REPLY_SAMPLES_16K),
        other => panic!("expected Limit, got {other:?}"),
    }
    // Provider returning wrong format is refused typed Audio.
    struct WrongFormatProvider;
    impl TtsProvider for WrongFormatProvider {
        fn synthesize(&self, _text: &str) -> Result<AudioPcm, SpeechError> {
            Ok(AudioPcm { sample_rate: 8_000, channels: 1, pcm16: vec![1; 8] })
        }
    }
    match synthesize_reply(&WrongFormatProvider, "hello", &TtsPrepOptions::default()) {
        Err(SpeechError::Audio(_)) => {}
        other => panic!("expected Audio, got {other:?}"),
    }
}

// ============================================================================
// WAV / resampling / DSP bounds
// ============================================================================

fn wav_bytes(tag: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
    let block_align = channels.wrapping_mul(bits / 8);
    let byte_rate = rate.wrapping_mul(block_align as u32);
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36u32.wrapping_add(data.len() as u32))).to_le_bytes());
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

fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(id);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
    out
}

#[test]
fn wav_decode_refuses_adversarial_headers_and_handles_chunk_walking() {
    // Bad shorts/magics.
    assert!(matches!(decode_wav(&[]), Err(SpeechError::Audio(_))));
    assert!(matches!(decode_wav(b"RIFF"), Err(SpeechError::Audio(_))));
    assert!(matches!(decode_wav(b"RIFF\x24\x00\x00\x00WAVX"), Err(SpeechError::Audio(_))));
    let mut bad_magic = wav_bytes(1, 1, 16_000, 16, &[0, 0]);
    bad_magic[0] = b'X';
    assert!(matches!(decode_wav(&bad_magic), Err(SpeechError::Audio(_))));

    // Extreme header values refused typed before allocating.
    let pcm = [1u8, 0, 2, 0];
    for (label, bytes) in [
        ("rate 0", wav_bytes(1, 1, 0, 16, &pcm)),
        ("rate 1", wav_bytes(1, 1, 1, 16, &pcm)),
        ("rate 7999", wav_bytes(1, 1, MIN_AUDIO_SAMPLE_RATE - 1, 16, &pcm)),
        ("rate 192001", wav_bytes(1, 1, MAX_AUDIO_SAMPLE_RATE + 1, 16, &pcm)),
        ("rate u32::MAX", wav_bytes(1, 1, u32::MAX, 16, &pcm)),
        ("channels 0", wav_bytes(1, 0, 16_000, 16, &pcm)),
        ("channels 9", wav_bytes(1, 9, 16_000, 16, &[0; 18])),
        ("channels 65535", wav_bytes(1, 65535, 16_000, 16, &pcm)),
        ("bits 8", wav_bytes(1, 1, 16_000, 8, &pcm)),
        ("bits 24", wav_bytes(1, 1, 16_000, 24, &[0; 6])),
        ("bits 32", wav_bytes(1, 1, 16_000, 32, &[0; 8])),
        ("tag 2", wav_bytes(2, 1, 16_000, 16, &pcm)),
        ("tag 3", wav_bytes(3, 1, 16_000, 16, &pcm)),
        ("odd data", wav_bytes(1, 1, 16_000, 16, &[0, 0, 1])),
    ] {
        match decode_wav(&bytes) {
            Err(SpeechError::Audio(_)) => {}
            other => panic!("{label} must be refused as Audio, got {other:?}"),
        }
    }

    // Truncated chunk / missing chunks.
    let good = wav_bytes(1, 1, 16_000, 16, &pcm);
    let mut truncated = good[..good.len() - 1].to_vec();
    // Adjust data chunk size to still exceed available bytes.
    assert!(matches!(decode_wav(&truncated), Err(SpeechError::Audio(_))));
    truncated = b"RIFF\x10\x00\x00\x00WAVE".to_vec();
    assert!(matches!(decode_wav(&truncated), Err(SpeechError::Audio(_))));
    let mut no_data = Vec::new();
    no_data.extend_from_slice(b"RIFF\x24\x00\x00\x00WAVE");
    no_data.extend_from_slice(&chunk(b"fmt ", &[1, 0, 1, 0, 0x80, 0x3e, 0, 0, 0, 0x7d, 0, 0, 2, 0, 16, 0]));
    assert!(matches!(decode_wav(&no_data), Err(SpeechError::Audio(_))));
    let mut no_fmt = Vec::new();
    no_fmt.extend_from_slice(b"RIFF\x0c\x00\x00\x00WAVE");
    no_fmt.extend_from_slice(&chunk(b"data", &pcm));
    assert!(matches!(decode_wav(&no_fmt), Err(SpeechError::Audio(_))));

    // Header chunk declaring a huge body overflows/truncates: refused, no allocation.
    let mut huge = Vec::new();
    huge.extend_from_slice(b"RIFF\xff\xff\xff\xffWAVE");
    huge.extend_from_slice(b"data");
    huge.extend_from_slice(&u32::MAX.to_le_bytes());
    huge.extend_from_slice(&pcm);
    assert!(matches!(decode_wav(&huge), Err(SpeechError::Audio(_))));

    // Unknown chunks with odd sizes are word-aligned; data may precede fmt.
    let fmt_body = [1u8, 0, 1, 0, 0x80, 0x3e, 0, 0, 0, 0x7d, 0, 0, 2, 0, 16, 0];
    let mut walked = Vec::new();
    walked.extend_from_slice(b"RIFF\x00\x00\x00\x00WAVE");
    walked.extend_from_slice(&chunk(b"JUNK", b"odd"));
    walked.extend_from_slice(&chunk(b"data", &pcm));
    walked.extend_from_slice(&chunk(b"fmt ", &fmt_body));
    walked.extend_from_slice(&chunk(b"LIST", b"three"));
    let audio = decode_wav(&walked).expect("word-aligned unknown chunks + data-before-fmt");
    assert_eq!(audio.sample_rate, 16_000);
    assert_eq!(audio.channels, 1);
    assert_eq!(audio.pcm16, vec![1, 2]);

    // Empty data chunk is valid empty audio; prepare_pcm16_16k refuses empty input typed.
    let empty = decode_wav(&wav_bytes(1, 1, 16_000, 16, &[])).expect("empty data chunk is structurally valid");
    assert!(empty.pcm16.is_empty());
    assert!(matches!(prepare_pcm16_16k(&empty, None), Err(SpeechError::Audio(_))));

    // Valid extremes at the bounds.
    assert!(decode_wav(&wav_bytes(1, 8, MAX_AUDIO_SAMPLE_RATE, 16, &vec![0u8; 16])).is_ok());
    assert!(decode_wav(&wav_bytes(1, 1, MIN_AUDIO_SAMPLE_RATE, 16, &pcm)).is_ok());

    // Oversized buffer is refused by length before parsing.
    let oversize = vec![0u8; MAX_WAV_BYTES + 1];
    assert!(matches!(decode_wav(&oversize), Err(SpeechError::Limit { .. })));

    // File helpers: roundtrip and typed errors.
    let dir = tempdir().unwrap();
    let path = dir.path().join("tone.wav");
    let tone = AudioPcm { sample_rate: 48_000, channels: 2, pcm16: vec![100, -100, 200, -200] };
    write_wav(&path, &tone).unwrap();
    assert_eq!(read_wav(&path).unwrap(), tone);
    assert!(matches!(read_wav(&dir.path().join("missing.wav")), Err(SpeechError::Io { .. })));
    let invalid_path = dir.path().join("invalid.wav");
    fs::write(&invalid_path, b"not a wav").unwrap();
    assert!(matches!(read_wav(&invalid_path), Err(SpeechError::Audio(_))));
    assert!(matches!(
        write_wav(&dir.path().join("bad.wav"), &AudioPcm { sample_rate: 16_000, channels: 0, pcm16: vec![] }),
        Err(SpeechError::Audio(_))
    ));
    assert!(matches!(encode_wav(&AudioPcm { sample_rate: 16_000, channels: 2, pcm16: vec![1] }), Err(SpeechError::Audio(_))));
    let decoded = decode_wav(&encode_wav(&tone).unwrap()).unwrap();
    assert_eq!(decoded, tone);
}

#[test]
fn dsp_resample_downmix_trim_and_caps_are_bounded() {
    // Rate bounds.
    for (from, to) in [(0u32, 16_000u32), (1, 16_000), (7_999, 16_000), (16_000, 192_001), (u32::MAX, 16_000)] {
        assert!(matches!(resample_linear(&[1, 2, 3], from, to), Err(SpeechError::Audio(_))), "{from}->{to}");
    }
    assert_eq!(resample_linear(&[], 16_000, 16_000).unwrap(), Vec::<i16>::new());
    assert_eq!(resample_linear(&[], 8_000, 16_000).unwrap(), Vec::<i16>::new());
    let input: Vec<i16> = (0..37).map(|i| (i * 173 - 900) as i16).collect();
    assert_eq!(resample_linear(&input, 16_000, 16_000).unwrap(), input);
    for &(from, to) in &[(8_000u32, 16_000u32), (16_000, 8_000), (48_000, 16_000), (192_000, 8_000), (44_100, 16_000), (8_000, 48_000)] {
        let out = resample_linear(&input, from, to).unwrap();
        let expected = ((input.len() as u128 * to as u128 + from as u128 / 2) / from as u128).max(1) as usize;
        assert_eq!(out.len(), expected, "{from}->{to}");
        // Constant signal is preserved within rounding across all ratios.
        for c in [0i16, 1, -1, 1234, -1234, i16::MAX, i16::MIN] {
            let constant = vec![c; 23];
            let out = resample_linear(&constant, from, to).unwrap();
            assert!(out.iter().all(|&s| (s as i32 - c as i32).abs() <= 1), "constant {c} not preserved for {from}->{to}");
        }
    }
    // Output cap checked before allocation.
    let too_long = vec![0i16; (MAX_RESAMPLE_OUTPUT_SAMPLES / 24) + 1];
    match resample_linear(&too_long, 8_000, 192_000) {
        Err(SpeechError::Limit { what, .. }) => assert!(what.contains("resampled"), "{what}"),
        other => panic!("expected Limit, got {other:?}"),
    }

    // Downmix rounding/clamping and validation.
    assert!(matches!(downmix_to_mono(&[1, 2], 0), Err(SpeechError::Audio(_))));
    assert!(matches!(downmix_to_mono(&[1, 2, 3], 2), Err(SpeechError::Audio(_))));
    assert!(matches!(downmix_to_mono(&[1, 2, 3], 255), Err(SpeechError::Audio(_))));
    assert_eq!(downmix_to_mono(&[5], 1).unwrap(), vec![5]);
    assert_eq!(downmix_to_mono(&[i16::MAX, i16::MAX], 2).unwrap(), vec![i16::MAX]);
    assert_eq!(downmix_to_mono(&[i16::MIN, i16::MIN], 2).unwrap(), vec![i16::MIN]);
    assert_eq!(downmix_to_mono(&[0, 1], 2).unwrap(), vec![1], "0.5 rounds away from zero");
    assert_eq!(downmix_to_mono(&[0, -1], 2).unwrap(), vec![-1]);
    assert_eq!(downmix_to_mono(&[1, 0, 0, 0], 2).unwrap(), vec![1, 0]);
    assert_eq!(downmix_to_mono(&[1000, 0, 0, 0, 0, 0], 3).unwrap(), vec![333, 0]);

    // to_16k_mono: rejects invalid rates/channel counts/frame alignment before allocation.
    assert!(matches!(to_16k_mono(&AudioPcm { sample_rate: 7_999, channels: 1, pcm16: vec![0] }), Err(SpeechError::Audio(_))));
    assert!(matches!(to_16k_mono(&AudioPcm { sample_rate: 16_000, channels: 0, pcm16: vec![0] }), Err(SpeechError::Audio(_))));
    assert!(matches!(to_16k_mono(&AudioPcm { sample_rate: 16_000, channels: 2, pcm16: vec![0, 0, 0] }), Err(SpeechError::Audio(_))));
    // 480_001 frames at 8 kHz -> 960_002 samples at 16 kHz > 60 s cap, refused typed.
    let over = AudioPcm { sample_rate: 8_000, channels: 1, pcm16: vec![0i16; 480_001] };
    assert!(matches!(to_16k_mono(&over), Err(SpeechError::Limit { .. })));
    let stereo = AudioPcm { sample_rate: 48_000, channels: 2, pcm16: vec![100; 48_000 * 2] };
    let mono = to_16k_mono(&stereo).unwrap();
    assert_eq!(mono.sample_rate, TARGET_SAMPLE_RATE);
    assert_eq!(mono.channels, 1);
    assert_eq!(mono.pcm16.len(), 16_000);
    assert!(mono.pcm16.iter().all(|&s| s == 100));

    // trim_silence boundaries.
    assert!(trim_silence(&[], 100.0).is_empty());
    let samples = vec![0i16; 320];
    assert!(trim_silence(&samples, 1.0).is_empty());
    assert_eq!(trim_silence(&samples, 0.0).len(), 320);
    assert_eq!(trim_silence(&samples, -1.0).len(), 320);
    let mut mixed = vec![0i16; 160];
    mixed.extend(vec![1000i16; 160]);
    mixed.extend(vec![0i16; 160]);
    let trimmed = trim_silence(&mixed, 100.0);
    assert_eq!(trimmed.len(), 160);
    assert!(trimmed.iter().all(|&s| s == 1000));
    // Trailing partial frame is included when active.
    let mut tail = vec![0i16; 160];
    tail.extend(vec![500i16; 10]);
    assert_eq!(trim_silence(&tail, 100.0).len(), 10);

    // Caps.
    assert!(check_ptt_cap(&vec![0i16; MAX_PTT_SAMPLES]).is_ok());
    match check_ptt_cap(&vec![0i16; MAX_PTT_SAMPLES + 1]) {
        Err(SpeechError::Limit { limit, got, .. }) => assert_eq!((limit, got), (MAX_PTT_SAMPLES, MAX_PTT_SAMPLES + 1)),
        other => panic!("expected Limit, got {other:?}"),
    }
    assert!(matches!(prepare_pcm16_16k(&AudioPcm { sample_rate: 16_000, channels: 1, pcm16: vec![] }, None), Err(SpeechError::Audio(_))));
    // All-silence trimmed to nothing is typed Audio.
    let silent = AudioPcm { sample_rate: 16_000, channels: 1, pcm16: vec![0; 320] };
    assert!(matches!(prepare_pcm16_16k(&silent, Some(100.0)), Err(SpeechError::Audio(_))));
    // Trimmed utterance is returned as 16 kHz mono samples.
    let voiced = AudioPcm { sample_rate: 8_000, channels: 1, pcm16: vec![0; 8_000] };
    let prepared = prepare_pcm16_16k(&voiced, None).unwrap();
    assert_eq!(prepared.len(), 16_000);

    // Reply PCM validation.
    for (audio, needle) in [
        (AudioPcm { sample_rate: 8_000, channels: 1, pcm16: vec![1; 8] }, "16 kHz mono"),
        (AudioPcm { sample_rate: 16_000, channels: 2, pcm16: vec![1; 8] }, "16 kHz mono"),
        (AudioPcm { sample_rate: 16_000, channels: 1, pcm16: vec![] }, "empty"),
    ] {
        match check_reply_pcm(&audio) {
            Err(SpeechError::Audio(r)) => assert!(r.contains(needle), "{r}"),
            other => panic!("expected Audio({needle}), got {other:?}"),
        }
    }
    assert!(check_reply_pcm(&AudioPcm { sample_rate: 16_000, channels: 1, pcm16: vec![0; MAX_REPLY_SAMPLES_16K] }).is_ok());
    assert!(matches!(
        check_reply_pcm(&AudioPcm { sample_rate: 16_000, channels: 1, pcm16: vec![0; MAX_REPLY_SAMPLES_16K + 1] }),
        Err(SpeechError::Limit { .. })
    ));
}

// ============================================================================
// Model catalog invariants + URL validation
// ============================================================================

fn fake_entry(
    id: &str,
    filename: &str,
    url: &str,
    size_bytes: u64,
    sha256: Option<&str>,
    etag: Option<&str>,
) -> ModelEntry {
    ModelEntry {
        id: id.to_string(),
        name: format!("Test {id}"),
        engine: "transcribe.cpp".to_string(),
        filename: filename.to_string(),
        repo: "handy-computer/test-gguf".to_string(),
        revision: "0123456789abcdef0123456789abcdef01234567".to_string(),
        url: url.to_string(),
        sha256: sha256.map(|s| s.to_string()),
        etag: etag.map(|s| s.to_string()),
        size_bytes,
        quant: "Q8_0".to_string(),
        languages: vec!["en".to_string()],
        language_note: "English".to_string(),
        streaming: false,
        punctuation: true,
        itn: false,
        speed_note: "fast".to_string(),
        licence: "MIT".to_string(),
        licence_url: "https://example.com/L".to_string(),
        attribution: "test".to_string(),
        recommended: false,
        recommended_for: String::new(),
        notes: String::new(),
        verified: false,
        verified_at: String::new(),
    }
}

fn good_sha() -> String {
    "a".repeat(64)
}

fn catalog_json(entries: &[ModelEntry]) -> String {
    serde_json::json!({
        "schema": CATALOG_SCHEMA,
        "generated": "2027-01-01",
        "models": entries,
    })
    .to_string()
}

#[test]
fn embedded_catalog_and_entry_invariants_are_honest_and_validated() {
    let cat = ModelCatalog::load().expect("embedded catalog loads");
    assert!(cat.len() >= 10);
    let mut ids = HashSet::new();
    let mut urls = HashSet::new();
    let mut files = HashSet::new();
    for e in cat.entries() {
        assert!(!e.id.is_empty());
        assert!(e.id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')));
        assert!(ids.insert(e.id.clone()), "duplicate catalog id {}", e.id);
        assert!(urls.insert(e.url.clone()), "duplicate catalog url {}", e.url);
        assert!(files.insert(e.filename.clone()), "duplicate filename {}", e.filename);
        assert!(e.filename.starts_with(|c: char| c.is_ascii_alphanumeric()));
        assert!(e.filename.ends_with(".gguf"), "{}", e.id);
        assert!(!e.filename.contains("..") && !e.filename.contains('/') && !e.filename.contains('\\'));
        assert!(e.url.starts_with("https://huggingface.co/handy-computer/"), "{}: {}", e.id, e.url);
        assert!(validate_model_url(&e.url).is_ok(), "{} url invalid", e.id);
        assert!(e.url.contains(&e.repo), "{} url/repo mismatch", e.id);
        assert!(e.url.contains(&e.revision), "{} url must pin revision", e.id);
        assert!(e.url.ends_with(&e.filename), "{} url/filename mismatch", e.id);
        assert_eq!(e.revision.len(), 40, "{} revision", e.id);
        assert!(e.revision.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert!(e.size_bytes > 0, "{} size", e.id);
        match e.sha256.as_deref() {
            Some(sha) => {
                assert_eq!(sha.len(), 64, "{} sha length", e.id);
                assert!(sha.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{} sha format", e.id);
            }
            None => assert!(e.etag.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false), "{} unverifiable", e.id),
        }
        assert!(!e.licence.trim().is_empty(), "{} licence", e.id);
        assert!(!e.attribution.trim().is_empty(), "{} attribution", e.id);
        assert!(e.licence_url.starts_with("https://"), "{} licence_url", e.id);
        assert!(validate_model_url(&e.licence_url).is_ok(), "{} licence url invalid", e.id);
        assert!(!e.languages.is_empty(), "{} languages", e.id);
        assert!(e.languages.iter().all(|l| !l.trim().is_empty()), "{} empty language", e.id);
        assert_eq!(e.engine, "transcribe.cpp", "{} engine", e.id);
        e.validate().expect("entry validate");
    }
    // Raw JSON keys needed by UI/agent parity are present on every entry.
    let raw: serde_json::Value = serde_json::from_str(EMBEDDED_CATALOG).unwrap();
    assert_eq!(raw["schema"], CATALOG_SCHEMA);
    assert_eq!(raw["models"].as_array().unwrap().len(), cat.len());
    for m in raw["models"].as_array().unwrap() {
        for key in [
            "id", "name", "engine", "filename", "url", "sha256", "size_bytes", "languages",
            "streaming", "punctuation", "itn", "speed_note", "licence", "licence_url",
            "attribution", "recommended", "verified", "repo", "revision",
        ] {
            assert!(!m[key].is_null(), "missing key {key} in {}", m["id"]);
        }
    }

    // Entry validation matrix.
    let url = "https://huggingface.co/handy-computer/test-gguf/resolve/0123456789abcdef0123456789abcdef01234567/test-q8.gguf";
    assert!(fake_entry("ok", "test-q8.gguf", url, 10, Some(&good_sha()), None).validate().is_ok());
    assert!(fake_entry("etag", "test-q8.gguf", url, 10, None, Some("etag-1")).validate().is_ok());
    let bads: Vec<(&str, ModelEntry)> = vec![
        ("empty id", fake_entry("", "a.gguf", url, 10, Some(&good_sha()), None)),
        ("bad id chars", fake_entry("bad id!", "a.gguf", url, 10, Some(&good_sha()), None)),
        ("slash filename", fake_entry("id", "a/b.gguf", url, 10, Some(&good_sha()), None)),
        ("dotdot filename", fake_entry("id", "../a.gguf", url, 10, Some(&good_sha()), None)),
        ("reserved filename", fake_entry("id", "CON.gguf", url, 10, Some(&good_sha()), None)),
        ("zero size", fake_entry("id", "a.gguf", url, 0, Some(&good_sha()), None)),
        ("uppercase sha", fake_entry("id", "a.gguf", url, 10, Some(&good_sha().to_uppercase()), None)),
        ("short sha", fake_entry("id", "a.gguf", url, 10, Some("abcd"), None)),
        ("nonhex sha", fake_entry("id", "a.gguf", url, 10, Some(&"g".repeat(64)), None)),
        ("no verification", fake_entry("id", "a.gguf", url, 10, None, None)),
        ("blank etag", fake_entry("id", "a.gguf", url, 10, None, Some("   "))),
        ("http remote url", fake_entry("id", "a.gguf", "http://example.com/a.gguf", 10, Some(&good_sha()), None)),
        ("ftp url", fake_entry("id", "a.gguf", "ftp://example.com/a.gguf", 10, Some(&good_sha()), None)),
        ("loopback lookalike", fake_entry("id", "a.gguf", "http://localhost.evil.com/a.gguf", 10, Some(&good_sha()), None)),
    ];
    for (label, e) in bads {
        assert!(e.validate().is_err(), "entry case `{label}` must be refused");
    }
    // Catalog JSON structural refusals.
    assert!(ModelCatalog::from_json("{not json").is_err());
    assert!(ModelCatalog::from_json(&catalog_json(&[]).replace(CATALOG_SCHEMA, "scarpa.models/9")).is_err());
    let dup_a = fake_entry("dup", "a.gguf", url, 10, Some(&good_sha()), None);
    let dup_b = fake_entry("dup", "b.gguf", url, 10, Some(&good_sha()), None);
    match ModelCatalog::from_json(&catalog_json(&[dup_a, dup_b])) {
        Err(SpeechError::Config(r)) => assert!(r.contains("duplicate"), "{r}"),
        other => panic!("expected duplicate refusal, got {other:?}"),
    }
    // Missing required JSON field refused by strict serde decode.
    let mut v: serde_json::Value = serde_json::from_str(&catalog_json(&[fake_entry("id", "a.gguf", url, 10, Some(&good_sha()), None)])).unwrap();
    v["models"][0].as_object_mut().unwrap().remove("licence");
    assert!(ModelCatalog::from_json(&v.to_string()).is_err());
    let mut v2: serde_json::Value = serde_json::from_str(&catalog_json(&[fake_entry("id", "a.gguf", url, 10, Some(&good_sha()), None)])).unwrap();
    v2["models"][0].as_object_mut().unwrap().remove("url");
    assert!(ModelCatalog::from_json(&v2.to_string()).is_err());
}

#[test]
fn model_url_validation_accepts_only_https_or_exact_loopback() {
    for ok in [
        "https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/abc/parakeet-ultra-Q8_0.gguf",
        "https://example.com/model.gguf",
        "https://huggingface.co:443/x",
        "http://127.0.0.1/fixture.bin",
        "http://127.0.0.1:8080/fixture.bin",
        "http://localhost/fixture.bin",
        "http://localhost:9/fixture.bin",
        "http://[::1]/fixture.bin",
        "http://[::1]:8080/fixture.bin",
    ] {
        assert!(validate_model_url(ok).is_ok(), "{ok} should be accepted");
    }
    for bad in [
        "",
        "http://localhost.evil.com/fixture.bin",
        "http://localhost:80.evil.com/fixture.bin",
        "http://127.0.0.1.evil.com/fixture.bin",
        "http://127.0.0.1.nip.io/fixture.bin",
        "http://127.0.0.1@evil.com/fixture.bin",
        "http://localhost@evil.com/fixture.bin",
        "http://localhost:80@evil.com/fixture.bin",
        "http://[::1].evil.com/fixture.bin",
        "http://[::1]@evil.com/fixture.bin",
        "http://localhost./fixture.bin",
        "http://localhost:abc/fixture.bin",
        "http://localhost:0/fixture.bin",
        "http://localhost:65536/fixture.bin",
        "http://localhost?x=1",
        "http://192.168.1.5/fixture.bin",
        "http://0.0.0.0/fixture.bin",
        "http://127.0.0.2/fixture.bin",
        "https://",
        "https:///path",
        "https://:443/x",
        "https://user@example.com/model.gguf",
        "https://user:pass@example.com/model.gguf",
        "https://example.com/model with space.gguf",
        "https://example.com/\u{0000}",
        "ftp://example.com/model.gguf",
        "file:///tmp/model.gguf",
    ] {
        assert!(validate_model_url(bad).is_err(), "{bad:?} should be refused");
    }
}

// ============================================================================
// Download manager against a local loopback HTTP fixture
// ============================================================================

enum Behavior {
    Normal { body: Vec<u8>, support_range: bool, etag: Option<String> },
    Status(u16),
    Pinned206Full { body: Vec<u8> },
    DeclaredLength { body: Vec<u8>, declared: u64 },
    OverlongNoLength { body: Vec<u8> },
    StallAfterHeaders { declared: u64, prefix: Vec<u8>, stall: Duration },
}

struct FixtureServer {
    addr: SocketAddr,
    hits: Arc<Mutex<Vec<(String, Option<usize>)>>>,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl FixtureServer {
    fn start(behavior: Behavior) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let hits_t = hits.clone();
        let stop_t = stop.clone();
        let join = thread::spawn(move || {
            while !stop_t.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        handle_fixture(&mut stream, &behavior, &hits_t, &stop_t);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        FixtureServer { addr, hits, stop, join: Some(join) }
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }

    fn hits(&self) -> Vec<(String, Option<usize>)> {
        self.hits.lock().unwrap().clone()
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn handle_fixture(
    stream: &mut TcpStream,
    behavior: &Behavior,
    hits: &Arc<Mutex<Vec<(String, Option<usize>)>>>,
    stop: &Arc<AtomicBool>,
) {
    let mut request = Vec::new();
    let mut buf = [0u8; 512];
    loop {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                request.extend_from_slice(&buf[..n]);
                if request.windows(4).any(|w| w == b"\r\n\r\n") || request.len() > 16 * 1024 {
                    break;
                }
            }
        }
    }
    let text = String::from_utf8_lossy(&request);
    let line = text.lines().next().unwrap_or("").trim().to_string();
    let mut range: Option<usize> = None;
    for header in text.lines() {
        let lower = header.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("range:").map(str::trim) {
            if let Some(start) = rest.strip_prefix("bytes=").and_then(|b| b.strip_suffix('-')) {
                range = start.trim().parse::<usize>().ok();
            }
        }
    }
    hits.lock().unwrap().push((line.clone(), range));

    let write_head = |stream: &mut TcpStream, status: &str, extra: &str, len: usize| {
        let head = format!("HTTP/1.1 {status}\r\nContent-Length: {len}\r\nConnection: close\r\n{extra}\r\n");
        let _ = stream.write_all(head.as_bytes());
    };
    match behavior {
        Behavior::Status(code) => {
            write_head(stream, &format!("{code} Scripted"), "", 0);
            let _ = stream.flush();
        }
        Behavior::Pinned206Full { body } => {
            write_head(stream, "206 Partial Content", "Content-Range: bytes 0-0/*\r\n", body.len());
            let _ = stream.write_all(body);
            let _ = stream.flush();
        }
        Behavior::DeclaredLength { body, declared } => {
            write_head(stream, "200 OK", "", *declared as usize);
            let _ = stream.write_all(body);
            let _ = stream.flush();
        }
        Behavior::OverlongNoLength { body } => {
            let head = "HTTP/1.1 200 OK\r\nConnection: close\r\nAccept-Ranges: none\r\n\r\n";
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
            let _ = stream.flush();
        }
        Behavior::StallAfterHeaders { declared, prefix, stall } => {
            write_head(stream, "200 OK", "Accept-Ranges: none\r\n", *declared as usize);
            let _ = stream.write_all(prefix);
            let _ = stream.flush();
            let started = Instant::now();
            while !stop.load(Ordering::SeqCst) && started.elapsed() < *stall {
                thread::sleep(Duration::from_millis(10));
            }
        }
        Behavior::Normal { body, support_range, etag } => {
            let etag_line = etag.as_ref().map(|e| format!("ETag: {e}\r\n")).unwrap_or_default();
            if let Some(start) = range {
                if *support_range {
                    if start >= body.len() {
                        write_head(stream, "416 Range Not Satisfiable", &format!("Content-Range: bytes */{}\r\n", body.len()), 0);
                        let _ = stream.flush();
                        return;
                    }
                    let extra = format!(
                        "Content-Range: bytes {start}-{}/{}\r\nAccept-Ranges: bytes\r\n{etag_line}",
                        body.len() - 1,
                        body.len()
                    );
                    write_head(stream, "206 Partial Content", &extra, body.len() - start);
                    let _ = stream.write_all(&body[start..]);
                    let _ = stream.flush();
                    return;
                }
            }
            write_head(stream, "200 OK", &format!("Accept-Ranges: none\r\n{etag_line}"), body.len());
            let _ = stream.write_all(body);
            let _ = stream.flush();
        }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn fixture_body(len: usize, seed: u8) -> Vec<u8> {
    (0..len).map(|i| ((i * 17 + 13 + seed as usize) % 251) as u8).collect()
}

fn fast_options(idle: Duration, poll: Duration) -> DownloadOptions {
    DownloadOptions {
        connect_timeout: Duration::from_secs(2),
        response_timeout: Duration::from_secs(2),
        idle_timeout: idle,
        poll_interval: poll,
        max_total_duration: Some(Duration::from_secs(10)),
    }
}

fn dir_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    names.sort();
    names
}

fn assert_no_download_leftovers(dir: &Path, filename: &str) {
    let names = dir_names(dir);
    assert!(!names.iter().any(|n| n == &format!("{filename}.part")), "leftover .part: {names:?}");
    assert!(!names.iter().any(|n| n == &format!("{filename}.cancel")), "leftover .cancel: {names:?}");
    assert!(!names.iter().any(|n| n.starts_with("installed.json.") && n.ends_with(".tmp")), "leftover manifest tmp: {names:?}");
}

#[test]
fn download_resume_errors_timeouts_cancel_and_cleanup_are_typed() {
    let url_path = "/model.gguf";
    let body = fixture_body(1000, 3);
    let sha = sha256_hex(&body);

    // 1) Full-size `.part` already present: no network request, verified and installed.
    {
        let server = FixtureServer::start(Behavior::Normal { body: body.clone(), support_range: true, etag: None });
        let dir = tempdir().unwrap();
        let entry = fake_entry("resume-full", "resume-full.gguf", &server.url(url_path), body.len() as u64, Some(&sha), None);
        fs::write(part_path_for(dir.path(), &entry.filename), &body).unwrap();
        let mut progress: Vec<DownloadProgress> = Vec::new();
        let installed = download_entry_with_options(
            &entry,
            dir.path(),
            &fast_options(Duration::from_millis(200), Duration::from_millis(20)),
            &mut |p| progress.push(p.clone()),
            &CancelToken::new(),
        )
        .expect("full-size part installs without network");
        assert!(server.hits().is_empty(), "full-size part must not contact the server: {:?}", server.hits());
        assert_eq!(installed.sha256, sha);
        assert_eq!(progress.first().unwrap().phase, DownloadPhase::Started);
        assert_eq!(progress.first().unwrap().downloaded_bytes, body.len() as u64);
        assert!(progress.iter().any(|p| p.phase == DownloadPhase::Verifying));
        assert_eq!(fs::read(dir.path().join(&entry.filename)).unwrap(), body);
        assert_eq!(InstalledManifest::load(dir.path()).unwrap().models[&entry.id].sha256, sha);
        assert_no_download_leftovers(dir.path(), &entry.filename);
    }

    // 2) Server answers 206 to a full request (offset 0): typed Http, no leftovers.
    {
        let server = FixtureServer::start(Behavior::Pinned206Full { body: body.clone() });
        let dir = tempdir().unwrap();
        let entry = fake_entry("bad206", "bad206.gguf", &server.url(url_path), body.len() as u64, Some(&sha), None);
        let err = download_entry_with_options(
            &entry,
            dir.path(),
            &fast_options(Duration::from_millis(500), Duration::from_millis(20)),
            &mut |_| {},
            &CancelToken::new(),
        )
        .unwrap_err();
        match err {
            SpeechError::Http { reason, .. } => assert!(reason.contains("206"), "{reason}"),
            other => panic!("expected Http for 206-on-full, got {other:?}"),
        }
        assert_no_download_leftovers(dir.path(), &entry.filename);
        assert!(!dir.path().join(&entry.filename).exists());
        assert!(list_installed(dir.path()).unwrap().is_empty());
    }

    // 3) 416 when the partial is smaller than the pinned size: refused, partial removed.
    {
        let server = FixtureServer::start(Behavior::Status(416));
        let dir = tempdir().unwrap();
        let entry = fake_entry("range416", "range416.gguf", &server.url(url_path), body.len() as u64, Some(&sha), None);
        fs::write(part_path_for(dir.path(), &entry.filename), &body[..10]).unwrap();
        let err = download_entry_with_options(
            &entry,
            dir.path(),
            &fast_options(Duration::from_millis(500), Duration::from_millis(20)),
            &mut |_| {},
            &CancelToken::new(),
        )
        .unwrap_err();
        match err {
            SpeechError::Http { reason, .. } => assert!(reason.contains("416") || reason.contains("refused"), "{reason}"),
            other => panic!("expected Http for 416, got {other:?}"),
        }
        assert_eq!(server.hits().len(), 1);
        assert_eq!(server.hits()[0].1, Some(10), "resume request must carry Range: bytes=10-");
        assert_no_download_leftovers(dir.path(), &entry.filename);
    }

    // 4) Content-Length disagrees with pinned remaining bytes: refused typed.
    {
        let server = FixtureServer::start(Behavior::DeclaredLength { body: body.clone(), declared: body.len() as u64 + 5 });
        let dir = tempdir().unwrap();
        let entry = fake_entry("badlen", "badlen.gguf", &server.url(url_path), body.len() as u64, Some(&sha), None);
        let err = download_entry_with_options(
            &entry,
            dir.path(),
            &fast_options(Duration::from_millis(500), Duration::from_millis(20)),
            &mut |_| {},
            &CancelToken::new(),
        )
        .unwrap_err();
        match err {
            SpeechError::Http { reason, .. } => assert!(reason.contains("reports") && reason.contains("pins"), "{reason}"),
            other => panic!("expected Http length mismatch, got {other:?}"),
        }
        assert_no_download_leftovers(dir.path(), &entry.filename);
        assert!(!dir.path().join(&entry.filename).exists());
    }

    // 5) Server sends more bytes than pinned (close-delimited body longer than the pinned size):
    // aborted typed without writing a final file.
    {
        let mut extra = body.clone();
        extra.extend_from_slice(b"EXTRA-BYTES");
        let server = FixtureServer::start(Behavior::OverlongNoLength { body: extra });
        let dir = tempdir().unwrap();
        let entry = fake_entry("extra", "extra.gguf", &server.url(url_path), body.len() as u64, Some(&sha), None);
        let err = download_entry_with_options(
            &entry,
            dir.path(),
            &fast_options(Duration::from_millis(500), Duration::from_millis(20)),
            &mut |_| {},
            &CancelToken::new(),
        )
        .unwrap_err();
        match err {
            SpeechError::Http { reason, .. } => assert!(reason.contains("more than the pinned") || reason.contains("interrupted"), "{reason}"),
            other => panic!("expected Http for overlong body, got {other:?}"),
        }
        assert_no_download_leftovers(dir.path(), &entry.filename);
        assert!(!dir.path().join(&entry.filename).exists());
    }

    // 6) SHA mismatch leaves an existing installed copy + manifest untouched.
    {
        let other_body = fixture_body(1000, 9);
        let server = FixtureServer::start(Behavior::Normal { body: other_body.clone(), support_range: false, etag: None });
        let dir = tempdir().unwrap();
        let filename = "sha-keep.gguf";
        // First install a good copy under another id? Same file name is needed; install good model
        // with a simple manifest+file, then attempt an entry claiming the same filename with a
        // mismatching expected hash.
        let old_body = fixture_body(1000, 7);
        let old_sha = sha256_hex(&old_body);
        assert_ne!(old_sha, sha, "existing copy must not already match the pinned hash");
        let old_model = InstalledModel {
            id: "sha-keep".to_string(),
            file: filename.to_string(),
            sha256: old_sha.clone(),
            size_bytes: old_body.len() as u64,
            installed_at: "2027-01-01T00:00:00Z".to_string(),
            engine: "transcribe.cpp".to_string(),
            name: "Old".to_string(),
            source_url: "https://example.com/old".to_string(),
        };
        let mut manifest = InstalledManifest::default();
        manifest.models.insert("sha-keep".to_string(), old_model.clone());
        manifest.save(dir.path()).unwrap();
        fs::write(dir.path().join(filename), &old_body).unwrap();
        let entry = fake_entry("sha-keep", filename, &server.url(url_path), other_body.len() as u64, Some(&sha), None);
        let err = download_entry_with_options(
            &entry,
            dir.path(),
            &fast_options(Duration::from_millis(500), Duration::from_millis(20)),
            &mut |_| {},
            &CancelToken::new(),
        )
        .unwrap_err();
        match err {
            SpeechError::Http { reason, .. } => assert!(reason.contains("sha256 mismatch"), "{reason}"),
            other => panic!("expected Http sha mismatch, got {other:?}"),
        }
        assert_eq!(fs::read(dir.path().join(filename)).unwrap(), old_body);
        let manifest_after = InstalledManifest::load(dir.path()).unwrap();
        assert_eq!(manifest_after.models["sha-keep"], old_model);
        assert_no_download_leftovers(dir.path(), filename);
    }

    // 7) ETag-only entries never resume a leftover `.part`: full request without Range.
    {
        let new_body = fixture_body(800, 5);
        let server = FixtureServer::start(Behavior::Normal { body: new_body.clone(), support_range: true, etag: Some("\"5443482a-320\"".into()) });
        let dir = tempdir().unwrap();
        let entry = fake_entry("etag-noresume", "etag-noresume.gguf", &server.url(url_path), new_body.len() as u64, None, Some("5443482a-320"));
        fs::write(part_path_for(dir.path(), &entry.filename), b"stale partial bytes").unwrap();
        let installed = download_entry_with_options(
            &entry,
            dir.path(),
            &fast_options(Duration::from_millis(500), Duration::from_millis(20)),
            &mut |_| {},
            &CancelToken::new(),
        )
        .expect("etag-only download restarts fresh");
        assert_eq!(server.hits().len(), 1);
        assert_eq!(server.hits()[0].1, None, "ETag-only entries must not send Range");
        assert_eq!(fs::read(dir.path().join(&entry.filename)).unwrap(), new_body);
        assert_eq!(installed.sha256, sha256_hex(&new_body));
        assert_no_download_leftovers(dir.path(), &entry.filename);
    }

    // 8) Stalled body hits the idle timeout typed, bounded, cleaning partial/marker.
    {
        let server = FixtureServer::start(Behavior::StallAfterHeaders {
            declared: body.len() as u64,
            prefix: body[..10].to_vec(),
            stall: Duration::from_secs(5),
        });
        let dir = tempdir().unwrap();
        let entry = fake_entry("stall", "stall.gguf", &server.url(url_path), body.len() as u64, Some(&sha), None);
        let mut progress: Vec<DownloadProgress> = Vec::new();
        let started = Instant::now();
        let err = download_entry_with_options(
            &entry,
            dir.path(),
            &fast_options(Duration::from_millis(120), Duration::from_millis(20)),
            &mut |p| progress.push(p.clone()),
            &CancelToken::new(),
        )
        .unwrap_err();
        let elapsed = started.elapsed();
        match err {
            SpeechError::Timeout(reason) => assert!(reason.contains("stalled"), "{reason}"),
            other => panic!("expected Timeout for stalled body, got {other:?}"),
        }
        assert!(elapsed < Duration::from_secs(3), "stall timeout took {elapsed:?}");
        assert!(progress.iter().any(|p| p.phase == DownloadPhase::Started));
        assert_no_download_leftovers(dir.path(), &entry.filename);
        assert!(!dir.path().join(&entry.filename).exists());
        assert!(list_installed(dir.path()).unwrap().is_empty());
    }

    // 9) Cancel marker file during a stalled body stops promptly and cleans both files.
    {
        let server = FixtureServer::start(Behavior::StallAfterHeaders {
            declared: body.len() as u64,
            prefix: Vec::new(),
            stall: Duration::from_secs(5),
        });
        let dir = tempdir().unwrap();
        let entry = fake_entry("cancel-marker", "cancel-marker.gguf", &server.url(url_path), body.len() as u64, Some(&sha), None);
        let dir_path = dir.path().to_path_buf();
        let entry_t = entry.clone();
        let opts = fast_options(Duration::from_millis(5_000), Duration::from_millis(20));
        let handle = thread::spawn(move || {
            let start = Instant::now();
            let res = download_entry_with_options(
                &entry_t,
                &dir_path,
                &opts,
                &mut |_| {},
                &CancelToken::new(),
            );
            (res, start.elapsed())
        });
        // Wait until the download has created its `.part` (or time out defensively).
        let marker = download_marker_path(dir.path(), &entry.filename);
        let wait_start = Instant::now();
        while !part_path_for(dir.path(), &entry.filename).exists() && wait_start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(part_path_for(dir.path(), &entry.filename).exists(), "download did not start");
        fs::write(&marker, b"cancel\n").unwrap();
        let cancel_at = Instant::now();
        let (res, _) = handle.join().unwrap();
        assert!(cancel_at.elapsed() < Duration::from_secs(2), "cancel marker took {:?}", cancel_at.elapsed());
        match res.unwrap_err() {
            SpeechError::Cancelled(reason) => assert!(reason.contains("marker"), "{reason}"),
            other => panic!("expected Cancelled by marker, got {other:?}"),
        }
        assert_no_download_leftovers(dir.path(), &entry.filename);
        assert!(!marker.exists());
    }

    // 10) Pre-cancelled token refuses before contacting the server.
    {
        let server = FixtureServer::start(Behavior::Normal { body: body.clone(), support_range: true, etag: None });
        let dir = tempdir().unwrap();
        let entry = fake_entry("precancel", "precancel.gguf", &server.url(url_path), body.len() as u64, Some(&sha), None);
        let cancel = CancelToken::new();
        cancel.cancel();
        let err = download_entry_with_options(
            &entry,
            dir.path(),
            &fast_options(Duration::from_millis(200), Duration::from_millis(20)),
            &mut |_| {},
            &cancel,
        )
        .unwrap_err();
        assert!(matches!(err, SpeechError::Cancelled(_)), "{err:?}");
        assert!(server.hits().is_empty());
        assert_no_download_leftovers(dir.path(), &entry.filename);
        cancel.reset();
        assert!(!cancel.is_cancelled());
    }

    // 11) cancel_download helper: requires a .part for a catalog model, writes the marker.
    {
        let catalog = ModelCatalog::load().unwrap();
        let e = catalog.entries().first().unwrap().clone();
        let dir = tempdir().unwrap();
        match cancel_download(&e.id, dir.path()) {
            Err(SpeechError::Config(r)) => assert!(r.contains("no download is in progress"), "{r}"),
            other => panic!("expected Config with no .part, got {other:?}"),
        }
        fs::write(part_path_for(dir.path(), &e.filename), b"partial").unwrap();
        let marker = cancel_download(&e.id, dir.path()).unwrap();
        assert_eq!(marker, download_marker_path(dir.path(), &e.filename));
        assert!(marker.is_file());
        match cancel_download("no-such-model-id", dir.path()) {
            Err(SpeechError::Config(_)) => {}
            other => panic!("expected Config for unknown id, got {other:?}"),
        }
    }
}

#[test]
fn manifest_store_confines_paths_verifies_and_removes_in_order() {
    let dir = tempdir().unwrap();
    let body_a = b"model-a-bytes";
    let body_b = b"model-b-bytes!";
    fs::write(dir.path().join("model-a.gguf"), body_a).unwrap();
    fs::write(dir.path().join("model-b.gguf"), body_b).unwrap();
    let mut manifest = InstalledManifest::default();
    manifest.models.insert(
        "a".into(),
        InstalledModel {
            id: "a".into(),
            file: "model-a.gguf".into(),
            sha256: sha256_hex(body_a),
            size_bytes: body_a.len() as u64,
            installed_at: "2027-01-01T00:00:00Z".into(),
            engine: "transcribe.cpp".into(),
            name: "A".into(),
            source_url: "https://example.com/a".into(),
        },
    );
    manifest.models.insert(
        "b".into(),
        InstalledModel {
            id: "b".into(),
            file: "model-b.gguf".into(),
            sha256: sha256_hex(body_b),
            size_bytes: body_b.len() as u64,
            installed_at: "2027-01-01T00:00:00Z".into(),
            engine: "transcribe.cpp".into(),
            name: "B".into(),
            source_url: "https://example.com/b".into(),
        },
    );
    manifest.active = Some("a".into());
    manifest.save(dir.path()).unwrap();
    assert_eq!(InstalledManifest::load(dir.path()).unwrap(), manifest);
    // Manifest file schema; no temp siblings.
    let raw: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.path().join(INSTALLED_FILE)).unwrap()).unwrap();
    assert_eq!(raw["schema"], MANIFEST_SCHEMA);
    assert_eq!(raw["active"], "a");
    assert_eq!(dir_names(dir.path()), vec!["installed.json", "model-a.gguf", "model-b.gguf"]);

    // verify_installed checks size and SHA; resolve/active paths.
    assert_eq!(verify_installed(dir.path(), "a").unwrap().id, "a");
    assert_eq!(resolve_model("a", dir.path()).unwrap(), dir.path().join("model-a.gguf"));
    let (active_id, active_path) = resolve_active_model(dir.path()).unwrap().unwrap();
    assert_eq!(active_id, "a");
    assert_eq!(active_path, dir.path().join("model-a.gguf"));
    assert_eq!(set_active(dir.path(), "b").unwrap().id, "b");
    assert_eq!(resolve_active_model(dir.path()).unwrap().unwrap().0, "b");

    // Same-size tampered bytes are caught by verify_installed, not by resolve_model.
    fs::write(dir.path().join("model-a.gguf"), b"MODEL-A-BYTES").unwrap();
    assert!(resolve_model("a", dir.path()).is_ok(), "size matches; full hash check is verify_installed");
    match verify_installed(dir.path(), "a") {
        Err(SpeechError::Model { reason, .. }) => assert!(reason.contains("sha256 mismatch"), "{reason}"),
        other => panic!("expected Model sha mismatch, got {other:?}"),
    }
    // Size mismatch caught by resolve_model/set_active/verify.
    fs::write(dir.path().join("model-a.gguf"), b"short").unwrap();
    assert!(matches!(resolve_model("a", dir.path()), Err(SpeechError::Model { .. })));
    assert!(matches!(set_active(dir.path(), "a"), Err(SpeechError::Model { .. })));
    assert!(matches!(verify_installed(dir.path(), "a"), Err(SpeechError::Model { .. })));
    // Unknown ids typed Config.
    assert!(matches!(resolve_model("ghost", dir.path()), Err(SpeechError::Config(_))));
    assert!(matches!(set_active(dir.path(), "ghost"), Err(SpeechError::Config(_))));
    assert!(matches!(verify_installed(dir.path(), "ghost"), Err(SpeechError::Config(_))));
    assert!(matches!(remove_installed(dir.path(), "ghost"), Err(SpeechError::Config(_))));

    // Active model with missing file is a typed error, never a silent fallback to b.
    fs::remove_file(dir.path().join("model-a.gguf")).unwrap();
    fs::write(dir.path().join("stale-active.json"), b"").unwrap();
    let _ = fs::remove_file(dir.path().join("stale-active.json"));
    // Set active back to a while its file is missing is refused; simulate missing file after
    // selecting active by writing a manifest with active=a.
    let mut m2 = InstalledManifest::load(dir.path()).unwrap();
    m2.active = Some("a".into());
    m2.save(dir.path()).unwrap();
    match resolve_active_model(dir.path()) {
        Err(SpeechError::Model { path, reason }) => {
            assert!(path.ends_with("model-a.gguf"), "{path}");
            assert!(reason.contains("missing"), "{reason}");
        }
        other => panic!("active model with missing file must be typed Model, got {other:?}"),
    }
    assert_eq!(resolve_model("b", dir.path()).unwrap(), dir.path().join("model-b.gguf"));
    // resolve_model error names missing file.
    match resolve_model("a", dir.path()) {
        Err(SpeechError::Model { reason, .. }) => assert!(reason.contains("missing"), "{reason}"),
        other => panic!("expected Model missing, got {other:?}"),
    }

    // Remove ordering: manifest updated first, file + .part/.cancel siblings removed, active cleared.
    fs::write(dir.path().join("model-b.gguf.part"), b"part").unwrap();
    fs::write(dir.path().join("model-b.gguf.cancel"), b"cancel").unwrap();
    manifest = InstalledManifest::load(dir.path()).unwrap();
    manifest.active = Some("b".into());
    manifest.save(dir.path()).unwrap();
    let removed = remove_installed(dir.path(), "b").unwrap();
    assert_eq!(removed.id, "b");
    let after = InstalledManifest::load(dir.path()).unwrap();
    assert!(!after.models.contains_key("b"), "removed model entry must be gone");
    assert!(after.models.contains_key("a"), "other entries remain untouched");
    assert_eq!(after.models.len(), 1);
    assert!(after.active.is_none());
    assert!(!dir.path().join("model-b.gguf").exists());
    assert!(!dir.path().join("model-b.gguf.part").exists());
    assert!(!dir.path().join("model-b.gguf.cancel").exists());
    assert_eq!(dir_names(dir.path()), vec!["installed.json"]);
    assert!(matches!(remove_installed(dir.path(), "b"), Err(SpeechError::Config(_))));

    // Tampered manifest file path ("../") is refused by every path operation, nothing outside.
    let dir2 = tempdir().unwrap();
    let outside = dir2.path().parent().unwrap().join(format!("scarpa-outside-{}.gguf", std::process::id()));
    let _ = fs::write(&outside, b"outside");
    let mut evil = InstalledManifest::default();
    evil.models.insert(
        "evil".into(),
        InstalledModel {
            id: "evil".into(),
            file: "../evil.gguf".into(),
            sha256: sha256_hex(b"outside"),
            size_bytes: 7,
            installed_at: "2027-01-01T00:00:00Z".into(),
            engine: "transcribe.cpp".into(),
            name: "Evil".into(),
            source_url: "https://example.com/evil".into(),
        },
    );
    evil.active = Some("evil".into());
    evil.save(dir2.path()).unwrap();
    assert!(matches!(resolve_model("evil", dir2.path()), Err(SpeechError::Config(_))));
    assert!(matches!(verify_installed(dir2.path(), "evil"), Err(SpeechError::Config(_))));
    assert!(matches!(set_active(dir2.path(), "evil"), Err(SpeechError::Config(_))));
    assert!(matches!(remove_installed(dir2.path(), "evil"), Err(SpeechError::Config(_))));
    assert!(matches!(resolve_active_model(dir2.path()), Err(SpeechError::Config(_))));
    assert!(outside.exists(), "confinement failure must not delete outside files");
    let _ = fs::remove_file(&outside);

    // Corrupt / unknown-schema manifest is a typed Model error, never silently empty.
    let corrupt = tempdir().unwrap();
    fs::write(corrupt.path().join(INSTALLED_FILE), "{not json").unwrap();
    assert!(matches!(InstalledManifest::load(corrupt.path()), Err(SpeechError::Model { .. })));
    fs::write(corrupt.path().join(INSTALLED_FILE), r#"{"schema":"scarpa.models/9","models":{}}"#).unwrap();
    assert!(matches!(InstalledManifest::load(corrupt.path()), Err(SpeechError::Model { .. })));
    // Missing manifest is an empty manifest; missing directory disk_usage is 0.
    let missing_dir = dir2.path().join("nope");
    assert_eq!(InstalledManifest::load(&missing_dir).unwrap().models.len(), 0);
    assert_eq!(scarpa_speech::models::disk_usage(&missing_dir).unwrap(), 0);

    // Exact UTC timestamp formatting.
    for (secs, expected) in [
        (0u64, "1970-01-01T00:00:00Z"),
        (1_000_000_000, "2001-09-09T01:46:40Z"),
        (1_700_000_000, "2023-11-14T22:13:20Z"),
        (2_147_483_647, "2038-01-19T03:14:07Z"),
    ] {
        assert_eq!(format_unix_utc(secs), expected, "secs={secs}");
    }
}

// ============================================================================
// SCV1 edges
// ============================================================================

#[test]
fn scv1_wire_layout_validation_and_chunk_bounds() {
    // Manual header bytes are little-endian and exactly 25 bytes.
    let header = Scv1Header {
        seq: 0x0403_0201,
        timestamp_us: 0x0c0b_0a09_0807_0605,
        codec: SCV1_CODEC_PCM16,
        sample_rate: 16_000,
        payload_len: 4,
    };
    let payload = [0xFF, 0xFF, 0x01, 0x00]; // -1, 1
    let wired = encode_scv1(&header, &payload).unwrap();
    assert_eq!(wired.len(), SCV1_HEADER_LEN + payload.len());
    assert_eq!(&wired[0..4], b"SCV1");
    assert_eq!(&wired[4..8], &0x0403_0201u32.to_le_bytes());
    assert_eq!(&wired[8..16], &0x0c0b_0a09_0807_0605u64.to_le_bytes());
    assert_eq!(wired[16], 0);
    assert_eq!(&wired[17..21], &16_000u32.to_le_bytes());
    assert_eq!(&wired[21..25], &4u32.to_le_bytes());
    let frame = decode_scv1(&wired).unwrap();
    assert_eq!(frame.header, header);
    assert_eq!(frame.payload, payload);
    assert_eq!(frame.pcm16_samples().unwrap(), vec![-1, 1]);
    assert_eq!(frame.encode().unwrap(), wired);

    // encode_scv1_pcm16 matches the header contract.
    let pcm_wire = encode_scv1_pcm16(7, 1234, 16_000, &[-2, 3]).unwrap();
    let decoded = decode_scv1(&pcm_wire).unwrap();
    assert_eq!(decoded.header.seq, 7);
    assert_eq!(decoded.header.timestamp_us, 1234);
    assert_eq!(decoded.header.codec, SCV1_CODEC_PCM16);
    assert_eq!(decoded.header.sample_rate, 16_000);
    assert_eq!(decoded.pcm16_samples().unwrap(), vec![-2, 3]);

    // Validation refusals.
    let bad_headers: Vec<(&str, Scv1Header)> = vec![
        ("unknown codec", Scv1Header { codec: 2, ..header }),
        ("rate low", Scv1Header { sample_rate: 7_999, ..header }),
        ("rate high", Scv1Header { sample_rate: 48_001, ..header }),
        ("rate 0", Scv1Header { sample_rate: 0, ..header }),
        ("empty payload", Scv1Header { payload_len: 0, ..header }),
        ("oversize payload", Scv1Header { payload_len: (MAX_SCV1_PAYLOAD_BYTES + 1) as u32, ..header }),
        ("odd pcm16", Scv1Header { payload_len: 3, ..header }),
    ];
    for (label, h) in &bad_headers {
        assert!(validate_scv1_header(h).is_err(), "{label} must be refused");
    }
    // Opus payloads may have odd length; pcm16_samples on Opus is Unsupported.
    let opus_header = Scv1Header { codec: SCV1_CODEC_OPUS, payload_len: 3, ..header };
    assert!(validate_scv1_header(&opus_header).is_ok());
    let opus = decode_scv1(&encode_scv1(&opus_header, &[1, 2, 3]).unwrap()).unwrap();
    assert!(matches!(opus.pcm16_samples(), Err(SpeechError::Unsupported(_))));
    // Header/payload length mismatch on encode.
    assert!(matches!(encode_scv1(&header, &[1, 2]), Err(SpeechError::Audio(_))));
    // Decode structural refusals.
    assert!(matches!(decode_scv1(&wired[..SCV1_HEADER_LEN - 1]), Err(SpeechError::Audio(_))));
    let mut bad_magic = wired.clone();
    bad_magic[0] = b'X';
    assert!(matches!(decode_scv1(&bad_magic), Err(SpeechError::Audio(_))));
    let mut trailing = wired.clone();
    trailing.push(0);
    assert!(matches!(decode_scv1(&trailing), Err(SpeechError::Audio(_))));
    let mut odd_pcm = wire_with_payload(&header, &[1, 2, 3]);
    // craft header declaring 3-byte PCM16 payload explicitly
    odd_pcm[21..25].copy_from_slice(&3u32.to_le_bytes());
    assert!(matches!(decode_scv1(&odd_pcm), Err(SpeechError::Audio(_))));
    let empty_payload = wire_with_payload(&header, &[]);
    assert!(matches!(decode_scv1(&empty_payload), Err(SpeechError::Audio(_))));

    // Chunking bounds and errors.
    let samples: Vec<i16> = (0..10).map(|i| i as i16 - 5).collect();
    assert!(matches!(chunk_pcm16_16k(&[], 4, 1, 0), Err(SpeechError::Audio(_))));
    assert!(matches!(chunk_pcm16_16k(&samples, 0, 1, 0), Err(SpeechError::Config(_))));
    let too_many = MAX_TTS_CHUNK_BYTES / 2;
    assert!(chunk_pcm16_16k(&samples, too_many, 1, 0).is_ok());
    assert!(matches!(chunk_pcm16_16k(&samples, too_many + 1, 1, 0), Err(SpeechError::Limit { .. })));
    // seq overflow when more than one chunk is needed.
    assert!(matches!(chunk_pcm16_16k(&samples, 4, u32::MAX, 0), Err(SpeechError::Limit { .. })));
    // starting exactly at u32::MAX with one chunk is fine.
    let one = chunk_pcm16_16k(&samples[..4], 4, u32::MAX, 0).unwrap();
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].header.seq, u32::MAX);
    // timestamp overflow.
    assert!(matches!(chunk_pcm16_16k(&samples, 4, 1, u64::MAX), Err(SpeechError::Limit { .. })));
    // Timestamp formula: offset k samples -> start + k*125/2 (integer floor).
    let frames = chunk_pcm16_16k(&samples, 3, 10, 1_000_000).unwrap();
    assert_eq!(frames.len(), 4);
    for (k, f) in frames.iter().enumerate() {
        assert_eq!(f.header.seq, 10 + k as u32);
        assert_eq!(f.header.timestamp_us, 1_000_000 + ((k * 3) as u64 * 125) / 2);
        assert_eq!(f.header.codec, SCV1_CODEC_PCM16);
        assert_eq!(f.header.sample_rate, 16_000);
        assert!(f.payload.len() <= 3 * 2);
        assert_eq!(f.payload.len() % 2, 0);
    }
    // Concatenating decoded payloads reproduces the input samples.
    let mut roundtrip = Vec::new();
    for f in &frames {
        roundtrip.extend(f.pcm16_samples().unwrap());
    }
    assert_eq!(roundtrip, samples);
    let encoded = chunk_pcm16_16k_encoded(&samples, 3, 10, 1_000_000).unwrap();
    assert_eq!(encoded.len(), frames.len());
    for (bytes, f) in encoded.iter().zip(&frames) {
        assert_eq!(decode_scv1(bytes).unwrap(), *f);
    }
}

fn wire_with_payload(header: &Scv1Header, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"SCV1");
    out.extend_from_slice(&header.seq.to_le_bytes());
    out.extend_from_slice(&header.timestamp_us.to_le_bytes());
    out.push(header.codec);
    out.extend_from_slice(&header.sample_rate.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

// ============================================================================
// Transcribe subprocess: argv safety, stdout parsing, temp WAV cleanup, timeout
// ============================================================================

/// A fake transcribe binary that exits 0 with no output, built for the host platform:
/// a `.cmd` batch on Windows, an executable `#!/bin/sh` script on macOS/Linux.
fn fake_transcribe_ok(dir: &Path, name: &str) -> PathBuf {
    #[cfg(windows)]
    {
        let path = dir.join(format!("{name}.cmd"));
        fs::write(&path, b"@echo off\r\nexit /b 0\r\n").unwrap();
        path
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        fs::write(&path, b"#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
}

#[test]
fn transcribe_argv_stdout_temp_cleanup_and_timeout() {
    let dir = tempdir().unwrap();
    let bin = fake_transcribe_ok(dir.path(), "fake-transcribe");
    let model = dir.path().join("-模型 model 'x' &.gguf");
    fs::write(&model, b"fake").unwrap();
    let wav = Path::new("-weird wav 'q' & 100%.wav");

    // Auto: no -l; vocabulary trimmed/dropped empties and joined; threads only when > 0;
    // every path stays one OsString argument (no shell splitting).
    let p = TranscribeCppAsr::new(&bin, &model, AsrLanguage::Auto)
        .unwrap()
        .with_vocabulary(vec!["  wall ", "", "soffit", "   "])
        .with_threads(3)
        .with_timeout_ms(250);
    let args: Vec<String> = p.args_for(wav).into_iter().map(|a| a.to_string_lossy().into_owned()).collect();
    assert_eq!(
        args,
        vec![
            "-q".to_string(),
            "-m".to_string(),
            model.to_string_lossy().into_owned(),
            "--vocabulary".to_string(),
            "wall,soffit".to_string(),
            "--threads".to_string(),
            "3".to_string(),
            wav.to_string_lossy().into_owned(),
        ]
    );
    assert_eq!(p.timeout_ms(), 250);

    // English adds -l en; zero threads and empty vocabulary omit their flags.
    let en = TranscribeCppAsr::new(&bin, &model, AsrLanguage::English)
        .unwrap()
        .with_language(AsrLanguage::English)
        .with_threads(0)
        .with_vocabulary(Vec::<String>::new())
        .with_timeout(Duration::from_millis(0));
    let args: Vec<String> = en.args_for(wav).into_iter().map(|a| a.to_string_lossy().into_owned()).collect();
    assert_eq!(
        args,
        vec![
            "-q".to_string(),
            "-m".to_string(),
            model.to_string_lossy().into_owned(),
            "-l".to_string(),
            "en".to_string(),
            wav.to_string_lossy().into_owned(),
        ]
    );
    assert_eq!(en.timeout_ms(), DEFAULT_TRANSCRIBE_TIMEOUT_MS);
    assert_eq!(en.clone().with_timeout(Duration::from_millis(777)).timeout_ms(), 777);
    assert_eq!(en.with_timeout_ms(0).timeout_ms(), DEFAULT_TRANSCRIBE_TIMEOUT_MS);
    assert!(bin.is_file());

    // Constructor validates binary/model paths typed (missing or directory).
    for (label, b, m) in [
        ("missing bin", dir.path().join("no-bin"), model.clone()),
        ("missing model", bin.clone(), dir.path().join("no-model.gguf")),
        ("bin is dir", dir.path().to_path_buf(), model.clone()),
        ("model is dir", bin.clone(), dir.path().to_path_buf()),
    ] {
        match TranscribeCppAsr::new(&b, &m, AsrLanguage::Auto) {
            Err(SpeechError::Model { .. }) => {}
            other => panic!("case {label}: expected Model error, got {other:?}"),
        }
    }

    // stdout parsing: first text line, prefix whitespace, `(empty)`, CRLF, unicode, no line.
    assert_eq!(parse_transcribe_stdout("text: hello").as_deref(), Some("hello"));
    assert_eq!(parse_transcribe_stdout("  text:   padded  \r\nrest").as_deref(), Some("padded"));
    assert_eq!(parse_transcribe_stdout("log\ntext: first\ntext: second\n").as_deref(), Some("first"));
    assert_eq!(parse_transcribe_stdout("text: (empty)\n").as_deref(), Some(""));
    assert_eq!(parse_transcribe_stdout("text:\n").as_deref(), Some(""));
    assert_eq!(parse_transcribe_stdout("text: 墙体 2*3\n").as_deref(), Some("墙体 2*3"));
    assert_eq!(parse_transcribe_stdout("no transcript here\n"), None);
    assert_eq!(parse_transcribe_stdout("text: (empty) trailing"), Some("(empty) trailing".to_string()));

    // Fake success child: transcript metadata, bounded runtime, no temp WAV left behind.
    // (Only this test in this binary touches the OS temp `scarpa-speech-asr-*` files.)
    let ok_script = common::output_script(dir.path(), "ok-engine", Some("text: hello from fake"), 0, 0);
    let model2 = dir.path().join("model.gguf");
    fs::write(&model2, b"fake").unwrap();
    let before_files = common::temp_asr_files();
    let provider = TranscribeCppAsr::new(&ok_script, &model2, AsrLanguage::English)
        .unwrap()
        .with_timeout_ms(5_000);
    let transcript = provider.transcribe(&vec![0i16; 16_000]).expect("fake success");
    assert_eq!(transcript.text, "hello from fake");
    assert_eq!(transcript.language.as_deref(), Some("en"));
    assert_eq!(transcript.duration_ms, 1_000);
    let auto_provider = TranscribeCppAsr::new(&ok_script, &model2, AsrLanguage::Auto).unwrap();
    let transcript_auto = auto_provider.transcribe(&vec![0i16; 800]).unwrap();
    assert_eq!(transcript_auto.language, None);
    assert_eq!(transcript_auto.duration_ms, 50);
    let leaked: Vec<String> = common::temp_asr_files().into_iter().filter(|n| !before_files.contains(n)).collect();
    assert!(leaked.is_empty(), "temp WAV leaked after success: {leaked:?}");

    // Empty/oversize audio rejected before spawning; cancel token short-circuits.
    assert!(matches!(provider.transcribe(&[]), Err(SpeechError::Audio(_))));
    assert!(matches!(provider.transcribe(&vec![0i16; MAX_PTT_SAMPLES + 1]), Err(SpeechError::Limit { .. })));
    let cancel = CancelToken::new();
    cancel.cancel();
    let cancelled = provider.clone().with_cancel_token(cancel);
    assert!(matches!(cancelled.transcribe(&[0i16; 160]), Err(SpeechError::Cancelled(_))));

    // Failing child: typed Recognition error with stderr detail, temp WAV cleaned.
    let fail_script = common::failing_script(dir.path(), "fail-engine");
    let failing = TranscribeCppAsr::new(&fail_script, &model2, AsrLanguage::Auto).unwrap();
    let before_files = common::temp_asr_files();
    match failing.transcribe(&[0i16; 160]) {
        Err(SpeechError::Recognition(reason)) => {
            assert!(reason.contains("boom"), "{reason}");
            assert!(reason.contains("exit code 3"), "{reason}");
        }
        other => panic!("expected Recognition, got {other:?}"),
    }
    let leaked: Vec<String> = common::temp_asr_files().into_iter().filter(|n| !before_files.contains(n)).collect();
    assert!(leaked.is_empty(), "temp WAV leaked after failure: {leaked:?}");

    // Sleeping child with a short timeout: typed Timeout, killed, temp WAV cleaned.
    let marker = dir.path().join("never-written.txt");
    let slow = common::slow_script(dir.path(), "slow-engine", 2, &marker);
    let timeout_provider = TranscribeCppAsr::new(&slow, &model2, AsrLanguage::Auto)
        .unwrap()
        .with_timeout_ms(150);
    let before_files = common::temp_asr_files();
    let start = Instant::now();
    match timeout_provider.transcribe(&[0i16; 160]) {
        Err(SpeechError::Timeout(reason)) => assert!(reason.contains("150 ms"), "{reason}"),
        other => panic!("expected Timeout, got {other:?}"),
    }
    let elapsed = start.elapsed();
    assert!(elapsed >= Duration::from_millis(100) && elapsed < Duration::from_secs(2), "timeout elapsed {elapsed:?}");
    let leaked: Vec<String> = common::temp_asr_files().into_iter().filter(|n| !before_files.contains(n)).collect();
    assert!(leaked.is_empty(), "temp WAV leaked after timeout: {leaked:?}");
    assert!(!marker.exists(), "timed-out child must be killed before it completes");
}
