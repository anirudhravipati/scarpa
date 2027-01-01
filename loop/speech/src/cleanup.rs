//! Deterministic transcript cleanup (no LLM).
//!
//! Philosophy (from `docs/paper-loop/speech.md`, "Engine + cleanup review"): speech is not
//! writing; clean conservatively and deterministically; **never add, reorder or change
//! words** except for the explicit, opt-in rules below. The raw transcript is always
//! preserved in [`CleanupResult::raw`] alongside [`CleanupResult::cleaned`].
//!
//! Styles:
//!
//! | style | fillers | whitespace/spacing | sentence repair | notes commands | close last sentence |
//! |---|---|---|---|---|---|
//! | `polished` (default) | removed (en list) | yes | premature breaks, question marks, capitals | kept as words | yes (`.`) |
//! | `casual` | kept | yes | capitals only | kept as words | no |
//! | `notes` | removed (en list) | yes | premature breaks, question marks, capitals per line | `new line`, `new paragraph`, `bullet point`, `next bullet` | no |
//! | `verbatim` | no | no | no | no | no — output equals raw byte-for-byte |
//!
//! Opt-in rules (all **off by default**):
//!
//! - `format_numbers`: only safe clock-time rewriting in English: `<one..twelve> [<ten|
//!   fifteen|twenty|thirty|forty|fifty|forty-five>] <am|pm|a.m.|p.m.>` → `3 p.m.` / `3:30 p.m.`,
//!   and `<one..twelve> o'clock` → `3 o'clock`. Spoken dimensions and measurements ("two point
//!   four metres", "offset two forty", "3.5 m") are never touched, with or without this flag.
//! - `resolve_self_corrections`: English markers `actually`, `no wait`, `wait no`, `i mean`,
//!   `i meant`, `sorry` replace the preceding clause (back to the last sentence terminator)
//!   with the words after the marker: "three p.m., actually four" → "Four." The marker is
//!   left alone when nothing precedes it in the sentence.
//! - `collapse_restarts`: drops an immediately repeated plain alphabetic word
//!   ("the the" → "the"). Off by default because it can delete real words ("that that").
//!
//! Filler list (English only; other languages have no filler list yet): `um`, `uh`, `erm`,
//! `uhh`, `umm`, `hmm`. A filler is removed only as a standalone token (outer punctuation
//! ignored); multi-word discourse fillers ("you know", "like") are kept. `er` was removed
//! from the list after review because "ER" is a real acronym/word (emergency room,
//! entity-relationship); quality remains conservative over aggressive.
//!
//! Sentence/question repair is English-only and conservative: a sentence ending in `.` (or
//! unterminated) is turned into a question only when it starts with a wh-word followed by a
//! non-pronoun ("What time is it." → "What time is it?") or an auxiliary followed by a
//! subject pronoun ("Can you …", "Is it …", "Do you …"; "Do it now." and "Have it checked."
//! are left alone). A `.` followed by a lowercase continuation word ("and", "or", "but",
//! "so", "because", "which", "that", "with", "for", "to", "of", "in", "on", "at", "from",
//! "by", "then", "while", "when", "where") is treated as a premature break and becomes a
//! comma. Abbreviations (`p.m.`, `a.m.`, `e.g.`, `i.e.`, `etc.`, `vs.`, `mr.`, …) are never
//! treated as sentence terminators.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::SpeechError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanupStyle {
    Polished,
    Casual,
    Notes,
    Verbatim,
}

impl CleanupStyle {
    pub const ALL: [CleanupStyle; 4] = [
        CleanupStyle::Polished,
        CleanupStyle::Casual,
        CleanupStyle::Notes,
        CleanupStyle::Verbatim,
    ];

    pub fn parse(value: &str) -> Result<Self, SpeechError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "polished" => Ok(CleanupStyle::Polished),
            "casual" => Ok(CleanupStyle::Casual),
            "notes" => Ok(CleanupStyle::Notes),
            "verbatim" => Ok(CleanupStyle::Verbatim),
            other => Err(SpeechError::Config(format!(
                "unsupported cleanup style {other:?} (expected polished, casual, notes or verbatim)"
            ))),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CleanupStyle::Polished => "polished",
            CleanupStyle::Casual => "casual",
            CleanupStyle::Notes => "notes",
            CleanupStyle::Verbatim => "verbatim",
        }
    }
}

