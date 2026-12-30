//! Small JSON request helpers shared by the kernels.
//!
//! Numbers are read the way the Python harness treats them: `int(x)` truncates
//! toward zero, so a float JSON number is accepted where the Python calls
//! `int(...)`.

use serde_json::Value;

/// A required string field.
pub fn req_str<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    match v.get(key) {
        Some(Value::String(s)) => Ok(s),
        Some(other) => Err(format!("field '{}' must be a string, got {}", key, other)),
        None => Err(format!("missing required field '{}'", key)),
    }
}

/// Python `int(x)` for a JSON number: truncates a float toward zero.
pub fn as_int(v: &Value) -> Option<i64> {
    if let Some(i) = v.as_i64() {
        return Some(i);
    }
    if let Some(u) = v.as_u64() {
        return Some(u.min(i64::MAX as u64) as i64);
    }
    v.as_f64().map(|f| f.trunc() as i64)
}

/// A required integer field (accepts a float and truncates like `int()`).
pub fn req_i64(v: &Value, key: &str) -> Result<i64, String> {
    match v.get(key) {
        Some(x) => as_int(x).ok_or_else(|| format!("field '{}' must be a number, got {}", key, x)),
        None => Err(format!("missing required field '{}'", key)),
    }
}

/// An optional integer field with a default.
#[allow(dead_code)]
pub fn opt_i64(v: &Value, key: &str, default: i64) -> Result<i64, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(x) => as_int(x).ok_or_else(|| format!("field '{}' must be a number, got {}", key, x)),
    }
}

/// A required numeric field as f64.
pub fn req_f64(v: &Value, key: &str) -> Result<f64, String> {
    match v.get(key) {
        Some(Value::Number(n)) => n
            .as_f64()
            .ok_or_else(|| format!("field '{}' is not representable as a number", key)),
        Some(other) => Err(format!("field '{}' must be a number, got {}", key, other)),
        None => Err(format!("missing required field '{}'", key)),
    }
}

/// An optional numeric field as f64.
pub fn opt_f64(v: &Value, key: &str, default: f64) -> Result<f64, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(n)) => n
            .as_f64()
            .ok_or_else(|| format!("field '{}' is not representable as a number", key)),
        Some(other) => Err(format!("field '{}' must be a number, got {}", key, other)),
    }
}

/// A `[r, g, b]` byte triple.
pub fn as_rgb(v: &Value, what: &str) -> Result<[u8; 3], String> {
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{} must be an [r, g, b] array, got {}", what, v))?;
    if arr.len() != 3 {
        return Err(format!("{} must have 3 channels, got {}", what, arr.len()));
    }
    let mut out = [0u8; 3];
    for (k, item) in arr.iter().enumerate() {
        let n = as_int(item)
            .ok_or_else(|| format!("{} channel {} is not a number: {}", what, k, item))?;
        if !(0..=255).contains(&n) {
            return Err(format!("{} channel {} is out of range 0..255: {}", what, k, n));
        }
        out[k] = n as u8;
    }
    Ok(out)
}

/// A required `[r, g, b]` field.
pub fn req_rgb(v: &Value, key: &str) -> Result<[u8; 3], String> {
    match v.get(key) {
        Some(x) => as_rgb(x, &format!("field '{}'", key)),
        None => Err(format!("missing required field '{}'", key)),
    }
}

/// A `[a, b, c, d]` integer rect.
pub fn as_rect(v: &Value, what: &str) -> Result<[i64; 4], String> {
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{} must be a [x0, y0, x1, y1] array, got {}", what, v))?;
    if arr.len() != 4 {
        return Err(format!("{} must have 4 numbers, got {}", what, arr.len()));
    }
    let mut out = [0i64; 4];
    for (k, item) in arr.iter().enumerate() {
        out[k] = as_int(item)
            .ok_or_else(|| format!("{} entry {} is not a number: {}", what, k, item))?;
    }
    Ok(out)
}

/// A required integer rect field.
pub fn req_rect(v: &Value, key: &str) -> Result<[i64; 4], String> {
    match v.get(key) {
        Some(x) => as_rect(x, &format!("field '{}'", key)),
        None => Err(format!("missing required field '{}'", key)),
    }
}

/// An optional list of rects (missing or null -> empty).
pub fn opt_rects(v: &Value, key: &str) -> Result<Vec<[i64; 4]>, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                out.push(as_rect(item, &format!("field '{}'[{}]", key, i))?);
            }
            Ok(out)
        }
        Some(other) => Err(format!("field '{}' must be an array of rects, got {}", key, other)),
    }
}

/// Max of three i64 values.
#[inline]
pub fn max3(a: i64, b: i64, c: i64) -> i64 {
    a.max(b).max(c)
}

/// `viewer_diff_rgb`: max channel absolute difference between two RGB colours.
#[inline]
pub fn diff_rgb(a: [u8; 3], b: [u8; 3]) -> i64 {
    max3(
        (a[0] as i64 - b[0] as i64).abs(),
        (a[1] as i64 - b[1] as i64).abs(),
        (a[2] as i64 - b[2] as i64).abs(),
    )
}
