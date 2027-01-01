//! Strict SemVer 2.0.0 parser and precedence comparison (no dependencies).
//!
//! Product versions from the repo-root `VERSION` file are `MAJOR.MINOR.PATCH`
//! with optional `-pre.release` (for example `0.2.0-beta.1`). Build metadata
//! is accepted and ignored for precedence.

use std::cmp::Ordering;

use crate::error::{InstallError, InstallResult};

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreId {
    Numeric(u64),
    AlphaNumeric(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pre: Vec<PreId>,
}

fn parse_numeric_id(part: &str) -> Result<u64, String> {
    if part.is_empty() {
        return Err("empty numeric identifier".to_string());
    }
    if !part.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("{part:?} is not numeric"));
    }
    if part.len() > 1 && part.starts_with('0') {
        return Err(format!("numeric identifier {part:?} has a leading zero"));
    }
    part.parse::<u64>()
        .map_err(|_| format!("numeric identifier {part:?} overflows u64"))
}

impl SemVer {
    pub fn parse(text: &str) -> Result<SemVer, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("version is empty".to_string());
        }
        if text.len() > 64 {
            return Err(format!("version {text:?} is longer than 64 characters"));
        }
        if text.starts_with('v') || text.starts_with('V') {
            return Err(format!("version {text:?} must not carry a 'v' prefix"));
        }
        if text.contains(char::is_whitespace) {
            return Err(format!("version {text:?} contains whitespace"));
        }
        let (core_and_pre, build) = match text.split_once('+') {
            Some((left, right)) => (left, Some(right)),
            None => (text, None),
        };
        if let Some(build) = build {
            if build.is_empty()
                || build.split('.').any(|p| {
                    p.is_empty() || !p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
            {
                return Err(format!("invalid build metadata {build:?}"));
            }
        }
        let (core, pre_text) = match core_and_pre.split_once('-') {
            Some((left, right)) => (left, Some(right)),
            None => (core_and_pre, None),
        };
        let mut core_parts = core.split('.');
        let major = core_parts
            .next()
            .ok_or_else(|| "missing major version".to_string())
            .and_then(parse_numeric_id)?;
        let minor = core_parts
            .next()
            .ok_or_else(|| "missing minor version".to_string())
            .and_then(parse_numeric_id)?;
        let patch = core_parts
            .next()
            .ok_or_else(|| "missing patch version".to_string())
            .and_then(parse_numeric_id)?;
        if core_parts.next().is_some() {
            return Err(format!("version core {core:?} has extra dot-separated parts"));
        }
        let mut pre = Vec::new();
        if let Some(pre_text) = pre_text {
            if pre_text.is_empty() {
                return Err("empty pre-release after '-'".to_string());
            }
            for part in pre_text.split('.') {
                if part.is_empty() {
                    return Err("empty pre-release identifier".to_string());
                }
                if !part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return Err(format!("invalid pre-release identifier {part:?}"));
                }
                if part.bytes().all(|b| b.is_ascii_digit()) {
                    pre.push(PreId::Numeric(parse_numeric_id(part)?));
                } else {
                    pre.push(PreId::AlphaNumeric(part.to_string()));
                }
            }
        }
        Ok(SemVer {
            major,
            minor,
            patch,
            pre,
        })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }

    /// SemVer precedence: core numeric comparison, then pre-release rules.
    pub fn precedence(&self, other: &SemVer) -> Ordering {
        let core = (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        if core != Ordering::Equal {
            return core;
        }
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                let mut i = 0;
                loop {
                    match (self.pre.get(i), other.pre.get(i)) {
                        (None, None) => return Ordering::Equal,
                        (None, Some(_)) => return Ordering::Less,
                        (Some(_), None) => return Ordering::Greater,
                        (Some(a), Some(b)) => {
                            let ord = match (a, b) {
                                (PreId::Numeric(x), PreId::Numeric(y)) => x.cmp(y),
                                (PreId::Numeric(_), PreId::AlphaNumeric(_)) => Ordering::Less,
                                (PreId::AlphaNumeric(_), PreId::Numeric(_)) => Ordering::Greater,
                                (PreId::AlphaNumeric(x), PreId::AlphaNumeric(y)) => x.cmp(y),
                            };
                            if ord != Ordering::Equal {
                                return ord;
                            }
                        }
                    }
                    i += 1;
                }
            }
        }
    }
}

/// Compare two versions with a typed error naming `subject`.
pub fn compare_versions(a: &str, b: &str, subject: &str) -> InstallResult<Ordering> {
    let va = parse_version(a, subject)?;
    let vb = parse_version(b, subject)?;
    Ok(va.precedence(&vb))
}

/// Parse a version with a typed error naming `subject`.
pub fn parse_version(text: &str, subject: &str) -> InstallResult<SemVer> {
    SemVer::parse(text).map_err(|reason| InstallError::version(subject, reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_contract_versions_and_orders_them() {
        let stable = SemVer::parse("0.1.0").unwrap();
        let beta1 = SemVer::parse("0.1.0-beta.1").unwrap();
        let beta2 = SemVer::parse("0.1.0-beta.2").unwrap();
        let rc1 = SemVer::parse("0.1.0-rc.1").unwrap();
        let next = SemVer::parse("0.1.1").unwrap();
        let minor = SemVer::parse("0.2.0").unwrap();
        assert!(beta1.precedence(&beta2) == Ordering::Less);
        assert!(beta2.precedence(&rc1) == Ordering::Less);
        assert!(rc1.precedence(&stable) == Ordering::Less);
        assert!(stable.precedence(&next) == Ordering::Less);
        assert!(next.precedence(&minor) == Ordering::Less);
        assert!(stable.precedence(&SemVer::parse("0.1.0").unwrap()) == Ordering::Equal);
        // Build metadata is ignored for precedence.
        assert!(
            SemVer::parse("0.1.0+abc")
                .unwrap()
                .precedence(&stable)
                == Ordering::Equal
        );
        assert!(SemVer::parse("0.1.0-alpha").unwrap().precedence(&beta1) == Ordering::Less);
        assert!(SemVer::parse("1.0.0-alpha.1").unwrap().precedence(&SemVer::parse("1.0.0-alpha.beta").unwrap()) == Ordering::Less);
    }

    #[test]
    fn rejects_malformed_versions() {
        for bad in [
            "", "1", "1.2", "1.2.3.4", "01.2.3", "1.02.3", "1.2.03", "v1.2.3", "1.2.3-",
            "1.2.3-beta.01", "1.2.3-", "1.2.3+", "1.2.3 beta", "1.2.x",
        ] {
            assert!(SemVer::parse(bad).is_err(), "expected {bad:?} to be rejected");
        }
    }
}
