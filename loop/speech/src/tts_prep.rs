//! TTS text preparation: strip markdown/code formatting, expand common units and
//! abbreviations, split long replies into sentence chunks, cap length, and build SSML.
//!
//! This runs on **agent reply text** before synthesis — never on the raw ASR transcript.
//! It is deterministic and deliberately small. Numbers stay numeric ("3.5" stays "3.5",
//! spoken consistently by the TTS voice); only unambiguous unit suffixes are expanded
//! ("3.5m" → "3.5 metres", "50%" → "50 percent"). Inline markdown markers (`*`, `_`, `~`,
//! backticks, `|`) are replaced by spaces, never deleted, so arithmetic like `2*3` becomes
//! `2 3` and never silently collapses to `23`. SSML is produced for SAPI/Piper-style
//! providers; the v0 Windows speech synthesizer (`WindowsTts`) takes the plain chunk text.
//!
//! **Wiring:** [`synthesize_reply`] is the shipped synthesis path (used by the
//! `scarpa-speech tts` CLI): it runs [`prepare_tts_text`], synthesises each prepared chunk
//! through any [`TtsProvider`] and concatenates the PCM under the 2 MiB reply cap.
//! `WindowsTts::synthesize` itself stays a plain-text provider; callers that use the
//! provider directly should call `prepare_tts_text` (or `synthesize_reply`) first.
//!
//! Chunk and total limits are clamped to the provider input cap
//! ([`crate::tts::MAX_TTS_TEXT_CHARS`], 4000 characters) so a prepared chunk can never be
//! rejected by a provider for length.

use crate::tts::MAX_TTS_TEXT_CHARS;
use crate::{check_reply_pcm, AudioPcm, SpeechError, TtsProvider, MAX_REPLY_SAMPLES_16K};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtsPrepOptions {
    /// Maximum characters per spoken chunk (default 220; clamped to 1..=4000).
    /// Chunks break at sentence boundaries when possible, otherwise at word boundaries.
    pub max_chars_per_chunk: usize,
    /// Maximum total characters kept for one reply (default 2000; clamped to 1..=4000).
    /// Longer input is truncated at a word/sentence boundary and `PreparedTts::truncated`
    /// is set.
    pub max_total_chars: usize,
    /// Expand common units and abbreviations (default true). Numbers are never changed.
    pub expand_abbreviations: bool,
}

