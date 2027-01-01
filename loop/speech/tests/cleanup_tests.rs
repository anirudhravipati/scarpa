//! Deterministic transcript cleanup tests and invariants.

use proptest::prelude::*;
use scarpa_speech::cleanup::{
    cleanup, cleanup_default, filler_words, CleanupOptions, CleanupRule, CleanupStyle,
};

fn opts(style: CleanupStyle) -> CleanupOptions {
    CleanupOptions::new(style)
}

fn polished(text: &str) -> String {
    cleanup_default(text).cleaned
}

// ---------------------------------------------------------------------------
// Styles
// ---------------------------------------------------------------------------

#[test]
fn verbatim_is_identity_for_any_input() {
    let samples = [
        "",
        "hello world",
        "  um , hello   world  ",
        "what time is it",
        "new line bullet point soffit\n\nnext bullet",
        "three p.m., actually four",
        "I said \"hello.\"  and left...",
        "展示 檐口 um",
    ];
    for raw in samples {
        let mut o = opts(CleanupStyle::Verbatim);
        o.format_numbers = true;
        o.resolve_self_corrections = true;
        o.collapse_restarts = true;
        let r = cleanup(raw, &o);
        assert_eq!(r.cleaned, raw, "verbatim must equal raw for {raw:?}");
        assert_eq!(r.raw, raw);
        assert!(r.rules.is_empty());
        assert_eq!(r.removed_fillers, 0);
        assert_eq!(r.removed_restarts, 0);
        assert_eq!(r.resolved_self_corrections, 0);
        assert_eq!(r.formatted_times, 0);
    }
}

#[test]
fn raw_is_always_preserved_alongside_cleaned() {
    let raw = "um,  hello   world";
    let r = cleanup_default(raw);
    assert_eq!(r.raw, raw);
    assert_eq!(r.cleaned, "Hello world.");
    assert_ne!(r.raw, r.cleaned);
}

#[test]
fn polished_removes_standalone_fillers_and_closes_sentences() {
    let r = cleanup_default("um, so the the wall is two point four metres");
    assert_eq!(r.cleaned, "So the the wall is two point four metres.");
    assert_eq!(r.removed_fillers, 1);
    assert!(r.rules.contains(&CleanupRule::FillersRemoved));
    assert!(r.rules.contains(&CleanupRule::SentencesCapitalised));
    assert!(r.rules.contains(&CleanupRule::SentencesClosed));
    // Whitespace rule fires only when whitespace/spacing actually changed.
    assert!(!r.rules.contains(&CleanupRule::Whitespace));
    let spaced = cleanup_default("  um ,  hello   world ");
    assert_eq!(spaced.cleaned, "Hello world.");
    assert!(spaced.rules.contains(&CleanupRule::Whitespace));

    // The filler list has six items; "er" is deliberately NOT a filler because "ER" is a
    // real acronym/word (review 008a): it is kept, and "ER" survives as an acronym.
    let r = cleanup_default("uh um erm uhh umm hmm er hello");
    assert_eq!(r.cleaned, "Er hello.");
    assert_eq!(r.removed_fillers, 6);
    let r = cleanup_default("um the ER is full");
    assert_eq!(r.cleaned, "The ER is full.");
    assert_eq!(r.removed_fillers, 1);
    assert_eq!(
        scarpa_speech::cleanup::filler_words(Some("en")),
        &["um", "uh", "erm", "uhh", "umm", "hmm"]
    );

    // Fillers only inside words or hyphenated are kept.
    let r = cleanup_default("humid umbrella um-hm her");
    assert_eq!(r.removed_fillers, 0);
    assert_eq!(r.cleaned, "Humid umbrella um-hm her.");
}

#[test]
fn casual_keeps_fillers_and_does_not_repair_or_close() {
    let r = cleanup("um, hello .  world", &opts(CleanupStyle::Casual));
    assert_eq!(r.cleaned, "Um, hello. World");
    assert_eq!(r.removed_fillers, 0);
    assert!(!r.rules.contains(&CleanupRule::FillersRemoved));
    // No question repair and no closing period.
    assert_eq!(cleanup("what time is it", &opts(CleanupStyle::Casual)).cleaned, "What time is it");
    assert_eq!(cleanup("hello world", &opts(CleanupStyle::Casual)).cleaned, "Hello world");
    // No premature-break join either.
    assert_eq!(
        cleanup("we met. and talked", &opts(CleanupStyle::Casual)).cleaned,
        "We met. And talked"
    );
    // Opt-in rules still apply when explicitly enabled.
    let mut o = opts(CleanupStyle::Casual);
    o.collapse_restarts = true;
    assert_eq!(cleanup("the the wall", &o).cleaned, "The wall");
}

