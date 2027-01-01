//! TTS text preparation tests: markdown/code strip, units/abbreviations, chunking, SSML, caps.

use std::sync::Mutex;

use proptest::prelude::*;
use scarpa_speech::tts_prep::{
    prepare_tts_text, synthesize_reply, text_to_ssml, TtsPrepOptions,
};
use scarpa_speech::{
    AudioPcm, MockTts, SpeechError, TtsProvider, MAX_REPLY_SAMPLES_16K, MAX_TTS_TEXT_CHARS,
};

fn prep(text: &str) -> scarpa_speech::PreparedTts {
    prepare_tts_text(text, &TtsPrepOptions::default())
}

#[test]
fn strips_markdown_headings_emphasis_links_and_lists() {
    let r = prep("# Plan\n\n**Walls** are _thick_ and `soffit` is [here](https://example.com/x).\n\n- first item\n1. second item\n> quoted line");
    assert!(r.stripped_markdown);
    assert!(!r.spoken.contains('#'));
    assert!(!r.spoken.contains('*'));
    assert!(!r.spoken.contains('`'));
    assert!(!r.spoken.contains("https://"));
    assert!(r.spoken.contains("Walls are thick and soffit is here."), "spoken={:?}", r.spoken);
    assert!(r.spoken.contains("first item"));
    assert!(r.spoken.contains("second item"));
    assert!(r.spoken.contains("quoted line"));
    assert_eq!(r.chunks.len(), 1);
    assert_eq!(r.chunks[0].text, r.spoken);
}

#[test]
fn markdown_image_bang_prefix_is_dropped_with_the_url() {
    // Image syntax `![alt](url)` keeps alt text, drops the URL and the `!` marker; the
    // bang in the prefix must not leak into the spoken text ("see !img here" regression).
    let r = prep("see ![img](https://x/y.png) here");
    assert_eq!(r.spoken, "see img here");
    assert!(!r.spoken.contains('!'), "image marker leaked: {:?}", r.spoken);
    assert!(!r.spoken.contains("http"));
    assert!(r.stripped_markdown);
    // Multiple images and a normal link in one line.
    let r = prep("![first](https://a/1.png) then ![second](https://b/2.png) and [label](https://c/3)");
    assert_eq!(r.spoken, "first then second and label");
    // A real exclamation mark not followed by `[` is kept.
    assert_eq!(prep("wow! look [here](https://x/y)").spoken, "wow! look here");
    assert_eq!(prep("done!").spoken, "done!");
}

#[test]
fn fenced_code_blocks_are_not_read_aloud() {
    let r = prep("Run this:\n```rust\nfn main() { panic!(\"secret code\"); }\n```\nThen stop.");
    assert!(r.stripped_markdown);
    assert!(!r.spoken.contains("panic"));
    assert!(!r.spoken.contains("secret code"));
    assert_eq!(r.spoken, "Run this: Then stop.");
    // Tilde fences too.
    let r = prep("a\n~~~\ncode here\n~~~\nb");
    assert_eq!(r.spoken, "a b");
    // Inline code ticks are stripped, content kept.
    assert_eq!(prep("call `build` now").spoken, "call build now");
}

#[test]
fn strips_html_comments_tags_and_bare_urls() {
    let r = prep("Hello <!-- hidden comment --> <b>world</b> see https://example.com/a?b=1 now");
    assert!(r.stripped_markdown);
    assert_eq!(r.spoken, "Hello world see now");
    // A math expression with < is not mistaken for a tag.
    let r = prep("x < 5 and y > 2");
    assert_eq!(r.spoken, "x < 5 and y > 2");
    // Table separator rows vanish, pipes become spaces.
    let r = prep("| Name | Value |\n|---|---|\n| wall | 3.5 |");
    assert_eq!(r.spoken, "Name Value wall 3.5");
}