impl fmt::Display for CleanupStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupOptions {
    pub style: CleanupStyle,
    /// BCP-47-ish language hint (`en`, `en-US`, `zh`, …). `None` is treated as `en`.
    pub language: Option<String>,
    /// Opt-in: only safe English clock-time rewriting. Default `false`.
    pub format_numbers: bool,
    /// Opt-in: resolve English self-correction markers. Default `false`.
    pub resolve_self_corrections: bool,
    /// Opt-in: collapse immediately repeated plain words. Default `false`.
    pub collapse_restarts: bool,
}

impl Default for CleanupOptions {
    fn default() -> Self {
        CleanupOptions {
            style: CleanupStyle::Polished,
            language: Some("en".to_string()),
            format_numbers: false,
            resolve_self_corrections: false,
            collapse_restarts: false,
        }
    }
}

impl CleanupOptions {
    pub fn new(style: CleanupStyle) -> Self {
        CleanupOptions {
            style,
            ..CleanupOptions::default()
        }
    }

    pub fn with_language(mut self, language: Option<&str>) -> Self {
        self.language = language.map(|s| s.to_string());
        self
    }

    /// True when the language hint is English (or unset).
    pub fn is_english(&self) -> bool {
        match self.language.as_deref() {
            None => true,
            Some(l) => l.trim().to_ascii_lowercase().starts_with("en"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanupRule {
    Whitespace,
    FillersRemoved,
    NotesFormatted,
    TimeFormatted,
    SelfCorrectionResolved,
    RestartsCollapsed,
    PrematureBreaksJoined,
    QuestionsRepaired,
    SentencesCapitalised,
    SentencesClosed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupResult {
    /// The transcript exactly as the recognizer produced it.
    pub raw: String,
    /// The cleaned transcript (equals `raw` for [`CleanupStyle::Verbatim`]).
    pub cleaned: String,
    pub style: CleanupStyle,
    pub removed_fillers: usize,
    pub removed_restarts: usize,
    pub resolved_self_corrections: usize,
    pub formatted_times: usize,
    /// Which rules changed the text (deduplicated, in application order).
    pub rules: Vec<CleanupRule>,
}

fn note_rule(rules: &mut Vec<CleanupRule>, rule: CleanupRule) {
    if !rules.contains(&rule) {
        rules.push(rule);
    }
}

/// English standalone hesitation sounds removed by `polished` and `notes`.
/// Deliberately small; `er` is excluded because "ER" is a real acronym/word.
pub const FILLER_WORDS_EN: &[&str] = &["um", "uh", "erm", "uhh", "umm", "hmm"];

/// Conservative filler list per language. Only English has a list in v0; every other
/// language returns an empty slice (nothing is removed).
pub fn filler_words(language: Option<&str>) -> &'static [&'static str] {
    match language {
        None => FILLER_WORDS_EN,
        Some(l) if l.trim().to_ascii_lowercase().starts_with("en") => FILLER_WORDS_EN,
        Some(_) => &[],
    }
}

const CONTINUATION_WORDS: &[&str] = &[
    "and", "or", "but", "so", "because", "which", "that", "with", "for", "to", "of", "in", "on",
    "at", "from", "by", "then", "while", "when", "where",
];

const ABBREVIATIONS: &[&str] = &[
    "p.m.", "a.m.", "e.g.", "i.e.", "etc.", "vs.", "mr.", "mrs.", "ms.", "dr.", "prof.", "st.",
];

const WH_WORDS: &[&str] = &[
    "what", "why", "how", "when", "where", "who", "which", "whose",
];

/// Run deterministic cleanup. Pure function; never adds, reorders or changes words outside
/// the documented opt-in rules, and always returns the raw transcript unchanged in `raw`.
pub fn cleanup(raw: &str, options: &CleanupOptions) -> CleanupResult {
    let style = options.style;
    let mut result = CleanupResult {
        raw: raw.to_string(),
        cleaned: raw.to_string(),
        style,
        removed_fillers: 0,
        removed_restarts: 0,
        resolved_self_corrections: 0,
        formatted_times: 0,
        rules: Vec::new(),
    };
    if style == CleanupStyle::Verbatim || raw.is_empty() {
        return result;
    }
    let en = options.is_english();
    let normalised = normalise_text(raw);
    if normalised != raw {
        note_rule(&mut result.rules, CleanupRule::Whitespace);
    }
    if normalised.is_empty() {
        result.cleaned = String::new();
        return result;
    }
    let tokens: Vec<String> = normalised.split(' ').map(|s| s.to_string()).collect();

    result.cleaned = match style {
        CleanupStyle::Notes => {
            let lines = split_notes_commands(tokens, &mut result);
            let mut out_lines: Vec<String> = Vec::new();
            for line in lines {
                if line.blank {
                    // Collapse runs of blank lines; drop leading blanks.
                    if !out_lines.is_empty() && out_lines.last().map(|l| !l.is_empty()).unwrap_or(false) {
                        out_lines.push(String::new());
                    }
                    continue;
                }
                let cleaned_tokens = clean_tokens(
                    line.tokens,
                    options,
                    en,
                    LineKind::NoteLine,
                    &mut result,
                );
                if cleaned_tokens.is_empty() {
                    continue;
                }
                let joined = cleaned_tokens.join(" ");
                if line.bullet {
                    out_lines.push(format!("- {joined}"));
                } else {
                    out_lines.push(joined);
                }
            }
            while out_lines.last().map(|l| l.is_empty()).unwrap_or(false) {
                out_lines.pop();
            }
            out_lines.join("\n")
        }
        CleanupStyle::Polished | CleanupStyle::Casual => {
            clean_tokens(tokens, options, en, LineKind::Text, &mut result).join(" ")
        }
        CleanupStyle::Verbatim => unreachable!("verbatim returned above"),
    };
    result
}

/// Cleanup with default options (`polished`, English, every opt-in rule off).
pub fn cleanup_default(raw: &str) -> CleanupResult {
    cleanup(raw, &CleanupOptions::default())
}

// ---------------------------------------------------------------------------
// Text / token helpers
// ---------------------------------------------------------------------------

fn normalise_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut pending_space = false;
    for c in raw.chars() {
        if c.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_space && !out.is_empty() {
            if !matches!(
                c,
                ',' | '.' | ';' | ':' | '!' | '?' | '%' | ')' | ']' | '}' | '，' | '。' | '；' | '：'
            ) {
                out.push(' ');
            }
        }
        out.push(c);
        pending_space = false;
    }
    out
}

/// Strip leading/trailing non-alphanumeric characters (outer punctuation).
fn strip_edge_punct(token: &str) -> &str {
    token.trim_matches(|c: char| !c.is_alphanumeric())
}

/// Lower-cased word with outer punctuation removed.
fn core_word(token: &str) -> String {
    strip_edge_punct(token).to_lowercase()
}

fn is_abbreviation(token: &str) -> bool {
    let lower = token.to_lowercase();
    let trimmed = lower.trim_matches(|c: char| {
        matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’' | '(' | ')' | '[' | ']')
    });
    if ABBREVIATIONS.contains(&trimmed) {
        return true;
    }
    // Formatted clock times ("3 p.m.", "3:30 a.m.") end with an abbreviation dot, not a
    // sentence terminator.
    for abbr in ["p.m.", "a.m."] {
        if let Some(prefix) = trimmed.strip_suffix(abbr) {
            if !prefix.is_empty()
                && (prefix.ends_with(' ')
                    || prefix.chars().all(|c| c.is_ascii_digit() || c == ':'))
            {
                return true;
            }
        }
    }
    false
}

/// Byte index and character of a sentence-terminal punctuation mark at the end of `token`
/// (skipping trailing closing quotes/brackets). Abbreviations return `None`.
fn terminal_punct_index(token: &str) -> Option<(usize, char)> {
    if is_abbreviation(token) {
        return None;
    }
    for (i, c) in token.char_indices().rev() {
        if matches!(c, '"' | '\'' | '”' | '’' | ')' | ']' | '}') {
            continue;
        }
        if matches!(c, '.' | '!' | '?') {
            return Some((i, c));
        }
        return None;
    }
    None
}

fn replace_char_at(token: &str, byte_idx: usize, new_char: char) -> String {
    let mut out = String::with_capacity(token.len());
    out.push_str(&token[..byte_idx]);
    out.push(new_char);
    out.push_str(&token[byte_idx + 1..]);
    out
}

/// Append sentence punctuation `ch` to the last token, handling trailing commas and
/// abbreviation dots without doubling periods.
fn append_sentence_punct(token: &str, ch: char) -> String {
    let mut base = token;
    while let Some(last) = base.chars().last() {
        if matches!(last, ',' | ';' | ':' | '，' | '；' | '：') {
            base = &base[..base.len() - last.len_utf8()];
        } else {
            break;
        }
    }
    if ch == '.' && base.ends_with('.') {
        return base.to_string();
    }
    if ch == '?' && base.ends_with('.') {
        if is_abbreviation(base) {
            return format!("{base}?");
        }
        let idx = base.len() - 1;
        return format!("{}?", &base[..idx]);
    }
    format!("{base}{ch}")
}

fn starts_with_lowercase_alpha(token: &str) -> bool {
    for c in token.chars() {
        if c.is_alphabetic() {
            return c.is_lowercase();
        }
        if c.is_numeric() {
            return false;
        }
    }
    false
}

/// Capitalise the first character after leading quotes/brackets when it is a lowercase
/// letter. Returns `(new_token, changed)`. Tokens starting with a digit are left alone.
fn capitalise_token(token: &str) -> (String, bool) {
    for (i, c) in token.char_indices() {
        if matches!(c, '"' | '\'' | '“' | '‘' | '(' | '[') {
            continue;
        }
        if c.is_alphabetic() {
            if c.is_uppercase() {
                return (token.to_string(), false);
            }
            let mut upper = c.to_uppercase();
            let first = upper.next().unwrap();
            let mut out = String::with_capacity(token.len() + 4);
            out.push_str(&token[..i]);
            out.push(first);
            out.extend(upper);
            out.push_str(&token[i + c.len_utf8()..]);
            return (out, true);
        }
        return (token.to_string(), false);
    }
    (token.to_string(), false)
}

fn is_plain_word(token: &str) -> bool {
    !token.is_empty() && token.chars().all(|c| c.is_alphabetic())
}

// ---------------------------------------------------------------------------
// Notes commands
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct NoteLine {
    bullet: bool,
    blank: bool,
    tokens: Vec<String>,
}

/// Split token stream into note lines using voice commands (`new line`, `new paragraph`,
/// `bullet point`, `next bullet`). Command words are removed from the text.
fn split_notes_commands(tokens: Vec<String>, result: &mut CleanupResult) -> Vec<NoteLine> {
    let mut lines: Vec<NoteLine> = Vec::new();
    let mut cur = NoteLine::default();
    let mut i = 0usize;
    let mut any_command = false;
    while i < tokens.len() {
        let w0 = core_word(&tokens[i]);
        let w1 = if i + 1 < tokens.len() {
            core_word(&tokens[i + 1])
        } else {
            String::new()
        };
        if w0 == "new" && w1 == "line" {
            if !cur.tokens.is_empty() {
                lines.push(std::mem::replace(&mut cur, NoteLine::default()));
            }
            any_command = true;
            i += 2;
            continue;
        }
        if w0 == "new" && (w1 == "paragraph" || w1 == "para") {
            if !cur.tokens.is_empty() {
                lines.push(std::mem::replace(&mut cur, NoteLine::default()));
            }
            lines.push(NoteLine {
                bullet: false,
                blank: true,
                tokens: Vec::new(),
            });
            any_command = true;
            i += 2;
            continue;
        }
        if (w0 == "bullet" && w1 == "point") || (w0 == "next" && w1 == "bullet") {
            if !cur.tokens.is_empty() {
                lines.push(std::mem::replace(&mut cur, NoteLine::default()));
            }
            cur = NoteLine {
                bullet: true,
                blank: false,
                tokens: Vec::new(),
            };
            any_command = true;
            i += 2;
            continue;
        }
        cur.tokens.push(tokens[i].clone());
        i += 1;
    }
    if !cur.tokens.is_empty() || cur.blank || lines.is_empty() {
        lines.push(cur);
    }
    if any_command {
        note_rule(&mut result.rules, CleanupRule::NotesFormatted);
    }
    lines
}

// ---------------------------------------------------------------------------
// Token pipeline
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Text,
    NoteLine,
}

fn clean_tokens(
    mut tokens: Vec<String>,
    options: &CleanupOptions,
    en: bool,
    kind: LineKind,
    result: &mut CleanupResult,
) -> Vec<String> {
    tokens.retain(|t| !t.is_empty());
    if tokens.is_empty() {
        return tokens;
    }
    let style = options.style;

    // 1. Conservative filler removal (polished + notes, English list only).
    if matches!(style, CleanupStyle::Polished | CleanupStyle::Notes) {
        let fillers = filler_words(options.language.as_deref());
        if !fillers.is_empty() {
            let before = tokens.len();
            tokens.retain(|t| {
                let core = core_word(t);
                !( !core.is_empty() && fillers.contains(&core.as_str()) )
            });
            let removed = before - tokens.len();
            if removed > 0 {
                result.removed_fillers += removed;
                note_rule(&mut result.rules, CleanupRule::FillersRemoved);
            }
        }
    }
    if tokens.is_empty() {
        return tokens;
    }

    // 2. Opt-in self-correction resolution.
    if options.resolve_self_corrections && en {
        let n = resolve_self_corrections(&mut tokens);
        if n > 0 {
            result.resolved_self_corrections += n;
            note_rule(&mut result.rules, CleanupRule::SelfCorrectionResolved);
        }
        tidy_punctuation_tokens(&mut tokens);
    }

    // 3. Opt-in restart collapsing.
    if options.collapse_restarts {
        let n = collapse_restarts_tokens(&mut tokens);
        if n > 0 {
            result.removed_restarts += n;
            note_rule(&mut result.rules, CleanupRule::RestartsCollapsed);
        }
    }
    if tokens.is_empty() {
        return tokens;
    }

    // 4. Opt-in safe clock-time formatting (English only).
    if options.format_numbers && en {
        let n = format_clock_times(&mut tokens);
        if n > 0 {
            result.formatted_times += n;
            note_rule(&mut result.rules, CleanupRule::TimeFormatted);
        }
    }

    // 5. Sentence repair (not for casual).
    if style != CleanupStyle::Casual && en {
        let joined = join_premature_breaks(&mut tokens);
        if joined > 0 {
            note_rule(&mut result.rules, CleanupRule::PrematureBreaksJoined);
        }
    }
    if style != CleanupStyle::Casual {
        let close_last = style == CleanupStyle::Polished && kind == LineKind::Text;
        let (questions, closed) = repair_questions_and_close(&mut tokens, en, close_last);
        if questions > 0 {
            note_rule(&mut result.rules, CleanupRule::QuestionsRepaired);
        }
        if closed > 0 {
            note_rule(&mut result.rules, CleanupRule::SentencesClosed);
        }
    }

    // 6. Capitalisation (all non-verbatim styles).
    let mut changed_caps = 0usize;
    let mut sentence_start = true;
    for token in tokens.iter_mut() {
        if sentence_start {
            let (new_token, changed) = capitalise_token(token);
            if changed {
                changed_caps += 1;
                *token = new_token;
            }
            sentence_start = false;
        }
        // English first-person pronoun: "i" and contractions such as "i'm" -> "I", "I'm".
        if en {
            if token == "i" {
                *token = "I".to_string();
                changed_caps += 1;
            } else if token.starts_with("i'") && token.len() > 2 {
                let rest = token[1..].to_string();
                if rest.chars().all(|c| c.is_alphabetic() || c == '\'') {
                    *token = format!("I{rest}");
                    changed_caps += 1;
                }
            }
        }
        if terminal_punct_index(token).is_some() {
            sentence_start = true;
        }
    }
    if changed_caps > 0 {
        note_rule(&mut result.rules, CleanupRule::SentencesCapitalised);
    }

    tokens.retain(|t| !t.is_empty());
    tokens
}

fn tidy_punctuation_tokens(tokens: &mut Vec<String>) {
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    for token in tokens.drain(..) {
        if token.is_empty() {
            continue;
        }
        let only_comma = token
            .chars()
            .all(|c| matches!(c, ',' | ';' | ':' | '，' | '；' | '：'));
        if only_comma {
            let prev_bad = match out.last() {
                None => true,
                Some(prev) => {
                    prev.ends_with(',')
                        || prev.ends_with(';')
                        || prev.ends_with(':')
                        || terminal_punct_index(prev).is_some()
                }
            };
            if prev_bad {
                continue;
            }
        }
        out.push(token);
    }
    *tokens = out;
}

// ---------------------------------------------------------------------------
// Premature sentence breaks
// ---------------------------------------------------------------------------

fn join_premature_breaks(tokens: &mut Vec<String>) -> usize {
    let mut joined = 0usize;
    if tokens.len() < 2 {
        return 0;
    }
    for i in 0..tokens.len() - 1 {
        let Some((idx, ch)) = terminal_punct_index(&tokens[i]) else {
            continue;
        };
        if ch != '.' {
            continue;
        }
        // Do not touch ellipses ("..." / "..").
        if idx > 0 && tokens[i].as_bytes()[idx - 1] == b'.' {
            continue;
        }
        let next = tokens[i + 1].clone();
        if starts_with_lowercase_alpha(&next)
            && CONTINUATION_WORDS.contains(&core_word(&next).as_str())
        {
            tokens[i] = replace_char_at(&tokens[i], idx, ',');
            joined += 1;
        }
    }
    joined
}

// ---------------------------------------------------------------------------
// Question-mark repair and closing
// ---------------------------------------------------------------------------

fn sentence_looks_like_question(tokens: &[String], en: bool) -> bool {
    if !en || tokens.len() < 2 {
        return false;
    }
    let first = core_word(&tokens[0]);
    let second = core_word(&tokens[1]);
    if first.is_empty() || second.is_empty() {
        return false;
    }
    let second = second.as_str();
    if WH_WORDS.contains(&first.as_str()) {
        // "What I need is a plan." is a statement (subject pronoun right after the wh-word).
        return !matches!(
            second,
            "i" | "you" | "we" | "they" | "he" | "she" | "it" | "this" | "that" | "these" | "those"
        );
    }
    let subject = |set: &[&str]| set.contains(&second);
    match first.as_str() {
        "is" | "are" | "was" | "were" => subject(&[
            "you", "we", "they", "he", "she", "it", "there", "this", "that", "these", "those", "i",
        ]),
        // "Do it now." is an imperative, so do/does/did need a clear subject pronoun.
        "do" | "does" | "did" => subject(&["you", "we", "they", "he", "she", "i", "there"]),
        "can" | "could" | "should" | "would" | "will" => {
            subject(&["you", "we", "they", "he", "she", "it", "i", "there"])
        }
        // "Have it checked." is left alone.
        "have" | "has" | "had" => subject(&["you", "we", "they", "he", "she", "i"]),
        _ => false,
    }
}

/// Repair question marks on question-shaped sentences; in `polished` also close the final
/// open sentence with `.`. Returns `(questions_repaired, sentences_closed)`.
fn repair_questions_and_close(
    tokens: &mut Vec<String>,
    en: bool,
    close_last: bool,
) -> (usize, usize) {
    if tokens.is_empty() {
        return (0, 0);
    }
    let mut questions = 0usize;
    let mut closed = 0usize;
    let total = tokens.len();
    let mut start = 0usize;
    let mut end = 0usize;
    while end < total {
        if terminal_punct_index(&tokens[end]).is_some() {
            let range_end = end + 1;
            let is_last = range_end == total;
            if sentence_looks_like_question(&tokens[start..range_end], en) {
                // Closed sentence: only a '.' becomes '?'.
                let last = range_end - 1;
                if let Some((idx, '.')) = terminal_punct_index(&tokens[last]) {
                    tokens[last] = replace_char_at(&tokens[last], idx, '?');
                    questions += 1;
                }
            } else if is_last && close_last {
                // Already terminated; nothing to close.
            }
            start = range_end;
        }
        end += 1;
    }
    if start < total {
        // Final open sentence (no terminal punctuation).
        let last = total - 1;
        if sentence_looks_like_question(&tokens[start..total], en) {
            tokens[last] = append_sentence_punct(&tokens[last], '?');
            questions += 1;
            let _ = closed;
        } else if close_last {
            tokens[last] = append_sentence_punct(&tokens[last], '.');
            closed += 1;
        }
    }
    (questions, closed)
}

// ---------------------------------------------------------------------------
// Opt-in: self-correction resolution
// ---------------------------------------------------------------------------

fn self_correction_marker_len(tokens: &[String], i: usize) -> Option<usize> {
    let w = core_word(&tokens[i]);
    if w == "actually" || w == "sorry" {
        return Some(1);
    }
    if i + 1 < tokens.len() {
        let w2 = core_word(&tokens[i + 1]);
        match (w.as_str(), w2.as_str()) {
            ("no", "wait") | ("wait", "no") | ("i", "mean") | ("i", "meant") => return Some(2),
            _ => {}
        }
    }
    None
}

/// Replace the preceding clause (back to the previous sentence terminator) and the marker
/// with what follows the marker. Returns the number of resolved self-corrections.
fn resolve_self_corrections(tokens: &mut Vec<String>) -> usize {
    let mut resolved = 0usize;
    let mut i = 0usize;
    while i < tokens.len() {
        let Some(marker_len) = self_correction_marker_len(tokens, i) else {
            i += 1;
            continue;
        };
        let after = i + marker_len;
        // There must be correction words after the marker.
        if after >= tokens.len() {
            i += 1;
            continue;
        }
        // Clause start: the token after the closest earlier sentence terminator.
        let mut clause_start = 0usize;
        for k in (0..i).rev() {
            if terminal_punct_index(&tokens[k]).is_some() {
                clause_start = k + 1;
                break;
            }
        }
        // Nothing before the marker in this sentence: it is not a correction, leave it.
        if clause_start == i {
            i += 1;
            continue;
        }
        tokens.drain(clause_start..after);
        resolved += 1;
        i = clause_start;
    }
    resolved
}

// ---------------------------------------------------------------------------
// Opt-in: restart collapsing
// ---------------------------------------------------------------------------

fn collapse_restarts_tokens(tokens: &mut Vec<String>) -> usize {
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    let mut collapsed = 0usize;
    for token in tokens.drain(..) {
        if let Some(prev) = out.last() {
            if is_plain_word(prev) && is_plain_word(&token) {
                if prev.to_lowercase() == token.to_lowercase() {
                    collapsed += 1;
                    continue;
                }
            }
        }
        out.push(token);
    }
    *tokens = out;
    collapsed
}

// ---------------------------------------------------------------------------
// Opt-in: safe clock-time formatting
// ---------------------------------------------------------------------------

const HOUR_WORDS: &[(&str, &str)] = &[
    ("one", "1"),
    ("two", "2"),
    ("three", "3"),
    ("four", "4"),
    ("five", "5"),
    ("six", "6"),
    ("seven", "7"),
    ("eight", "8"),
    ("nine", "9"),
    ("ten", "10"),
    ("eleven", "11"),
    ("twelve", "12"),
];

const MINUTE_WORDS: &[(&str, &str)] = &[
    ("ten", "10"),
    ("fifteen", "15"),
    ("twenty", "20"),
    ("thirty", "30"),
    ("forty", "40"),
    ("forty-five", "45"),
    ("fifty", "50"),
];

fn hour_word(token: &str) -> Option<&'static str> {
    let lower = token.to_lowercase();
    HOUR_WORDS
        .iter()
        .find(|(w, _)| *w == lower)
        .map(|(_, n)| *n)
}

fn minute_word(token: &str) -> Option<&'static str> {
    let lower = token.to_lowercase();
    MINUTE_WORDS
        .iter()
        .find(|(w, _)| *w == lower)
        .map(|(_, n)| *n)
}