#[test]
fn notes_interprets_voice_commands() {
    let r = cleanup(
        "um bullet point soffit is two point four metres next bullet um mullion spacing one twenty",
        &opts(CleanupStyle::Notes),
    );
    assert_eq!(
        r.cleaned,
        "- Soffit is two point four metres\n- Mullion spacing one twenty"
    );
    assert_eq!(r.removed_fillers, 2);
    assert!(r.rules.contains(&CleanupRule::NotesFormatted));
    // "new line" starts a plain (non-bullet) line.
    let r = cleanup("um new line soffit", &opts(CleanupStyle::Notes));
    assert_eq!(r.cleaned, "Soffit");
    assert_eq!(r.removed_fillers, 1);

    let r = cleanup("walls new paragraph soffit", &opts(CleanupStyle::Notes));
    assert_eq!(r.cleaned, "Walls\n\nSoffit");

    let r = cleanup("bullet point archivolt new line girih", &opts(CleanupStyle::Notes));
    assert_eq!(r.cleaned, "- Archivolt\nGirih");

    // Leading command with nothing before it: no empty line.
    assert_eq!(cleanup("new line hello", &opts(CleanupStyle::Notes)).cleaned, "Hello");
    // Commands are plain words in polished/casual.
    assert_eq!(
        polished("new line bullet point soffit"),
        "New line bullet point soffit."
    );
    // Question repair per line, no closing period added.
    let r = cleanup("what time is it new line hello world", &opts(CleanupStyle::Notes));
    assert_eq!(r.cleaned, "What time is it?\nHello world");
    // Multiple new-line commands collapse; blank lines collapse.
    let r = cleanup("a new line new line b", &opts(CleanupStyle::Notes));
    assert_eq!(r.cleaned, "A\nB");
    let r = cleanup("a new paragraph new paragraph b", &opts(CleanupStyle::Notes));
    assert_eq!(r.cleaned, "A\n\nB");
    // Command words with recognizer punctuation still match.
    let r = cleanup("walls. New line. soffit", &opts(CleanupStyle::Notes));
    assert_eq!(r.cleaned, "Walls.\nSoffit");
}

// ---------------------------------------------------------------------------
// Sentence repair
// ---------------------------------------------------------------------------

#[test]
fn question_mark_repair_is_conservative() {
    assert_eq!(polished("what time is it"), "What time is it?");
    assert_eq!(polished("what time is it."), "What time is it?");
    assert_eq!(polished("can you send me the plan"), "Can you send me the plan?");
    assert_eq!(polished("is it ready."), "Is it ready?");
    assert_eq!(polished("do you have the drawings"), "Do you have the drawings?");
    assert_eq!(polished("have you seen the soffit"), "Have you seen the soffit?");
    assert_eq!(polished("why not"), "Why not?");
    // Statements that merely start with a question word or auxiliary stay statements.
    assert_eq!(polished("what i need is a plan"), "What I need is a plan.");
    assert_eq!(polished("what we need is a plan"), "What we need is a plan.");
    assert_eq!(polished("do it now"), "Do it now.");
    assert_eq!(polished("have it checked"), "Have it checked.");
    assert_eq!(polished("is there a problem"), "Is there a problem?");
    // Exclamation and existing question marks are left alone.
    assert_eq!(polished("what happened!"), "What happened!");
    assert_eq!(polished("what happened?"), "What happened?");
    // Multi-sentence text.
    assert_eq!(
        polished("we met. can you send it. done."),
        "We met. Can you send it? Done."
    );
    // Non-English: no question repair, closing still applies in polished.
    let zh = opts(CleanupStyle::Polished).with_language(Some("zh"));
    assert_eq!(cleanup("what time is it", &zh).cleaned, "What time is it.");
}

#[test]
fn premature_sentence_breaks_join_only_for_lowercase_continuations() {
    let r = cleanup_default("i went to the site. and checked the wall");
    assert_eq!(r.cleaned, "I went to the site, and checked the wall.");
    assert!(r.rules.contains(&CleanupRule::PrematureBreaksJoined));

    assert_eq!(
        polished("we measured. but the wall was out"),
        "We measured, but the wall was out."
    );
    // Capitalised next word is a real sentence boundary.
    assert_eq!(
        polished("we measured. And then we left."),
        "We measured. And then we left."
    );
    // A non-continuation word is left untouched.
    assert_eq!(
        polished("we measured. the wall was out."),
        "We measured. The wall was out."
    );
    // Not applied in casual.
    assert_eq!(
        cleanup("we measured. and left.", &opts(CleanupStyle::Casual)).cleaned,
        "We measured. And left."
    );
}