impl Default for TtsPrepOptions {
    fn default() -> Self {
        TtsPrepOptions {
            max_chars_per_chunk: 220,
            max_total_chars: 2000,
            expand_abbreviations: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtsChunk {
    /// Plain text for the synthesizer.
    pub text: String,
    /// SSML wrapper of `text` (escaped), for providers that accept SSML.
    pub ssml: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedTts {
    /// The full prepared spoken text (before chunking, after markdown strip, expansion and
    /// the total-length cap).
    pub spoken: String,
    pub chunks: Vec<TtsChunk>,
    /// True when markdown/code/HTML formatting was removed.
    pub stripped_markdown: bool,
    /// Number of abbreviation/unit tokens expanded.
    pub expanded_abbreviations: usize,
    /// True when `max_total_chars` cut the reply short.
    pub truncated: bool,
}

/// Prepare agent reply text for speech. Never panics on arbitrary Unicode input.
pub fn prepare_tts_text(text: &str, options: &TtsPrepOptions) -> PreparedTts {
    // Providers accept at most MAX_TTS_TEXT_CHARS; clamp both limits so one prepared chunk
    // is always synthesizable in one provider call and the reply total never exceeds it.
    let chunk_limit = options.max_chars_per_chunk.clamp(1, MAX_TTS_TEXT_CHARS);
    let total_limit = options.max_total_chars.clamp(1, MAX_TTS_TEXT_CHARS);

    let (stripped, stripped_markdown) = strip_markdown(text);
    let (expanded, expanded_abbreviations) = if options.expand_abbreviations {
        expand_units_and_abbreviations(&stripped)
    } else {
        (collapse_whitespace(&stripped), 0)
    };

    let (spoken, truncated) = cap_total(&expanded, total_limit);
    let chunks = chunk_sentences(&spoken, chunk_limit)
        .into_iter()
        .map(|text| {
            let ssml = text_to_ssml(&text);
            TtsChunk { text, ssml }
        })
        .collect();

    PreparedTts {
        spoken,
        chunks,
        stripped_markdown,
        expanded_abbreviations,
        truncated,
    }
}

// ---------------------------------------------------------------------------
// Markdown / code / HTML stripping
// ---------------------------------------------------------------------------

/// Collapse runs of whitespace to single spaces and drop a space before sentence
/// punctuation (so replacing markdown markers by spaces never leaves `thick .` or `2 ,`).
fn collapse_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_space
            && !out.is_empty()
            && !matches!(
                c,
                ',' | '.' | ';' | ':' | '!' | '?' | '%' | ')' | ']' | '}' | '，' | '。' | '；' | '：'
            )
        {
            out.push(' ');
        }
        out.push(c);
        pending_space = false;
    }
    out
}

fn strip_markdown(text: &str) -> (String, bool) {
    let mut changed = false;
    let mut out = String::with_capacity(text.len());
    let mut in_fence = false;
    let mut kept_any = false;

    for raw_line in text.lines() {
        let trimmed = raw_line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            // Fenced code blocks are not read aloud at all.
            in_fence = !in_fence;
            changed = true;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut line = raw_line.to_string();

        // Markdown table separator rows (`|---|:--:|`) carry no words.
        let table_sep = {
            let t = line.trim();
            !t.is_empty()
                && t.chars()
                    .all(|c| matches!(c, '|' | '-' | ':' | '+' | '=' | ' '))
                && t.contains('-')
        };
        if table_sep {
            changed = true;
            continue;
        }

        // HTML comments.
        while let Some(start) = line.find("<!--") {
            if let Some(rel_end) = line[start + 4..].find("-->") {
                let end = start + 4 + rel_end + 3;
                line.replace_range(start..end, " ");
                changed = true;
            } else {
                line.truncate(start);
                changed = true;
                break;
            }
        }

        // HTML tags (`<b>`, `</b>`, `<br/>`).
        let mut cleaned = String::with_capacity(line.len());
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            let c = chars[i];
            if c == '<' {
                // Find a closing '>' within a short window; the tag must look like a tag.
                let mut j = i + 1;
                let mut looks_like_tag = false;
                while j < chars.len() && j <= i + 64 {
                    if chars[j] == '>' {
                        let inner: String = chars[i + 1..j].iter().collect();
                        looks_like_tag = inner
                            .chars()
                            .next()
                            .map(|f| f.is_ascii_alphabetic() || f == '/' || f == '!')
                            .unwrap_or(false)
                            && !inner.contains('<');
                        break;
                    }
                    j += 1;
                }
                if looks_like_tag {
                    changed = true;
                    i = j + 1;
                    continue;
                }
            }
            cleaned.push(c);
            i += 1;
        }
        let mut line = cleaned;

        // Markdown links/images: keep the label, drop the URL.
        line = replace_markdown_links(&line, &mut changed);

        // Line prefixes: headings, quotes, list bullets/numbers, table pipes.
        let t = line.trim_start();
        let before_len = t.len();
        let mut body = t;
        // Heading hashes.
        if body.starts_with('#') {
            let after = body.trim_start_matches('#');
            if after.is_empty() || after.starts_with(' ') || after.starts_with('\t') {
                body = after.trim_start();
            }
        }
        // Blockquote markers.
        loop {
            let b = body.trim_start();
            if let Some(rest) = b.strip_prefix('>') {
                body = rest.trim_start();
            } else {
                break;
            }
        }
        // Unordered list markers: `- `, `* `, `+ `.
        for marker in ["- ", "* ", "+ "] {
            if let Some(rest) = body.strip_prefix(marker) {
                body = rest.trim_start();
                break;
            }
        }
        // Ordered list markers: `12. ` / `12) ` (ASCII digits, then '.' or ')' then space).
        {
            let bytes = body.as_bytes();
            let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            if digits > 0
                && digits <= 4
                && bytes.len() > digits + 1
                && (bytes[digits] == b'.' || bytes[digits] == b')')
                && bytes[digits + 1] == b' '
            {
                body = body[digits + 2..].trim_start();
            }
        }
        if body.len() != before_len {
            changed = true;
        }
        line = body.to_string();

        // Inline formatting: emphasis markers, inline code ticks, table pipes. Every marker
        // becomes a space (never deletion), so operators/digits around it survive as
        // separate tokens: "2*3" -> "2 3" (not "23"), "**Walls**" -> "Walls",
        // "`build`" -> "build".
        if line.contains('*') || line.contains('`') || line.contains('~') || line.contains('_') || line.contains('|') {
            let mut inline = String::with_capacity(line.len());
            for c in line.chars() {
                match c {
                    '*' | '`' | '~' | '_' | '|' => {
                        inline.push(' ');
                        changed = true;
                    }
                    other => inline.push(other),
                }
            }
            line = inline;
        }

        // Bare URLs are not read aloud.
        let mut url_removed = false;
        let line = line
            .split_whitespace()
            .filter(|tok| {
                let lower = tok.to_ascii_lowercase();
                let is_url = lower.starts_with("http://")
                    || lower.starts_with("https://")
                    || lower.starts_with("www.");
                if is_url {
                    url_removed = true;
                }
                !is_url
            })
            .collect::<Vec<_>>()
            .join(" ");
        if url_removed {
            changed = true;
        }

        if !line.trim().is_empty() {
            if kept_any {
                out.push(' ');
            }
            out.push_str(line.trim());
            kept_any = true;
        } else if !line.is_empty() || raw_line.is_empty() {
            // Paragraph break becomes a space; blank lines carry no words.
        }
    }

    (collapse_whitespace(&out), changed)
}

/// Replace `[label](url)` and `![alt](url)` with `label`/`alt`.
fn replace_markdown_links(line: &str, changed: &mut bool) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    loop {
        let Some(open) = rest.find('[') else {
            out.push_str(rest);
            break;
        };
        let after_open = &rest[open + 1..];
        let Some(close_rel) = after_open.find("](") else {
            out.push_str(&rest[..open + 1]);
            rest = after_open;
            continue;
        };
        let label = &after_open[..close_rel];
        let after_close = &after_open[close_rel + 2..];
        let Some(end_rel) = after_close.find(')') else {
            out.push_str(&rest[..open + 1]);
            rest = after_open;
            continue;
        };
        // Do not keep the '!' image prefix: the syntax is `![alt](url)`, so the `!`
        // immediately precedes the `[` in this prefix (check after appending it).
        let prefix = &rest[..open];
        out.push_str(prefix);
        if prefix.ends_with('!') {
            out.pop();
        }
        out.push_str(label);
        rest = &after_close[end_rel + 1..];
        *changed = true;
    }
    out
}