fn ampm_marker(token: &str) -> Option<&'static str> {
    match token.to_lowercase().as_str() {
        "am" | "a.m." => Some("a.m."),
        "pm" | "p.m." => Some("p.m."),
        _ => None,
    }
}

fn is_oclock(token: &str) -> bool {
    matches!(token.to_lowercase().as_str(), "o'clock" | "o’clock")
}

/// Format only unmistakable clock times (`three p.m.`, `three thirty p.m.`, `three o'clock`).
/// Anything else — including spoken dimensions — is left untouched.
fn format_clock_times(tokens: &mut Vec<String>) -> usize {
    let mut count = 0usize;
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    let mut i = 0usize;
    while i < tokens.len() {
        let current = tokens[i].clone();
        if let Some(hour) = hour_word(&current) {
            // <hour> <minute> <ampm>
            if i + 2 < tokens.len() {
                if let (Some(minute), Some(marker)) =
                    (minute_word(&tokens[i + 1]), ampm_marker(&tokens[i + 2]))
                {
                    out.push(format!("{hour}:{minute} {marker}"));
                    count += 1;
                    i += 3;
                    continue;
                }
            }
            // <hour> <ampm>
            if i + 1 < tokens.len() {
                if let Some(marker) = ampm_marker(&tokens[i + 1]) {
                    out.push(format!("{hour} {marker}"));
                    count += 1;
                    i += 2;
                    continue;
                }
                if is_oclock(&tokens[i + 1]) {
                    out.push(format!("{hour} o'clock"));
                    count += 1;
                    i += 2;
                    continue;
                }
            }
        }
        out.push(current);
        i += 1;
    }
    *tokens = out;
    count
}
