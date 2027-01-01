//! TTS text preparation tests: markdown/code strip, units/abbreviations, chunking, SSML, caps.

use proptest::prelude::*;
use scarpa_speech::tts_prep::{prepare_tts_text, text_to_ssml, TtsPrepOptions};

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