#[test]
fn spacing_and_capitals() {
    assert_eq!(polished("hello , world !"), "Hello, world!");
    assert_eq!(polished("  multiple    spaces\tand\nnewlines  "), "Multiple spaces and newlines.");
    assert_eq!(polished("the Englishman and i'm here. i'll go"), "The Englishman and I'm here. I'll go.");
    assert_eq!(polished("i think i know"), "I think I know.");
    // Tokens starting with a digit are not touched by capitalisation.
    assert_eq!(polished("3.5 m is fine"), "3.5 m is fine.");
    // Abbreviated times are not sentence boundaries and do not get a doubled period.
    assert_eq!(polished("meet at three p.m."), "Meet at three p.m.");
    assert_eq!(polished("meet at three p.m. we will review"), "Meet at three p.m. we will review.");
    assert_eq!(polished("is it three p.m."), "Is it three p.m.?");
    // Empty / whitespace only.
    assert_eq!(polished(""), "");
    assert_eq!(polished("   "), "");
    let r = cleanup("   ", &CleanupOptions::default());
    assert_eq!(r.cleaned, "");
    assert_eq!(r.raw, "   ");
}

// ---------------------------------------------------------------------------
// Opt-in rules
// ---------------------------------------------------------------------------

#[test]
fn time_formatting_is_opt_in_and_never_touches_dimensions() {
    // Default OFF: number words stay exactly as spoken.
    let r = cleanup_default("meet at three thirty p.m. by the wall");
    assert_eq!(r.cleaned, "Meet at three thirty p.m. by the wall.");
    assert_eq!(r.formatted_times, 0);
    assert!(!r.rules.contains(&CleanupRule::TimeFormatted));

    let mut o = CleanupOptions::default();
    o.format_numbers = true;
    assert_eq!(
        cleanup("meet at three thirty p.m.", &o).cleaned,
        "Meet at 3:30 p.m."
    );
    let r = cleanup("meet at three p.m. by the wall", &o);
    assert_eq!(r.cleaned, "Meet at 3 p.m. by the wall.");
    assert_eq!(r.formatted_times, 1);
    assert!(r.rules.contains(&CleanupRule::TimeFormatted));
    assert_eq!(cleanup("three pm works", &o).cleaned, "3 p.m. works.");
    assert_eq!(cleanup("at three o'clock", &o).cleaned, "At 3 o'clock.");
    assert_eq!(cleanup("is it three p.m.", &o).cleaned, "Is it 3 p.m.?");
    assert_eq!(cleanup("eleven forty-five a.m. sharp", &o).cleaned, "11:45 a.m. sharp.");

    // Dimensions / ambiguous durations never change, even with format_numbers on.
    for phrase in [
        "two point four metres",
        "offset two forty",
        "three thirty",
        "ten past three",
        "3.5 m",
        "two by four",
        "three point one four",
        "one two three",
    ] {
        let r = cleanup(phrase, &o);
        assert_eq!(r.cleaned, format!("{}{}", capitalize(phrase), "."), "phrase {phrase:?}");
        assert_eq!(r.formatted_times, 0, "phrase {phrase:?}");
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[test]
fn self_correction_resolution_is_opt_in() {
    // Default OFF: words kept as spoken (polished only adds the closing period).
    let r = cleanup_default("three p.m., actually four");
    assert_eq!(r.cleaned, "Three p.m., actually four.");
    assert_eq!(r.resolved_self_corrections, 0);

    let mut o = CleanupOptions::default();
    o.resolve_self_corrections = true;
    let r = cleanup("three p.m., actually four", &o);
    assert_eq!(r.cleaned, "Four.");
    assert_eq!(r.resolved_self_corrections, 1);
    assert!(r.rules.contains(&CleanupRule::SelfCorrectionResolved));

    assert_eq!(cleanup("three p.m., actually four.", &o).cleaned, "Four.");
    assert_eq!(
        cleanup("we met. three p.m., actually four.", &o).cleaned,
        "We met. Four."
    );
    assert_eq!(
        cleanup("send it monday no wait tuesday", &o).cleaned,
        "Tuesday."
    );
    assert_eq!(
        cleanup("book the soffit i mean the mullion", &o).cleaned,
        "The mullion."
    );
    // Marker with nothing before it in the sentence is left alone.
    assert_eq!(
        cleanup("actually the wall is thick.", &o).cleaned,
        "Actually the wall is thick."
    );
    // Marker at the very end with no correction after it is left alone.
    assert_eq!(cleanup("three p.m. actually", &o).cleaned, "Three p.m. actually.");
    // Casual honours the opt-in too.
    let mut oc = opts(CleanupStyle::Casual);
    oc.resolve_self_corrections = true;
    assert_eq!(cleanup("three p.m., actually four", &oc).cleaned, "Four");
}

#[test]
fn restart_collapsing_is_opt_in() {
    let r = cleanup_default("the the wall");
    assert_eq!(r.cleaned, "The the wall.");
    assert_eq!(r.removed_restarts, 0);

    let mut o = CleanupOptions::default();
    o.collapse_restarts = true;
    let r = cleanup("the the wall", &o);
    assert_eq!(r.cleaned, "The wall.");
    assert_eq!(r.removed_restarts, 1);
    assert!(r.rules.contains(&CleanupRule::RestartsCollapsed));

    assert_eq!(cleanup("I I think so", &o).cleaned, "I think so.");
    assert_eq!(cleanup("the The wall", &o).cleaned, "The wall.");
    // Only immediately repeated plain alphabetic words; punctuation blocks it.
    assert_eq!(cleanup("that that is wrong", &o).cleaned, "That is wrong.");
    assert_eq!(cleanup("the, the wall", &o).cleaned, "The, the wall.");
    assert_eq!(cleanup("had had. it worked", &o).cleaned, "Had had. It worked.");
    // Triple repeat collapses fully.
    let r = cleanup("no no no", &o);
    assert_eq!(r.cleaned, "No.");
    assert_eq!(r.removed_restarts, 2);
}

#[test]
fn filler_list_is_language_aware() {
    assert_eq!(filler_words(None), filler_words(Some("en")));
    assert_eq!(filler_words(Some("en-US")), filler_words(Some("en")));
    assert!(filler_words(Some("zh")).is_empty());
    assert!(filler_words(Some("de")).is_empty());

    let zh = opts(CleanupStyle::Polished).with_language(Some("zh"));
    let r = cleanup("um, 你好", &zh);
    assert_eq!(r.removed_fillers, 0);
    assert_eq!(r.cleaned, "Um, 你好.");
}

#[test]
fn style_parse_and_json_serialization() {
    for (s, style) in [
        ("polished", CleanupStyle::Polished),
        ("casual", CleanupStyle::Casual),
        ("notes", CleanupStyle::Notes),
        ("verbatim", CleanupStyle::Verbatim),
        ("VERBATIM", CleanupStyle::Verbatim),
    ] {
        assert_eq!(CleanupStyle::parse(s).unwrap(), style);
    }
    assert!(CleanupStyle::parse("fancy").is_err());
    assert_eq!(CleanupOptions::default().style.label(), "polished");

    let result = cleanup_default("um, hello");
    let json = serde_json::to_value(&result).unwrap();
    assert_eq!(json["raw"], "um, hello");
    assert_eq!(json["cleaned"], "Hello.");
    assert_eq!(json["style"], "polished");
    assert_eq!(json["removed_fillers"], 1);
    assert!(json["rules"].as_array().unwrap().iter().any(|r| r == "fillers_removed"));
}

// ---------------------------------------------------------------------------
// Invariants (proptest)
// ---------------------------------------------------------------------------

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

fn is_subsequence(needle: &[String], haystack: &[String]) -> bool {
    let mut it = haystack.iter();
    needle.iter().all(|n| it.any(|h| h == n))
}

fn word_token() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "the", "wall", "soffit", "and", "but", "we", "met", "you", "can", "send", "it", "what",
        "time", "um", "uh", "the", "new", "line", "bullet", "point", "paragraph", "next", "soffit",
        "actually", "no", "wait", "i", "mean", "sorry", "three", "p.m.", "four", "two", "forty",
        "metres", "hello", "world", "i'm", "site", "done", "plan", "is", "do", "have", "checked",
        "now", "longword", "x",
    ])
    .prop_map(|s| s.to_string())
}

