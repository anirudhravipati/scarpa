//! Command-name patterns used by `tools.commands` and `permissions.commit_command_allow`.
//!
//! Supported forms (validated strictly, so a spec cannot smuggle an unexpected pattern):
//! - `"*"` — every command;
//! - `"prefix.*"` — every command whose name starts with `prefix.`;
//! - `"prefix*"` — every command whose name starts with `prefix`;
//! - an exact command name such as `"drawing.line.create"`.
//!
//! A `*` anywhere else is refused. The allowlist for `commit: "auto"` accepts exact names only
//! (checked in `spec.rs`), because a wildcard could silently cover destructive commands.

/// Validate one pattern. Returns a human explanation when the pattern is malformed.
pub fn validate_pattern(pattern: &str) -> Result<(), String> {
    if pattern.is_empty() {
        return Err("pattern must not be empty".to_string());
    }
    if pattern.len() > 128 {
        return Err(format!(
            "prefix pattern is longer than 128 characters: {pattern:?}"
        ));
    }
    if pattern.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(format!(
            "pattern must not contain whitespace or control characters: {pattern:?}"
        ));
    }
    if pattern == "*" {
        return Ok(());
    }
    let stars = pattern.chars().filter(|&c| c == '*').count();
    if stars > 1 {
        return Err(format!(
            "pattern may contain at most one '*': {pattern:?}"
        ));
    }
    if stars == 1 && !pattern.ends_with('*') {
        return Err(format!(
            "pattern may only use '*' as a trailing wildcard: {pattern:?}"
        ));
    }
    let trailing_star = pattern.ends_with('*');
    let body = pattern.trim_end_matches('*');
    if body.is_empty() {
        // "*" handled above; "**" refused by the count check.
        return Err(format!("invalid pattern: {pattern:?}"));
    }
    // Command names are dot-separated tokens; allow the token alphabet plus dots. A prefix
    // pattern may end in '.' (e.g. "drawing.*") to match a namespace; an exact name may not.
    let ok = body
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && !body.starts_with('.')
        && (trailing_star || !body.ends_with('.'))
        && !body.contains("..");
    if !ok {
        return Err(format!(
            "pattern must be a command name/prefix (letters, digits, '_', '-', '.') with an optional trailing '*': {pattern:?}"
        ));
    }
    Ok(())
}

/// Does `pattern` (already validated) match the command name `name`?
pub fn pattern_matches(pattern: &str, name: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return name.starts_with(prefix);
    }
    pattern == name
}

/// Does any pattern in `patterns` match `name`?
pub fn any_pattern_matches(patterns: &[String], name: &str) -> bool {
    patterns.iter().any(|p| pattern_matches(p, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_prefix_matching() {
        assert!(pattern_matches("*", "drawing.line.create"));
        assert!(pattern_matches("drawing.*", "drawing.line.create"));
        assert!(!pattern_matches("drawing.*", "drawing"));
        assert!(!pattern_matches("drawing.*", "sheet.create"));
        assert!(pattern_matches("drawing.line.*", "drawing.line.create"));
        assert!(!pattern_matches("drawing.line.*", "drawing.line"));
        assert!(pattern_matches("draw*", "drawing.line.create"));
        assert!(!pattern_matches("draw.*", "drawing.line.create"));
        assert!(pattern_matches("sheet.*", "sheet.viewport.delete"));
        assert!(pattern_matches("layer.set", "layer.set"));
        assert!(!pattern_matches("layer.set", "layer.create"));
    }

    #[test]
    fn validation_refuses_inner_or_repeated_wildcards_and_garbage() {
        assert!(validate_pattern("*").is_ok());
        assert!(validate_pattern("drawing.*").is_ok());
        assert!(validate_pattern("drawing.line.create").is_ok());
        assert!(validate_pattern("drawing.*.create").is_err());
        assert!(validate_pattern("**").is_err());
        assert!(validate_pattern("").is_err());
        assert!(validate_pattern("drawing line").is_err());
        assert!(validate_pattern("drawing..create").is_err());
        assert!(validate_pattern(".drawing").is_err());
        assert!(validate_pattern("drawing.").is_err());
        assert!(validate_pattern("drawing;erase").is_err());
        assert!(validate_pattern(&format!("{}*", "a".repeat(129))).is_err());
    }
}