// ---------------------------------------------------------------------------
// Unit / abbreviation expansion
// ---------------------------------------------------------------------------

const ABBREVIATIONS: &[(&str, &str)] = &[
    ("e.g.", "for example"),
    ("i.e.", "that is"),
    ("etc.", "et cetera"),
    ("etc.,", "et cetera,"),
    ("vs.", "versus"),
    ("&", "and"),
    ("→", "to"),
    ("≈", "approximately"),
];

const UNITS: &[(&str, &str)] = &[
    ("mm", "millimetres"),
    ("cm", "centimetres"),
    ("km", "kilometres"),
    ("m²", "square metres"),
    ("m2", "square metres"),
    ("m", "metres"),
    ("kg", "kilograms"),
    ("ml", "millilitres"),
    ("ft", "feet"),
    ("°c", "degrees Celsius"),
    ("°f", "degrees Fahrenheit"),
    ("%", "percent"),
];

fn is_numeric_prefix(s: &str) -> bool {
    let mut dots = 0;
    let mut digits = 0;
    for c in s.chars() {
        if c.is_ascii_digit() {
            digits += 1;
        } else if c == '.' && dots == 0 {
            dots += 1;
        } else {
            return false;
        }
    }
    digits > 0
}

/// Split a token into a leading numeric part and the remaining suffix (ASCII digits + one
/// optional dot).
fn split_numeric_prefix(token: &str) -> Option<(&str, &str)> {
    let mut end = 0usize;
    let mut seen_dot = false;
    for (i, c) in token.char_indices() {
        if c.is_ascii_digit() {
            end = i + c.len_utf8();
        } else if c == '.' && !seen_dot {
            seen_dot = true;
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    let prefix = &token[..end];
    if !is_numeric_prefix(prefix) {
        return None;
    }
    Some((prefix, &token[end..]))
}

/// Split trailing sentence punctuation (`, . ; : ! ?`) from a token so units match even
/// when followed by a comma or period: `("kg,", ("kg", ","))`.
fn split_trailing_punct(token: &str) -> (&str, &str) {
    let trimmed = token.trim_end_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '!' | '?'));
    (&token[..trimmed.len()], &token[trimmed.len()..])
}