fn possibly_punctuated() -> impl Strategy<Value = String> {
    prop_oneof![
        word_token(),
        word_token().prop_map(|w| format!("{w}.")),
        word_token().prop_map(|w| format!("{w},")),
        word_token().prop_map(|w| format!("{w}!")),
        word_token().prop_map(|w| format!("{w}?")),
    ]
}

proptest! {
    #[test]
    fn cleanup_never_adds_or_reorders_words_and_preserves_raw(
        raw_tokens in prop::collection::vec(possibly_punctuated(), 0..20),
        style_idx in 0usize..4,
        resolve in any::<bool>(),
        restarts in any::<bool>(),
        language_en in any::<bool>(),
    ) {
        let style = CleanupStyle::ALL[style_idx];
        let raw = raw_tokens.join(" ");
        let mut o = CleanupOptions::new(style);
        o.language = Some(if language_en { "en" } else { "zh" }.to_string());
        o.resolve_self_corrections = resolve;
        o.collapse_restarts = restarts;
        o.format_numbers = false; // number-word rewriting is tested separately
        let r = cleanup(&raw, &o);
        prop_assert_eq!(&r.raw, &raw);
        // Every output word is an input word, in input order (deletions only).
        let input_words = alnum_words(&raw);
        let output_words = alnum_words(&r.cleaned);
        prop_assert!(is_subsequence(&output_words, &input_words), "raw={:?} cleaned={:?}", raw, r.cleaned);
        // Rules list has no duplicates.
        let mut seen = std::collections::HashSet::new();
        for rule in &r.rules {
            prop_assert!(seen.insert(*rule));
        }
        // Output never contains doubled spaces or leading/trailing whitespace.
        prop_assert!(!r.cleaned.contains("  "));
        prop_assert_eq!(r.cleaned.trim(), r.cleaned.as_str());
        // Verbatim is always exact identity.
        if style == CleanupStyle::Verbatim {
            prop_assert_eq!(&r.cleaned, &raw);
        }
    }

    #[test]
    fn verbatim_identity_for_arbitrary_unicode(raw in ".*") {
        let mut o = CleanupOptions::new(CleanupStyle::Verbatim);
        o.format_numbers = true;
        o.resolve_self_corrections = true;
        o.collapse_restarts = true;
        let r = cleanup(&raw, &o);
        prop_assert_eq!(r.cleaned.clone(), raw.clone());
        prop_assert_eq!(r.raw.clone(), raw);
    }

    #[test]
    fn cleanup_never_panics_on_arbitrary_unicode(
        raw in ".*",
        style_idx in 0usize..4,
        format_numbers in any::<bool>(),
        resolve in any::<bool>(),
        restarts in any::<bool>(),
    ) {
        let style = CleanupStyle::ALL[style_idx];
        let o = CleanupOptions {
            style,
            language: Some("en".to_string()),
            format_numbers,
            resolve_self_corrections: resolve,
            collapse_restarts: restarts,
        };
        let r = cleanup(&raw, &o);
        prop_assert_eq!(r.raw.clone(), raw);
        if style == CleanupStyle::Verbatim {
            prop_assert_eq!(r.cleaned, r.raw.clone());
        }
    }

    #[test]
    fn dimension_like_numbers_are_never_rewritten(
        prefix_words in prop::collection::vec(
            prop::sample::select(vec!["the", "wall", "is", "offset", "draw", "at", "and", "soffit"]),
            0..5
        ),
        measurement in prop::sample::select(vec![
            "two point four metres",
            "offset two forty",
            "three point one four",
            "two by four",
            "3.5 m",
            "one twenty",
            "twelve thirty",
            "two forty five",
            "three thirty",
            "ten past three",
        ]),
        suffix_words in prop::collection::vec(
            prop::sample::select(vec!["wide", "along", "the", "grid", "line", "please"]),
            0..4
        ),
        format_numbers in any::<bool>(),
    ) {
        let mut words: Vec<&str> = prefix_words.clone();
        let parts: Vec<&str> = measurement.split(' ').collect();
        words.extend(parts.iter());
        words.extend(suffix_words.iter());
        let raw = words.join(" ");
        let mut o = CleanupOptions::default();
        o.format_numbers = format_numbers;
        let r = cleanup(&raw, &o);
        // The measurement phrase (case-insensitive: only its first letter may be capitalised
        // when it starts the text) is preserved verbatim.
        let lowered_cleaned = r.cleaned.to_lowercase();
        let lowered_measurement = measurement.to_lowercase();
        prop_assert!(
            lowered_cleaned.contains(&lowered_measurement),
            "raw={:?} cleaned={:?} measurement={:?}", raw, r.cleaned, measurement
        );
        prop_assert_eq!(r.formatted_times, 0, "raw={:?} cleaned={:?}", raw, r.cleaned);
    }
}
