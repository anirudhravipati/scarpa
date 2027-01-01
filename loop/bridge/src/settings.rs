//! `scarpa.settings/1` loading (same file/fields as the UI Preferences surface).
//!
//! Settings are non-secret preferences only. Missing or corrupt settings fall back to
//! defaults and produce a typed warning in the bridge error list (never a crash). No API key
//! or secret is read from settings; provider keys come from the environment only.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SETTINGS_SCHEMA: &str = "scarpa.settings/1";
pub const MAX_SETTINGS_FILE_BYTES: usize = 64 * 1024;
pub const MAX_VOCABULARY_NOTE_CHARS: usize = 8_192;
pub const MAX_SETTING_FIELD_CHARS: usize = 1_024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechSettings {
    pub model_id: String,
    pub language: String,
    pub cleanup_style: String,
    pub vocabulary_note: String,
}

impl Default for SpeechSettings {
    fn default() -> Self {
        Self {
            model_id: String::new(),
            language: "auto".to_string(),
            cleanup_style: "polished".to_string(),
            vocabulary_note: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSettings {
    pub enabled: bool,
    pub engine: String,
    pub voice_id: String,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            engine: String::new(),
            voice_id: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Settings {
    pub speech: SpeechSettings,
    pub voice: VoiceSettings,
    pub models_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsStatus {
    Loaded,
    Missing,
    Corrupt(String),
}

impl SettingsStatus {
    /// Typed warning message for the bridge error list, when not cleanly loaded.
    pub fn warning(&self) -> Option<String> {
        match self {
            SettingsStatus::Loaded => None,
            SettingsStatus::Missing => Some(
                "settings file not found; using defaults (speech default model unset, voice disabled)"
                    .to_string(),
            ),
            SettingsStatus::Corrupt(reason) => {
                Some(format!("settings file is corrupt; using defaults: {reason}"))
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct SettingsLoad {
    pub settings: Settings,
    pub status: SettingsStatus,
    pub path: PathBuf,
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Resolve the settings path: explicit `--settings`, `SCARPA_SETTINGS_PATH`, then
/// `%APPDATA%\\Scarpa\\settings.json` (falling back to USERPROFILE, then `.scarpa-settings.json`).
pub fn resolve_settings_path(explicit: Option<&Path>) -> PathBuf {
    if let Some(p) = explicit {
        return p.to_path_buf();
    }
    if let Some(p) = non_empty_env("SCARPA_SETTINGS_PATH") {
        return PathBuf::from(p);
    }
    if let Some(appdata) = non_empty_env("APPDATA") {
        return PathBuf::from(appdata).join("Scarpa").join("settings.json");
    }
    if let Some(profile) = non_empty_env("USERPROFILE") {
        return PathBuf::from(profile)
            .join("AppData")
            .join("Roaming")
            .join("Scarpa")
            .join("settings.json");
    }
    PathBuf::from(".scarpa-settings.json")
}

/// Resolve the models directory: explicit `--models-dir`, settings `models_dir`,
/// `SCARPA_MODEL_DIR`, then the speech crate default (`%LOCALAPPDATA%\\Scarpa\\models`).
pub fn resolve_models_dir(explicit: Option<&Path>, settings: &Settings) -> PathBuf {
    if let Some(p) = explicit {
        return p.to_path_buf();
    }
    if let Some(d) = settings
        .models_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return PathBuf::from(d);
    }
    if let Some(d) = non_empty_env("SCARPA_MODEL_DIR") {
        return PathBuf::from(d);
    }
    scarpa_speech::default_models_dir()
}

fn capped_string(value: &serde_json::Value, field: &str, max_chars: usize) -> Result<String, String> {
    let s = value
        .as_str()
        .ok_or_else(|| format!("{field} must be a string"))?;
    let n = s.chars().count();
    if n > max_chars {
        return Err(format!(
            "{field} is too long ({n} characters; limit {max_chars})"
        ));
    }
    Ok(s.to_string())
}

/// Parse `scarpa.settings/1` JSON strictly for the fields the bridge uses. Unknown top-level
/// keys (e.g. `theme`) are tolerated like the UI Preferences reader.
pub fn parse_settings(text: &str) -> Result<Settings, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.len() > MAX_SETTINGS_FILE_BYTES {
        return Err(format!(
            "settings file is too large ({} bytes; limit {MAX_SETTINGS_FILE_BYTES} bytes)",
            text.len()
        ));
    }
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("settings JSON parse failed: {e}"))?;
    let obj = v
        .as_object()
        .ok_or_else(|| "settings JSON must be an object".to_string())?;
    let schema = obj
        .get("schema")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "settings is missing string field 'schema'".to_string())?;
    if schema != SETTINGS_SCHEMA {
        return Err(format!(
            "unsupported settings schema '{schema}' (expected '{SETTINGS_SCHEMA}')"
        ));
    }
    let mut settings = Settings::default();
    if let Some(speech) = obj.get("speech") {
        let s = speech
            .as_object()
            .ok_or_else(|| "settings field 'speech' must be an object".to_string())?;
        if let Some(v) = s.get("model_id") {
            settings.speech.model_id = capped_string(v, "speech.model_id", MAX_SETTING_FIELD_CHARS)?
                .trim()
                .to_string();
        }
        if let Some(v) = s.get("language") {
            let raw = v
                .as_str()
                .ok_or_else(|| "speech.language must be a string".to_string())?;
            match raw.trim().to_ascii_lowercase().as_str() {
                "auto" => settings.speech.language = "auto".to_string(),
                "en" | "english" => settings.speech.language = "en".to_string(),
                "zh" | "chinese" => settings.speech.language = "zh".to_string(),
                _ => {
                    return Err(format!(
                        "speech.language has unknown value '{raw}' (expected auto, en or zh)"
                    ))
                }
            }
        }
        if let Some(v) = s.get("cleanup_style") {
            let raw = v
                .as_str()
                .ok_or_else(|| "speech.cleanup_style must be a string".to_string())?;
            match raw.trim().to_ascii_lowercase().as_str() {
                "polished" | "casual" | "notes" | "verbatim" => {
                    settings.speech.cleanup_style = raw.trim().to_ascii_lowercase();
                }
                _ => {
                    return Err(format!(
                        "speech.cleanup_style has unknown value '{raw}' (expected polished, casual, notes or verbatim)"
                    ))
                }
            }
        }
        if let Some(v) = s.get("vocabulary_note") {
            let note = v
                .as_str()
                .ok_or_else(|| "speech.vocabulary_note must be a string".to_string())?;
            if note.chars().count() > MAX_VOCABULARY_NOTE_CHARS {
                return Err(format!(
                    "speech.vocabulary_note is too long ({} characters; limit {MAX_VOCABULARY_NOTE_CHARS})",
                    note.chars().count()
                ));
            }
            settings.speech.vocabulary_note = note.to_string();
        } else if let Some(v) = s.get("vocabulary") {
            // Contract spelling alias: accept a string or an array of terms.
            let note = match v {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Array(items) => {
                    let mut terms = Vec::new();
                    for item in items {
                        let term = item.as_str().ok_or_else(|| {
                            "speech.vocabulary array items must be strings".to_string()
                        })?;
                        let t = term.trim();
                        if !t.is_empty() {
                            terms.push(t.to_string());
                        }
                    }
                    terms.join(", ")
                }
                _ => {
                    return Err(
                        "speech.vocabulary must be a string or an array of strings".to_string()
                    )
                }
            };
            if note.chars().count() > MAX_VOCABULARY_NOTE_CHARS {
                return Err(format!(
                    "speech.vocabulary is too long ({} characters; limit {MAX_VOCABULARY_NOTE_CHARS})",
                    note.chars().count()
                ));
            }
            settings.speech.vocabulary_note = note;
        }
    }
    if let Some(voice) = obj.get("voice") {
        let s = voice
            .as_object()
            .ok_or_else(|| "settings field 'voice' must be an object".to_string())?;
        if let Some(v) = s.get("enabled") {
            settings.voice.enabled = v
                .as_bool()
                .ok_or_else(|| "voice.enabled must be a boolean".to_string())?;
        }
        if let Some(v) = s.get("engine") {
            settings.voice.engine = capped_string(v, "voice.engine", MAX_SETTING_FIELD_CHARS)?;
        }
        if let Some(v) = s.get("voice_id") {
            settings.voice.voice_id = capped_string(v, "voice.voice_id", MAX_SETTING_FIELD_CHARS)?;
        }
    }
    if let Some(v) = obj.get("models_dir") {
        match v {
            serde_json::Value::Null => settings.models_dir = None,
            serde_json::Value::String(s) => {
                let n = s.chars().count();
                if n > MAX_SETTING_FIELD_CHARS {
                    return Err(format!(
                        "settings field 'models_dir' is too long ({n} characters; limit {MAX_SETTING_FIELD_CHARS})"
                    ));
                }
                let t = s.trim();
                settings.models_dir = if t.is_empty() {
                    None
                } else {
                    Some(t.to_string())
                };
            }
            _ => return Err("settings field 'models_dir' must be a string or null".to_string()),
        }
    }
    Ok(settings)
}

/// Load settings from `path`; a missing file is `Missing`, unreadable/corrupt is `Corrupt`;
/// both return defaults so the caller can keep running with a typed warning.
pub fn load_settings(path: &Path) -> SettingsLoad {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > MAX_SETTINGS_FILE_BYTES as u64 {
            return SettingsLoad {
                settings: Settings::default(),
                status: SettingsStatus::Corrupt(format!(
                    "settings file is too large ({} bytes; limit {MAX_SETTINGS_FILE_BYTES} bytes)",
                    meta.len()
                )),
                path: path.to_path_buf(),
            };
        }
    }
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => SettingsLoad {
            settings: Settings::default(),
            status: SettingsStatus::Missing,
            path: path.to_path_buf(),
        },
        Err(e) => SettingsLoad {
            settings: Settings::default(),
            status: SettingsStatus::Corrupt(format!("cannot read settings file: {e}")),
            path: path.to_path_buf(),
        },
        Ok(text) => match parse_settings(&text) {
            Ok(settings) => SettingsLoad {
                settings,
                status: SettingsStatus::Loaded,
                path: path.to_path_buf(),
            },
            Err(e) => SettingsLoad {
                settings: Settings::default(),
                status: SettingsStatus::Corrupt(e),
                path: path.to_path_buf(),
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prefs_settings_and_vocabulary_alias() {
        let s = parse_settings(
            r#"{
                "schema": "scarpa.settings/1",
                "theme": "light",
                "speech": {"model_id": "parakeet-tdt-0.6b-v3", "language": "en",
                           "cleanup_style": "notes", "vocabulary_note": "soffit, mullion"},
                "voice": {"enabled": true, "engine": "sapi", "voice_id": "Zira"},
                "models_dir": "D:/models"
            }"#,
        )
        .unwrap();
        assert_eq!(s.speech.model_id, "parakeet-tdt-0.6b-v3");
        assert_eq!(s.speech.language, "en");
        assert_eq!(s.speech.cleanup_style, "notes");
        assert_eq!(s.speech.vocabulary_note, "soffit, mullion");
        assert!(s.voice.enabled);
        assert_eq!(s.models_dir.as_deref(), Some("D:/models"));
        let alias = parse_settings(
            r#"{"schema":"scarpa.settings/1","speech":{"vocabulary":["girih","archivolt"]}}"#,
        )
        .unwrap();
        assert_eq!(alias.speech.vocabulary_note, "girih, archivolt");
        assert_eq!(alias.voice.enabled, false);
    }

    #[test]
    fn corrupt_or_wrong_schema_falls_back_with_warning() {
        let dir = std::env::temp_dir().join(format!(
            "scarpa-bridge-settings-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = load_settings(&dir.join("nope.json"));
        assert_eq!(missing.status, SettingsStatus::Missing);
        assert!(missing.status.warning().is_some());
        assert_eq!(missing.settings, Settings::default());
        let corrupt = dir.join("bad.json");
        std::fs::write(&corrupt, "{not json").unwrap();
        let loaded = load_settings(&corrupt);
        assert!(matches!(loaded.status, SettingsStatus::Corrupt(_)));
        assert!(loaded.status.warning().unwrap().contains("corrupt"));
        assert_eq!(loaded.settings, Settings::default());
        let wrong = dir.join("wrong.json");
        std::fs::write(&wrong, r#"{"schema":"scarpa.settings/9"}"#).unwrap();
        assert!(matches!(load_settings(&wrong).status, SettingsStatus::Corrupt(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