#[test]
fn expands_units_and_abbreviations_without_changing_numbers() {
    let r = prep("The wall is 3.5m wide, 50% done, 5 kg, 20°C, and 250mm thick (e.g. brick, etc.) & more.");
    assert!(r.expanded_abbreviations > 0);
    assert!(r.spoken.contains("3.5 metres"), "spoken={:?}", r.spoken);
    assert!(r.spoken.contains("50 percent"));
    assert!(r.spoken.contains("5 kilograms"));
    assert!(r.spoken.contains("20 degrees Celsius"));
    assert!(r.spoken.contains("250 millimetres"));
    assert!(r.spoken.contains("for example"));
    assert!(r.spoken.contains("et cetera)"), "spoken={:?}", r.spoken);
    assert!(r.spoken.contains("and more"));
    // Sentence-final "etc." keeps a period.
    assert_eq!(prep("sofa, chair, etc.").spoken, "sofa, chair, et cetera.");
    // Numbers are never converted to words or rounded.
    assert!(r.spoken.contains("3.5"));
    assert!(r.spoken.contains("50"));
    // Separate unit token after a number.
    assert_eq!(prep("a 5 m span, 10 km away").spoken, "a 5 metres span, 10 kilometres away");
    // "m" not after a number is left alone.
    assert_eq!(prep("m is a letter").spoken, "m is a letter");
    // i.e. / vs. / arrow / approx.
    assert_eq!(prep("i.e. this vs. that → done").spoken, "that is this versus that to done");
    // Disabled: nothing expanded.
    let r = prepare_tts_text(
        "5m and e.g. etc.",
        &TtsPrepOptions {
            expand_abbreviations: false,
            ..TtsPrepOptions::default()
        },
    );
    assert_eq!(r.expanded_abbreviations, 0);
    assert_eq!(r.spoken, "5m and e.g. etc.");
}

#[test]
fn chunks_long_replies_at_sentence_boundaries() {
    let sentence = "The soffit is two point four metres above the floor.";
    let text = (0..12).map(|_| sentence).collect::<Vec<_>>().join(" ");
    let options = TtsPrepOptions {
        max_chars_per_chunk: 120,
        max_total_chars: 10_000,
        expand_abbreviations: true,
    };
    let r = prepare_tts_text(&text, &options);
    assert!(!r.truncated);
    assert!(r.chunks.len() >= 5, "chunks={}", r.chunks.len());
    for chunk in &r.chunks {
        assert!(chunk.text.chars().count() <= 120, "chunk too long: {}", chunk.text.len());
        assert!(!chunk.text.trim().is_empty());
        assert!(chunk.ssml.starts_with("<speak "));
        assert!(chunk.ssml.ends_with("</speak>"));
    }
    // Rejoining chunks with spaces gives back the spoken text.
    let joined = r.chunks.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ");
    assert_eq!(joined, r.spoken);
    // Sentences are not split mid-sentence here (every chunk ends with a period).
    for chunk in &r.chunks {
        assert!(chunk.text.ends_with('.'), "chunk split mid-sentence: {:?}", chunk.text);
    }
}

#[test]
fn long_single_sentence_splits_on_words_and_huge_token_hard_splits() {
    let words: Vec<String> = (0..40).map(|i| format!("word{i}")).collect();
    let text = words.join(" ");
    let options = TtsPrepOptions {
        max_chars_per_chunk: 40,
        max_total_chars: 10_000,
        expand_abbreviations: true,
    };
    let r = prepare_tts_text(&text, &options);
    assert!(r.chunks.len() > 3);
    for chunk in &r.chunks {
        assert!(chunk.text.chars().count() <= 40);
        assert!(chunk.text.starts_with("word"));
    }
    let joined = r.chunks.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ");
    assert_eq!(joined, text);

    // A single 100-char token with a 32-char chunk limit -> hard split, no panic, unicode safe.
    let huge = "é".repeat(100);
    let options = TtsPrepOptions {
        max_chars_per_chunk: 32,
        max_total_chars: 10_000,
        expand_abbreviations: true,
    };
    let r = prepare_tts_text(&huge, &options);
    assert_eq!(r.chunks.len(), 4);
    assert!(r.chunks.iter().all(|c| c.text.chars().count() <= 32));
    assert_eq!(
        r.chunks.iter().map(|c| c.text.as_str()).collect::<String>(),
        huge
    );
}

#[test]
fn cap_total_truncates_at_word_boundary_and_flags_it() {
    let text = "one two three four five six seven eight nine ten";
    let options = TtsPrepOptions {
        max_chars_per_chunk: 100,
        max_total_chars: 20,
        expand_abbreviations: true,
    };
    let r = prepare_tts_text(text, &options);
    assert!(r.truncated);
    assert_eq!(r.spoken, "one two three four");
    assert_eq!(r.chunks.len(), 1);
    // No truncation under the cap.
    let r = prepare_tts_text("short text", &options);
    assert!(!r.truncated);
    assert_eq!(r.spoken, "short text");
    // Empty input yields no chunks and no panic.
    let r = prep("");
    assert!(r.chunks.is_empty());
    assert_eq!(r.spoken, "");
    let r = prep("   \n\n  ");
    assert!(r.chunks.is_empty());
}

