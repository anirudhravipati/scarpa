//! Strict SemVer 2.0.0 parsing and precedence comparison.

use std::cmp::Ordering;
use std::fmt;

use crate::error::{UpdateError, UpdateResult};

const MAX_SEMVER_LEN: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreId {
    Numeric(u64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Vec<PreId>,
    pub build: Option<String>,
}

impl SemVer {
    /// Parse `MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]` strictly (no leading `v`).
    pub fn parse(input: &str) -> UpdateResult<Self> {
        if input.is_empty() {
            return Err(UpdateError::Version("empty version".to_string()));
        }
        if input.len() > MAX_SEMVER_LEN {
            return Err(UpdateError::Version(format!(
                "version is {} chars, above {}",
                input.len(),
                MAX_SEMVER_LEN
            )));
        }
        if !input.is_ascii() {
            return Err(UpdateError::Version(format!(
                "version {input:?} contains non-ASCII characters"
            )));
        }
        let (without_build, build) = match input.split_once('+') {
            Some((v, b)) => {
                if b.is_empty() || b.contains('+') {
                    return Err(UpdateError::Version(format!(
                        "invalid build metadata in {input:?}"
                    )));
                }
                validate_identifiers(b, true, input, "build metadata")?;
                (v, Some(b.to_string()))
            }
            None => (input, None),
        };
        let (core, pre) = match without_build.split_once('-') {
            Some((c, p)) => {
                if p.is_empty() || p.contains('-') && p.split('.').any(|x| x.is_empty()) {
                    return Err(UpdateError::Version(format!(
                        "invalid prerelease in {input:?}"
                    )));
                }
                validate_identifiers(p, false, input, "prerelease")?;
                (c, Some(p.to_string()))
            }
            None => (without_build, None),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return Err(UpdateError::Version(format!(
                "version {input:?} must have MAJOR.MINOR.PATCH"
            )));
        }
        let num = |part: &str, name: &str| -> UpdateResult<u64> {
            if part.is_empty() || !part.bytes().all(|c| c.is_ascii_digit()) {
                return Err(UpdateError::Version(format!(
                    "invalid {name} number {part:?} in {input:?}"
                )));
            }
            if part.len() > 1 && part.starts_with('0') {
                return Err(UpdateError::Version(format!(
                    "leading zero in {name} number in {input:?}"
                )));
            }
            part.parse::<u64>().map_err(|_| {
                UpdateError::Version(format!("{name} number out of range in {input:?}"))
            })
        };
        let major = num(parts[0], "major")?;
        let minor = num(parts[1], "minor")?;
        let patch = num(parts[2], "patch")?;
        let prerelease = match pre {
            None => Vec::new(),
            Some(p) => p
                .split('.')
                .map(|id| {
                    if id.bytes().all(|c| c.is_ascii_digit()) {
                        // Numeric prerelease identifiers must not have leading zeros.
                        let id = id.parse::<u64>().map_err(|_| {
                            UpdateError::Version(format!(
                                "prerelease number out of range in {input:?}"
                            ))
                        })?;
                        Ok(PreId::Numeric(id))
                    } else {
                        Ok(PreId::Text(id.to_string()))
                    }
                })
                .collect::<UpdateResult<Vec<_>>>()?,
        };
        Ok(SemVer {
            major,
            minor,
            patch,
            prerelease,
            build,
        })
    }

    /// Precedence comparison (build metadata is ignored).
    pub fn precedence(&self, other: &SemVer) -> Ordering {
        let core = (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        if core != Ordering::Equal {
            return core;
        }
        match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                for (a, b) in self.prerelease.iter().zip(other.prerelease.iter()) {
                    let ord = match (a, b) {
                        (PreId::Numeric(x), PreId::Numeric(y)) => x.cmp(y),
                        (PreId::Numeric(_), PreId::Text(_)) => Ordering::Less,
                        (PreId::Text(_), PreId::Numeric(_)) => Ordering::Greater,
                        (PreId::Text(x), PreId::Text(y)) => x.as_bytes().cmp(y.as_bytes()),
                    };
                    if ord != Ordering::Equal {
                        return ord;
                    }
                }
                self.prerelease.len().cmp(&other.prerelease.len())
            }
        }
    }
}

fn validate_identifiers(value: &str, is_build: bool, whole: &str, what: &str) -> UpdateResult<()> {
    for id in value.split('.') {
        if id.is_empty() {
            return Err(UpdateError::Version(format!(
                "empty identifier in {what} of {whole:?}"
            )));
        }
        if !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err(UpdateError::Version(format!(
                "invalid character in {what} of {whole:?}"
            )));
        }
        if !is_build
            && id.bytes().all(|c| c.is_ascii_digit())
            && id.len() > 1
            && id.starts_with('0')
        {
            return Err(UpdateError::Version(format!(
                "leading zero in numeric prerelease identifier in {whole:?}"
            )));
        }
        if id.len() > 64 {
            return Err(UpdateError::Version(format!(
                "identifier too long in {what} of {whole:?}"
            )));
        }
    }
    Ok(())
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.prerelease.is_empty() {
            f.write_str("-")?;
            for (i, id) in self.prerelease.iter().enumerate() {
                if i > 0 {
                    f.write_str(".")?;
                }
                match id {
                    PreId::Numeric(n) => write!(f, "{n}")?,
                    PreId::Text(t) => f.write_str(t)?,
                }
            }
        }
        if let Some(b) = &self.build {
            write!(f, "+{b}")?;
        }
        Ok(())
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.precedence(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        self.precedence(other)
    }
}

/// Parse and compare two version strings; returns `a` vs `b` precedence.
pub fn compare_versions(a: &str, b: &str) -> UpdateResult<Ordering> {
    Ok(SemVer::parse(a)?.precedence(&SemVer::parse(b)?))
}
