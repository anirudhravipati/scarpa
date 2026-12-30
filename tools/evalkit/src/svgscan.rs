//! `svg-colour-scan` — exact port of the EV-C contrast token scan of
//! scripts/design-eval.py:
//!
//!   for path in svg_files:
//!       s = open(path, encoding='utf-8').read()
//!       for m in re.finditer(r'(?:fill)="(#[0-9A-Fa-f]{6})"', s):
//!           fill_colours.add(m.group(1).upper())
//!       for m in re.finditer(r'stroke="(#[0-9A-Fa-f]{6})"', s):
//!           c = m.group(1).upper()
//!           stroke_colours[c] = stroke_colours.get(c, 0) + 1
//!   structural = {c: n for c, n in stroke_colours.items() if c not in fill_colours}
//!
//! Request:  {"files": [path, ...]}
//! Response: {"fill_colours": sorted list, "stroke_counts": {COLOUR: n}}
//!
//! The regular expressions are ASCII literals with a fixed 6-hex-digit group,
//! so scanning the UTF-8 bytes for the literal `fill="` / `stroke="` followed
//! by `#` + 6 hex digits + `"` and resuming after a match is exactly Python's
//! leftmost non-overlapping `re.finditer` over the decoded text. The file must
//! be valid UTF-8 (Python `open(..., encoding='utf-8')` would raise otherwise).
//! `(?:fill)` has no word boundary: `data-fill="#AABBCC"` matches too, as in
//! Python. `fill-colour="#..."` does not match (`fill="` literal required).

use std::collections::BTreeSet;
use std::fs;

use serde_json::{json, Map, Value};

/// Find `needle` in `hay` at or after `from`.
fn find_from(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() || from > hay.len() - needle.len() {
        return None;
    }
    let mut i = from;
    let last = hay.len() - needle.len();
    while i <= last {
        if hay[i] == needle[0] && &hay[i..i + needle.len()] == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[inline]
fn is_hex(b: u8) -> bool {
    matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F')
}

#[inline]
fn upper_hex(b: u8) -> u8 {
    if matches!(b, b'a'..=b'f') {
        b - 32
    } else {
        b
    }
}

/// Scan `bytes` for `needle` + `"` + `#` + 6 hex digits + `"`, calling `sink`
/// with the uppercased `#RRGGBB` for each leftmost non-overlapping match.
fn scan(bytes: &[u8], needle: &[u8], mut sink: impl FnMut([u8; 7])) {
    let n = needle.len();
    let mut pos = 0usize;
    while let Some(p) = find_from(bytes, needle, pos) {
        let q = p + n;
        if q + 8 <= bytes.len()
            && bytes[q] == b'#'
            && bytes[q + 1..q + 7].iter().all(|&b| is_hex(b))
            && bytes[q + 7] == b'"'
        {
            let mut colour = [0u8; 7];
            colour[0] = b'#';
            for k in 0..6 {
                colour[1 + k] = upper_hex(bytes[q + 1 + k]);
            }
            sink(colour);
            pos = q + 8;
        } else {
            pos = p + 1;
        }
    }
}

pub fn run(req: &Value) -> Result<Value, String> {
    let files_val = req
        .get("files")
        .ok_or_else(|| "missing required field 'files'".to_string())?;
    let files = files_val
        .as_array()
        .ok_or_else(|| format!("field 'files' must be an array, got {}", files_val))?;

    let mut fill_colours: BTreeSet<String> = BTreeSet::new();
    let mut stroke_counts: Map<String, Value> = Map::new();

    for (idx, f) in files.iter().enumerate() {
        let path = f
            .as_str()
            .ok_or_else(|| format!("files[{}] must be a string path, got {}", idx, f))?;
        let bytes = fs::read(path).map_err(|e| format!("cannot read '{}': {}", path, e))?;
        std::str::from_utf8(&bytes)
            .map_err(|e| format!("'{}' is not valid UTF-8: {}", path, e))?;

        scan(&bytes, b"fill=\"", |colour| {
            let s = String::from_utf8(colour.to_vec()).expect("ASCII hex colour");
            fill_colours.insert(s);
        });
        scan(&bytes, b"stroke=\"", |colour| {
            let s = String::from_utf8(colour.to_vec()).expect("ASCII hex colour");
            let n = stroke_counts
                .get(&s)
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                + 1;
            stroke_counts.insert(s, json!(n));
        });
    }

    let fills: Vec<String> = fill_colours.into_iter().collect();
    Ok(json!({
        "fill_colours": fills,
        "stroke_counts": stroke_counts,
    }))
}