#[test]
fn sentence_split_does_not_break_on_abbreviated_times() {
    let options = TtsPrepOptions {
        max_chars_per_chunk: 40,
        max_total_chars: 10_000,
        expand_abbreviations: true,
    };
    // "p.m." is not a sentence end, so this stays in one chunk.
    let r = prepare_tts_text("Meet at 3 p.m. to review the wall.", &options);
    assert_eq!(r.chunks.len(), 1);
    assert_eq!(r.chunks[0].text, "Meet at 3 p.m. to review the wall.");
    // A real sentence end still splits into chunks when needed.
    let r = prepare_tts_text(
        "First sentence is quite long indeed. Second sentence is also quite long.",
        &options,
    );
    assert_eq!(r.chunks.len(), 2);
    assert_eq!(r.chunks[0].text, "First sentence is quite long indeed.");
    assert_eq!(r.chunks[1].text, "Second sentence is also quite long.");
}

#[test]
fn ssml_escapes_markup() {
    let ssml = text_to_ssml("a < b & c > d \"quoted\" it's");
    assert!(ssml.starts_with("<speak version=\"1.0\""));
    assert!(ssml.ends_with("</speak>"));
    assert!(ssml.contains("a &lt; b &amp; c &gt; d &quot;quoted&quot; it&apos;s"));
    let r = prep("x < 5 & y > 2");
    assert_eq!(r.spoken, "x < 5 and y > 2");
    assert!(r.chunks[0].ssml.contains("x &lt; 5 and y &gt; 2"));
}

// ---------------------------------------------------------------------------
// Review 008a P2-S1: operators/digits never collapse; limits clamped to provider cap;
// prepare_tts_text is wired into the shipped synthesis helper.
// ---------------------------------------------------------------------------

#[test]
fn operators_and_digits_are_never_silently_collapsed() {
    // Regression from review: "2*3" used to become "23" because '*' was deleted.
    let r = prep("2*3 3.5m 50%");
    assert_eq!(r.spoken, "2 3 3.5 metres 50 percent");
    assert!(!r.spoken.contains("23"), "digits collapsed: {:?}", r.spoken);
    assert!(r.spoken.contains("2 3"));
    assert!(r.spoken.contains("3.5 metres"));
    assert!(r.spoken.contains("50 percent"));

    assert_eq!(prep("4.5*2").spoken, "4.5 2");
    assert!(!prep("4.5*2").spoken.contains("4.52"));
    assert_eq!(prep("1~2").spoken, "1 2");
    assert_eq!(prep("2 * 3").spoken, "2 3");
    assert_eq!(prep("2**3").spoken, "2 3");
    assert_eq!(prep("6*7*8").spoken, "6 7 8");
    assert_eq!(prep("`2*3`").spoken, "2 3");
    assert_eq!(prep("**2** * **3**").spoken, "2 3");
    // Other arithmetic operators pass through untouched next to digits/units.
    assert_eq!(prep("2+3 = 5").spoken, "2+3 = 5");
    assert_eq!(prep("1-2 and 1/2").spoken, "1-2 and 1/2");
    // '×' is not a markdown marker and not a unit separator: the token stays untouched.
    assert_eq!(prep("2×3m").spoken, "2×3m");
    assert_eq!(prep("2*3m").spoken, "2 3 metres");
    assert_eq!(prep("2^3").spoken, "2^3");
    // Emphasis still works around words.
    assert_eq!(prep("**Walls** are _thick_").spoken, "Walls are thick");
    assert_eq!(prep("snake_case_name").spoken, "snake case name");
    // Markdown link labels and units with surrounding punctuation are preserved.
    assert_eq!(prep("see [3.5m](https://x.test/a*b) now").spoken, "see 3.5 metres now");
    // Numbers remain numeric in every case.
    for text in ["2*3 3.5m 50%", "4.5*2", "1~2", "2 * 3", "2^3", "10km/h"] {
        let spoken = prep(text).spoken;
        for digit in ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'] {
            let raw_count = text.matches(digit).count();
            let spoken_count = spoken.matches(digit).count();
            assert!(
                spoken_count >= raw_count,
                "digit {digit} vanished in {text:?} -> {spoken:?}"
            );
        }
    }
}

