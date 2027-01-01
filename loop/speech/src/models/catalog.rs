//! Embedded model catalog (`models.json`, schema `scarpa.models/1`).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::validate_filename;
use crate::SpeechError;

pub const CATALOG_SCHEMA: &str = "scarpa.models/1";
pub const EMBEDDED_CATALOG: &str = include_str!("../../models.json");

/// One catalog model entry. URLs/filenames/sizes/hashes are data; `verified` records
/// whether the entry was checked against the source repository.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelEntry {
    pub id: String,
    pub name: String,
    /// `transcribe.cpp` (GGUF) or `whisper.cpp` (ggml fallback).
    pub engine: String,
    pub filename: String,
    /// Hugging Face repo, e.g. `handy-computer/parakeet-ultra-gguf`.
    pub repo: String,
    /// Pinned commit revision of `repo`.
    pub revision: String,
    pub url: String,
    /// Pinned SHA-256 (lowercase hex) when known.
    #[serde(default)]
    pub sha256: Option<String>,
    /// Pinned ETag (HF LFS sha256 or strong ETag) when no sha256 is pinned.
    #[serde(default)]
    pub etag: Option<String>,
    pub size_bytes: u64,
    pub quant: String,
    pub languages: Vec<String>,
    pub language_note: String,
    pub streaming: bool,
    pub punctuation: bool,
    pub itn: bool,
    pub speed_note: String,
    pub licence: String,
    pub licence_url: String,
    pub attribution: String,
    pub recommended: bool,
    pub recommended_for: String,
    pub notes: String,
    pub verified: bool,
    pub verified_at: String,
}

#[derive(Debug, Deserialize)]
struct CatalogFile {
    schema: String,
    generated: String,
    #[serde(default)]
    notes: Option<String>,
    models: Vec<ModelEntry>,
}

/// Parsed, validated catalog.
#[derive(Debug, Clone)]
pub struct ModelCatalog {
    pub generated: String,
    pub notes: Option<String>,
    models: Vec<ModelEntry>,
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Validate a catalog URL: `https://<host>…` with a host and no userinfo, or — for local
/// test fixtures only — `http://` with an authority that is *exactly* `127.0.0.1`,
/// `localhost` or `[::1]` (optionally followed by `:port` and a path). Prefix lookalikes
/// such as `http://localhost.evil.com/` or `http://127.0.0.1@evil.com/` are refused.
pub fn validate_model_url(url: &str) -> Result<(), SpeechError> {
    if url.is_empty()
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(SpeechError::Config(format!(
            "model URL is empty or contains whitespace/control characters: {url:?}"
        )));
    }
    if let Some(rest) = url.strip_prefix("https://") {
        let authority = rest.split('/').next().unwrap_or("");
        if authority.is_empty() || authority.contains('@') || authority.starts_with(':') {
            return Err(SpeechError::Config(format!(
                "model URL must be https:// with a host and no userinfo (got {url:?})"
            )));
        }
        return Ok(());
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return Err(SpeechError::Config(format!(
            "model URL must be https:// (got {url:?})"
        )));
    };
    let after_host = if let Some(r) = rest.strip_prefix("[::1]") {
        r
    } else if let Some(r) = rest.strip_prefix("127.0.0.1") {
        r
    } else if let Some(r) = rest.strip_prefix("localhost") {
        r
    } else {
        return Err(SpeechError::Config(format!(
            "plain http model URLs are allowed only for the exact loopback hosts 127.0.0.1, localhost or [::1] (got {url:?})"
        )));
    };
    let ok = if after_host.is_empty() || after_host.starts_with('/') {
        true
    } else if let Some(port_rest) = after_host.strip_prefix(':') {
        let end = port_rest.find('/').unwrap_or(port_rest.len());
        let port = &port_rest[..end];
        port.parse::<u16>().map(|p| p > 0).unwrap_or(false)
    } else {
        false
    };
    if ok {
        Ok(())
    } else {
        Err(SpeechError::Config(format!(
            "plain http model URLs are allowed only for the exact loopback hosts 127.0.0.1, localhost or [::1] with an optional port (got {url:?})"
        )))
    }
}

impl ModelEntry {
    /// Validate one entry's download-relevant fields.
    pub fn validate(&self) -> Result<(), SpeechError> {
        if self.id.is_empty()
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return Err(SpeechError::Config(format!(
                "invalid model id {:?} (letters, digits, - _ . only)",
                self.id
            )));
        }
        validate_filename(&self.filename)?;
        validate_model_url(&self.url).map_err(|e| {
            SpeechError::Config(format!("model {:?}: {}", self.id, e.reason()))
        })?;
        if self.size_bytes == 0 {
            return Err(SpeechError::Config(format!(
                "model {:?} size_bytes must be greater than zero",
                self.id
            )));
        }
        match self.sha256.as_deref() {
            Some(hash) if !is_sha256_hex(hash) || hash.chars().any(|c| c.is_ascii_uppercase()) => {
                return Err(SpeechError::Config(format!(
                    "model {:?} sha256 must be 64 lowercase hex characters",
                    self.id
                )));
            }
            None => {
                if self.etag.as_deref().map(|e| e.trim().is_empty()).unwrap_or(true) {
                    return Err(SpeechError::Config(format!(
                        "model {:?} pins neither sha256 nor etag; refusing an unverifiable download",
                        self.id
                    )));
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl ModelCatalog {
    /// Load and validate the embedded catalog.
    pub fn load() -> Result<Self, SpeechError> {
        Self::from_json(EMBEDDED_CATALOG)
    }

    /// Parse and validate a catalog JSON document.
    pub fn from_json(json: &str) -> Result<Self, SpeechError> {
        let file: CatalogFile = serde_json::from_str(json)
            .map_err(|e| SpeechError::Config(format!("model catalog JSON is invalid: {e}")))?;
        if file.schema != CATALOG_SCHEMA {
            return Err(SpeechError::Config(format!(
                "unsupported model catalog schema {:?} (expected {CATALOG_SCHEMA:?})",
                file.schema
            )));
        }
        let catalog = ModelCatalog {
            generated: file.generated,
            notes: file.notes,
            models: file.models,
        };
        catalog.validate()?;
        Ok(catalog)
    }

    /// Validate all entries: unique ids, safe filenames, pinned verification data.
    pub fn validate(&self) -> Result<(), SpeechError> {
        let mut seen: HashSet<&str> = HashSet::new();
        for entry in &self.models {
            entry.validate()?;
            if !seen.insert(entry.id.as_str()) {
                return Err(SpeechError::Config(format!(
                    "duplicate model id {:?} in catalog",
                    entry.id
                )));
            }
        }
        Ok(())
    }

    pub fn entries(&self) -> &[ModelEntry] {
        &self.models
    }

    pub fn get(&self, id: &str) -> Option<&ModelEntry> {
        self.models.iter().find(|m| m.id == id)
    }

    pub fn len(&self) -> usize {
        self.models.len()
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }
}