fn expand_units_and_abbreviations(text: &str) -> (String, usize) {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    let mut expanded = 0usize;
    for (idx, tok) in tokens.iter().enumerate() {
        let lower = tok.to_lowercase();
        // Abbreviation tokens (exact, lowercase match).
        if let Some((_, replacement)) = ABBREVIATIONS.iter().find(|(k, _)| *k == lower) {
            let is_last = idx + 1 == tokens.len();
            if lower == "etc." && is_last {
                out.push("et cetera.".to_string());
            } else {
                out.push((*replacement).to_string());
            }
            expanded += 1;
            continue;
        }
        // Abbreviation with surrounding punctuation: "(e.g.", "etc.)", "i.e.,".
        {
            let lead_trimmed = tok.trim_start_matches(|c: char| {
                !c.is_alphanumeric() && !matches!(c, '&' | '→' | '≈')
            });
            let lower2 = lead_trimmed.to_lowercase();
            if let Some((key, replacement)) = ABBREVIATIONS
                .iter()
                .filter(|(k, _)| !k.chars().all(|c| !c.is_alphanumeric()))
                .find(|(k, _)| {
                    lower2.strip_prefix(*k).is_some_and(|rest| {
                        rest.chars()
                            .all(|c| matches!(c, ')' | ']' | '}' | ',' | ';' | ':' | '!' | '?' | '"' | '\'' | '”' | '’' | '.'))
                    })
                })
            {
                let rest = &lower2[key.len()..];
                // Keep the original casing of trailing punctuation (identical here).
                let is_last = idx + 1 == tokens.len();
                if *key == "etc." && is_last && rest.is_empty() {
                    out.push("et cetera.".to_string());
                } else {
                    out.push(format!("{replacement}{rest}"));
                }
                expanded += 1;
                continue;
            }
        }
        let (base, trailing) = split_trailing_punct(tok);
        let base_lower = base.to_lowercase();
        // Number + unit suffix: "3.5m", "3.5m,", "50%", "20°C", "12m²".
        if let Some((prefix, suffix)) = split_numeric_prefix(base) {
            let suffix_lower = suffix.to_lowercase();
            if !suffix_lower.is_empty() {
                if let Some((_, unit)) = UNITS.iter().find(|(k, _)| *k == suffix_lower) {
                    out.push(format!("{prefix} {unit}{trailing}"));
                    expanded += 1;
                    continue;
                }
            }
        }
        // Standalone unit right after a numeric token: "5 m", "5 kg,", "50 %", "20 °C".
        let prev_numeric = out
            .last()
            .map(|p| {
                p.chars()
                    .last()
                    .map(|c| c.is_ascii_digit() || c == '.')
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        if prev_numeric && !base_lower.is_empty() {
            if let Some((_, unit)) = UNITS.iter().find(|(k, _)| *k == base_lower) {
                out.push(format!("{unit}{trailing}"));
                expanded += 1;
                continue;
            }
        }
        out.push((*tok).to_string());
    }
    (out.join(" "), expanded)
}

// ---------------------------------------------------------------------------
// Total cap + sentence chunking
// ---------------------------------------------------------------------------

/// Cap to `limit` characters at a word boundary (or hard cut if a single word is longer);
/// never slices inside a UTF-8 character.
fn cap_total(text: &str, limit: usize) -> (String, bool) {
    if text.chars().count() <= limit {
        return (text.to_string(), false);
    }
    let mut kept = String::new();
    let mut used = 0usize;
    for word in text.split_whitespace() {
        let wlen = word.chars().count();
        let add = if kept.is_empty() { wlen } else { wlen + 1 };
        if used + add > limit {
            if kept.is_empty() {
                kept = word.chars().take(limit).collect();
            }
            break;
        }
        if !kept.is_empty() {
            kept.push(' ');
            used += 1;
        }
        kept.push_str(word);
        used += wlen;
    }
    let trimmed = kept.trim_end().to_string();
    (trimmed, true)
}

const CHUNK_ABBREVIATIONS: &[&str] = &[
    "p.m.", "a.m.", "e.g.", "i.e.", "etc.", "vs.", "mr.", "mrs.", "ms.", "dr.", "prof.", "st.",
];

fn token_ends_sentence(token: &str) -> bool {
    let trimmed = token.trim_end_matches(|c: char| matches!(c, '"' | '\'' | '”' | '’' | ')' | ']'));
    let lower = trimmed.to_lowercase();
    if CHUNK_ABBREVIATIONS.contains(&lower.as_str()) {
        return false;
    }
    // A number like "3.5" does not end with '.', a decimal at the end ("2.") is rare.
    trimmed.ends_with('.') || trimmed.ends_with('!') || trimmed.ends_with('?') || trimmed.ends_with('…')
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut sentences: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for tok in text.split_whitespace() {
        current.push(tok);
        if token_ends_sentence(tok) {
            sentences.push(current.join(" "));
            current.clear();
        }
    }
    if !current.is_empty() {
        sentences.push(current.join(" "));
    }
    sentences
}

fn chunk_sentences(text: &str, limit: usize) -> Vec<String> {
    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::new();
    let flush = |chunks: &mut Vec<String>, current: &mut String| {
        if !current.is_empty() {
            chunks.push(std::mem::take(current));
        }
    };
    for sentence in split_sentences(text) {
        let slen = sentence.chars().count();
        if slen <= limit {
            let cur_len = current.chars().count();
            let add = if current.is_empty() { slen } else { slen + 1 };
            if cur_len + add <= limit {
                if !current.is_empty() {
                    current.push(' ');
                }
                current.push_str(&sentence);
            } else {
                flush(&mut chunks, &mut current);
                current.push_str(&sentence);
            }
            continue;
        }
        // Sentence longer than one chunk: flush, then split at word boundaries.
        flush(&mut chunks, &mut current);
        for word in sentence.split_whitespace() {
            let wlen = word.chars().count();
            if wlen > limit {
                // A single enormous word: hard-split at char boundaries.
                flush(&mut chunks, &mut current);
                let mut piece = String::new();
                for c in word.chars() {
                    if piece.chars().count() == limit {
                        chunks.push(std::mem::take(&mut piece));
                    }
                    piece.push(c);
                }
                if !piece.is_empty() {
                    chunks.push(piece);
                }
                continue;
            }
            let cur_len = current.chars().count();
            let add = if current.is_empty() { wlen } else { wlen + 1 };
            if cur_len + add <= limit {
                if !current.is_empty() {
                    current.push(' ');
                }
                current.push_str(word);
            } else {
                flush(&mut chunks, &mut current);
                current.push_str(word);
            }
        }
    }
    flush(&mut chunks, &mut current);
    chunks
}

// ---------------------------------------------------------------------------
// SSML
// ---------------------------------------------------------------------------

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// Wrap plain text in a minimal SSML `<speak>` document (escaped). Used by SAPI/Piper-style
/// providers; the v0 WinRT `WindowsTts` passes plain text instead.
pub fn text_to_ssml(text: &str) -> String {
    format!(
        "<speak version=\"1.0\" xmlns=\"http://www.w3.org/2001/10/synthesis\" xml:lang=\"en-US\">{}</speak>",
        xml_escape(text)
    )
}

/// Output of [`synthesize_reply`]: the prepared text/chunks that were spoken and the
/// concatenated 16 kHz mono PCM16 reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynthesizedReply {
    pub audio: AudioPcm,
    pub prepared: PreparedTts,
}

/// Shipped reply-synthesis path: prepare reply text with [`prepare_tts_text`], synthesise
/// each prepared chunk through `provider`, and concatenate the PCM16 16 kHz mono chunks.
///
/// - Empty/whitespace text → [`SpeechError::Config`] `"text is empty"`.
/// - Text that becomes empty after preparation (e.g. only a fenced code block) →
///   [`SpeechError::Config`] `"text is empty after TTS preparation (only markdown/code formatting)"`.
/// - Every chunk must be valid 16 kHz mono reply PCM (`check_reply_pcm`); the combined
///   audio must stay within the 2 MiB reply cap (`SpeechError::Limit` otherwise).
/// - Provider synthesis errors propagate typed (e.g. timeout/cancellation).
pub fn synthesize_reply(
    provider: &dyn TtsProvider,
    text: &str,
    options: &TtsPrepOptions,
) -> Result<SynthesizedReply, SpeechError> {
    if text.trim().is_empty() {
        return Err(SpeechError::Config("text is empty".to_string()));
    }
    let prepared = prepare_tts_text(text, options);
    if prepared.chunks.is_empty() {
        return Err(SpeechError::Config(
            "text is empty after TTS preparation (only markdown/code formatting)".to_string(),
        ));
    }
    let mut pcm16: Vec<i16> = Vec::new();
    for chunk in &prepared.chunks {
        let audio = provider.synthesize(&chunk.text)?;
        check_reply_pcm(&audio)?;
        let total = pcm16.len() + audio.pcm16.len();
        if total > MAX_REPLY_SAMPLES_16K {
            return Err(SpeechError::limit(
                "reply audio samples",
                MAX_REPLY_SAMPLES_16K,
                total,
            ));
        }
        pcm16.extend_from_slice(&audio.pcm16);
    }
    let audio = AudioPcm {
        sample_rate: crate::TARGET_SAMPLE_RATE,
        channels: 1,
        pcm16,
    };
    check_reply_pcm(&audio)?;
    Ok(SynthesizedReply { audio, prepared })
}