#[test]
fn chunk_and_total_limits_are_clamped_to_the_provider_text_cap() {
    assert_eq!(MAX_TTS_TEXT_CHARS, 4000);
    let text = "This is a sentence with enough words to make chunks. ".repeat(160);
    assert!(text.chars().count() > 7000);
    // Absurdly large configured limits are clamped to 4000 so no prepared chunk (or total)
    // can exceed what providers accept.
    let options = TtsPrepOptions {
        max_chars_per_chunk: 100_000,
        max_total_chars: 100_000,
        expand_abbreviations: true,
    };
    let r = prepare_tts_text(&text, &options);
    assert!(r.truncated);
    assert!(r.spoken.chars().count() <= MAX_TTS_TEXT_CHARS, "spoken {}", r.spoken.chars().count());
    assert!(!r.chunks.is_empty());
    for chunk in &r.chunks {
        assert!(
            chunk.text.chars().count() <= MAX_TTS_TEXT_CHARS,
            "chunk too long: {}",
            chunk.text.chars().count()
        );
        // Every chunk is accepted by the provider cap check (simulate via WindowsTts's rule).
        assert!(chunk.text.chars().count() <= 4000);
    }
    // Huge single chunk requested with small total still caps the chunk at the total.
    let options = TtsPrepOptions {
        max_chars_per_chunk: 9000,
        max_total_chars: 9000,
        expand_abbreviations: true,
    };
    let single_sentence = "word ".repeat(1500); // ~7500 chars, no sentence punctuation
    let r = prepare_tts_text(single_sentence.trim(), &options);
    assert!(r.truncated);
    assert!(r.spoken.chars().count() <= MAX_TTS_TEXT_CHARS);
    assert!(r.chunks.iter().all(|c| c.text.chars().count() <= MAX_TTS_TEXT_CHARS));
    // Missing sentence punctuation: chunks split at word boundaries and every chunk fits.
    assert!(r.chunks.len() >= 1);
}

/// Recording provider: captures every text passed to synthesize and returns deterministic
/// MockTts audio (or a custom audio buffer / error).
struct RecordingProvider {
    seen: Mutex<Vec<String>>,
    custom: Option<AudioPcm>,
    fail_with: Option<SpeechError>,
}

impl RecordingProvider {
    fn new() -> Self {
        RecordingProvider {
            seen: Mutex::new(Vec::new()),
            custom: None,
            fail_with: None,
        }
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl TtsProvider for RecordingProvider {
    fn synthesize(&self, text: &str) -> Result<AudioPcm, SpeechError> {
        self.seen.lock().unwrap().push(text.to_string());
        if let Some(err) = &self.fail_with {
            return Err(err.clone());
        }
        if let Some(audio) = &self.custom {
            return Ok(audio.clone());
        }
        MockTts::new().synthesize(text)
    }
}

#[test]
fn synthesize_reply_prepares_text_chunks_and_concatenates_audio() {
    // Markdown, code and units are prepared before any provider sees the text.
    let provider = RecordingProvider::new();
    let options = TtsPrepOptions {
        max_chars_per_chunk: 30,
        max_total_chars: 2000,
        expand_abbreviations: true,
    };
    let reply = synthesize_reply(
        &provider,
        "**Walls** are `thick`. 3.5m span, 50% done, e.g. brick. Second sentence here.",
        &options,
    )
    .expect("prepared reply synthesis");
    let seen = provider.seen();
    assert_eq!(seen.len(), reply.prepared.chunks.len());
    assert!(seen.len() >= 2, "expected several chunks, got {seen:?}");
    let joined = seen.join(" ");
    assert!(!joined.contains('*'), "markdown reached provider: {joined:?}");
    assert!(!joined.contains('`'), "backticks reached provider: {joined:?}");
    assert!(joined.contains("Walls are thick."), "joined={joined:?}");
    assert!(joined.contains("3.5 metres"), "joined={joined:?}");
    assert!(joined.contains("50 percent"), "joined={joined:?}");
    assert!(joined.contains("for example"), "joined={joined:?}");
    assert!(reply.prepared.stripped_markdown);
    // Audio is 16 kHz mono and equals the concatenation of MockTts outputs per chunk.
    assert_eq!(reply.audio.sample_rate, 16_000);
    assert_eq!(reply.audio.channels, 1);
    let mock = MockTts::new();
    let mut expected: Vec<i16> = Vec::new();
    for chunk in &reply.prepared.chunks {
        expected.extend_from_slice(&mock.synthesize(&chunk.text).unwrap().pcm16);
    }
    assert_eq!(reply.audio.pcm16, expected);
    assert!(!reply.audio.pcm16.is_empty());
}

#[test]
fn synthesize_reply_typed_errors_and_caps() {
    let provider = RecordingProvider::new();
    // Empty / whitespace text -> exact "text is empty".
    match synthesize_reply(&provider, "   ", &TtsPrepOptions::default()) {
        Err(SpeechError::Config(r)) => assert_eq!(r, "text is empty"),
        other => panic!("expected Config error, got {other:?}"),
    }
    // Only formatting/code -> empty after preparation (provider never called).
    match synthesize_reply(&provider, "```\nlet x = 1;\n```", &TtsPrepOptions::default()) {
        Err(SpeechError::Config(r)) => assert!(r.contains("text is empty after TTS preparation"), "{r}"),
        other => panic!("expected Config error, got {other:?}"),
    }
    assert!(provider.seen().is_empty(), "provider must not be called for empty prepared text");

    // Provider errors propagate typed (e.g. Timeout / Cancelled).
    let failing = RecordingProvider {
        seen: Mutex::new(Vec::new()),
        custom: None,
        fail_with: Some(SpeechError::Timeout("tts operation timed out".to_string())),
    };
    match synthesize_reply(&failing, "hello", &TtsPrepOptions::default()) {
        Err(SpeechError::Timeout(_)) => {}
        other => panic!("expected Timeout error, got {other:?}"),
    }

    // Provider returning non-16k / stereo audio is refused typed.
    let wrong_rate = RecordingProvider {
        seen: Mutex::new(Vec::new()),
        custom: Some(AudioPcm {
            sample_rate: 8_000,
            channels: 1,
            pcm16: vec![1i16; 800],
        }),
        fail_with: None,
    };
    match synthesize_reply(&wrong_rate, "hello", &TtsPrepOptions::default()) {
        Err(SpeechError::Audio(r)) => assert!(r.contains("16 kHz mono"), "{r}"),
        other => panic!("expected Audio error, got {other:?}"),
    }

    // Combined reply audio over the 2 MiB cap -> typed Limit even though each chunk fits.
    let big_chunk = vec![1i16; 600_000]; // 1.2 MB per chunk, below the 2 MiB chunk cap
    let big = RecordingProvider {
        seen: Mutex::new(Vec::new()),
        custom: Some(AudioPcm {
            sample_rate: 16_000,
            channels: 1,
            pcm16: big_chunk,
        }),
        fail_with: None,
    };
    let options = TtsPrepOptions {
        max_chars_per_chunk: 15,
        max_total_chars: 1000,
        expand_abbreviations: true,
    };
    match synthesize_reply(&big, "First sentence here. Second sentence there.", &options) {
        Err(SpeechError::Limit { limit, got, .. }) => {
            assert_eq!(limit, MAX_REPLY_SAMPLES_16K);
            assert_eq!(got, 1_200_000);
        }
        other => panic!("expected Limit error, got {other:?}"),
    }
    assert_eq!(big.seen().len(), 2, "two chunks synthesised before the cap tripped");
}

proptest! {
    #[test]
    fn prepared_chunks_respect_limits_and_preserve_all_words(
        words in prop::collection::vec(
            prop::sample::select(vec!["wall", "soffit", "is", "3.5m", "wide.", "done!", "why?", "and", "the", "e.g.", "50%"]),
            0..80
        ),
        chunk_limit in 12usize..80,
    ) {
        let text = words.join(" ");
        let options = TtsPrepOptions {
            max_chars_per_chunk: chunk_limit,
            max_total_chars: 100_000,
            expand_abbreviations: true,
        };
        let r = prepare_tts_text(&text, &options);
        for chunk in &r.chunks {
            prop_assert!(!chunk.text.is_empty());
            prop_assert!(chunk.text.chars().count() <= chunk_limit, "chunk {:?} over {}", chunk.text, chunk_limit);
        }
        // Joining chunks with spaces is exactly the spoken text.
        let joined = r.chunks.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ");
        prop_assert_eq!(joined, r.spoken.clone());
        // No input word is lost (expansion only replaces tokens in place).
        let spoken_tokens = r.spoken.split_whitespace().count();
        prop_assert!(spoken_tokens >= words.len().saturating_sub(1));
    }

    #[test]
    fn prepare_never_panics_on_arbitrary_unicode(text in ".*", chunk_limit in 1usize..40, total in 1usize..200) {
        let options = TtsPrepOptions {
            max_chars_per_chunk: chunk_limit,
            max_total_chars: total,
            expand_abbreviations: true,
        };
        let r = prepare_tts_text(&text, &options);
        prop_assert!(r.spoken.chars().count() <= total.max(1) || r.spoken.is_empty() || r.truncated);
        for chunk in &r.chunks {
            prop_assert!(chunk.text.chars().count() <= chunk_limit.max(1));
        }
    }
}
