//! Preferences settings persistence (`scarpa.settings/1`) and the `scarpa-speech` CLI
//! integration used by the Preferences surface.
//!
//! The shell only stores non-secret preferences: theme, speech model/language/cleanup/vocabulary
//! note, voice engine/voice/enabled, and an optional models directory. No API keys live here.
//! Settings writes reuse the shell's atomic helper. Speech models are never bundled or downloaded
//! silently; when `scarpa-speech` is absent every operation returns a typed message instead of a
//! fake success.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use serde_json::{Value, json};

use crate::shell::atomic_write_bytes;
use crate::theme::ThemeMode;

pub const SETTINGS_SCHEMA: &str = "scarpa.settings/1";
/// Hard caps so a corrupt/hostile settings file or vocabulary note can never grow without bound.
pub const MAX_SETTINGS_FILE_BYTES: usize = 64 * 1024;
pub const MAX_VOCABULARY_NOTE_CHARS: usize = 8_192;
pub const MAX_SETTING_FIELD_CHARS: usize = 1_024;
pub const MAX_RECENT_PLANS: usize = 8;
pub const MAX_RECENT_PATH_CHARS: usize = 1_024;

fn recent_path_problem(s: &str) -> Option<String> {
    if s.trim().is_empty() {
        return Some("empty path".to_string());
    }
    let n = s.chars().count();
    if n > MAX_RECENT_PATH_CHARS {
        return Some(format!("path is too long ({n} characters; limit {MAX_RECENT_PATH_CHARS})"));
    }
    if s.chars().any(|c| c == '\0' || c.is_control()) {
        return Some("path contains control characters".to_string());
    }
    None
}

/// Add/move `path` to the front of the recent list (exact-string dedupe, max 8). Returns true
/// when the list changed so the caller can persist atomically.
pub fn record_recent_plan(settings: &mut Settings, path: &str) -> bool {
    if recent_path_problem(path).is_some() {
        return false;
    }
    let before = settings.recent_plans.clone();
    settings.recent_plans.retain(|p| p != path);
    settings.recent_plans.insert(0, path.to_string());
    settings.recent_plans.truncate(MAX_RECENT_PLANS);
    settings.recent_plans != before
}

/// Why a vocabulary note cannot be saved/loaded (too long), or `None` when acceptable.
pub fn vocabulary_note_problem(note: &str) -> Option<String> {
    let n = note.chars().count();
    if n > MAX_VOCABULARY_NOTE_CHARS {
        Some(format!(
            "vocabulary note is too long ({n} characters; limit {MAX_VOCABULARY_NOTE_CHARS}) — shorten it and try again"
        ))
    } else {
        None
    }
}

fn settings_too_large(len: usize) -> String {
    format!(
        "settings file is too large ({len} bytes; limit {MAX_SETTINGS_FILE_BYTES} bytes)"
    )
}

fn capped_string(value: &Value, field: &str, max_chars: usize) -> Result<String, String> {
    let s = value
        .as_str()
        .ok_or_else(|| format!("{field} must be a string"))?;
    let n = s.chars().count();
    if n > max_chars {
        return Err(format!("{field} is too long ({n} characters; limit {max_chars})"));
    }
    Ok(s.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeechLanguage {
    Auto,
    En,
    Zh,
}

impl SpeechLanguage {
    pub const ALL: [SpeechLanguage; 3] = [SpeechLanguage::Auto, SpeechLanguage::En, SpeechLanguage::Zh];

    pub fn id(self) -> &'static str {
        match self {
            SpeechLanguage::Auto => "auto",
            SpeechLanguage::En => "en",
            SpeechLanguage::Zh => "zh",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SpeechLanguage::Auto => "Auto",
            SpeechLanguage::En => "English",
            SpeechLanguage::Zh => "Chinese",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(SpeechLanguage::Auto),
            "en" | "english" => Some(SpeechLanguage::En),
            "zh" | "chinese" => Some(SpeechLanguage::Zh),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupStyle {
    Polished,
    Casual,
    Notes,
    Verbatim,
}

impl CleanupStyle {
    pub const ALL: [CleanupStyle; 4] = [CleanupStyle::Polished, CleanupStyle::Casual, CleanupStyle::Notes, CleanupStyle::Verbatim];

    pub fn id(self) -> &'static str {
        match self {
            CleanupStyle::Polished => "polished",
            CleanupStyle::Casual => "casual",
            CleanupStyle::Notes => "notes",
            CleanupStyle::Verbatim => "verbatim",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CleanupStyle::Polished => "Polished",
            CleanupStyle::Casual => "Casual",
            CleanupStyle::Notes => "Notes",
            CleanupStyle::Verbatim => "Verbatim",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            CleanupStyle::Polished => "Trim hesitation sounds, repair spacing/capitalisation and close sentences; never adds or reorders words.",
            CleanupStyle::Casual => "Light punctuation and casing only; keeps the spoken wording relaxed.",
            CleanupStyle::Notes => "Spoken list commands (new line, bullet point, next bullet) become breaks and lists.",
            CleanupStyle::Verbatim => "Recognizer words only — no cleanup rules applied.",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "polished" => Some(CleanupStyle::Polished),
            "casual" => Some(CleanupStyle::Casual),
            "notes" => Some(CleanupStyle::Notes),
            "verbatim" => Some(CleanupStyle::Verbatim),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpeechSettings {
    pub model_id: String,
    pub language: SpeechLanguage,
    pub cleanup_style: CleanupStyle,
    pub vocabulary_note: String,
}

impl Default for SpeechSettings {
    fn default() -> Self {
        Self {
            model_id: String::new(),
            language: SpeechLanguage::Auto,
            cleanup_style: CleanupStyle::Polished,
            vocabulary_note: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VoiceSettings {
    pub enabled: bool,
    pub engine: String,
    pub voice_id: String,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self { enabled: false, engine: String::new(), voice_id: String::new() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: ThemeMode,
    pub speech: SpeechSettings,
    pub voice: VoiceSettings,
    pub models_dir: Option<String>,
    /// Most-recently opened/saved plan paths, newest first (max 8; exact-string dedupe).
    pub recent_plans: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            speech: SpeechSettings::default(),
            voice: VoiceSettings::default(),
            models_dir: None,
            recent_plans: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingsLoadStatus {
    Loaded,
    Missing,
    Corrupt(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsLoad {
    pub settings: Settings,
    pub status: SettingsLoadStatus,
    /// Non-fatal settings issues (e.g. ignored invalid recent_plans entries) for typed Inbox rows.
    pub warnings: Vec<String>,
}

/// Pure settings-path resolution (platform-specific; env overrides stay authoritative).
pub fn resolve_settings_path(env: impl Fn(&str) -> Option<String>) -> PathBuf {
    crate::platform::current_settings_path(env)
}

pub fn default_settings_path() -> PathBuf {
    resolve_settings_path(|k| std::env::var(k).ok())
}

/// Models directory: explicit settings `models_dir`, then `SCARPA_MODEL_DIR`, then platform
/// default (Windows `%LOCALAPPDATA%\Scarpa\models`, macOS Application Support, Linux XDG data).
pub fn resolve_models_dir(settings_dir: Option<&str>, env: impl Fn(&str) -> Option<String>) -> PathBuf {
    crate::platform::current_models_dir(settings_dir, env)
}

pub fn effective_models_dir(settings_dir: Option<&str>) -> PathBuf {
    resolve_models_dir(settings_dir, |k| std::env::var(k).ok())
}

pub fn load_settings(path: &Path) -> SettingsLoad {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > MAX_SETTINGS_FILE_BYTES as u64 {
            return SettingsLoad {
                settings: Settings::default(),
                status: SettingsLoadStatus::Corrupt(settings_too_large(meta.len() as usize)),
                warnings: Vec::new(),
            };
        }
    }
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            SettingsLoad { settings: Settings::default(), status: SettingsLoadStatus::Missing, warnings: Vec::new() }
        }
        Err(e) => SettingsLoad {
            settings: Settings::default(),
            status: SettingsLoadStatus::Corrupt(format!("cannot read settings file: {e}")),
            warnings: Vec::new(),
        },
        Ok(text) => {
            if text.len() > MAX_SETTINGS_FILE_BYTES {
                return SettingsLoad {
                    settings: Settings::default(),
                    status: SettingsLoadStatus::Corrupt(settings_too_large(text.len())),
                    warnings: Vec::new(),
                };
            }
            match parse_settings_with_warnings(&text) {
                Ok((settings, warnings)) => SettingsLoad { settings, status: SettingsLoadStatus::Loaded, warnings },
                Err(e) => SettingsLoad { settings: Settings::default(), status: SettingsLoadStatus::Corrupt(e), warnings: Vec::new() },
            }
        }
    }
}

pub fn parse_settings(text: &str) -> Result<Settings, String> {
    parse_settings_with_warnings(text).map(|(s, _)| s)
}

pub fn parse_settings_with_warnings(text: &str) -> Result<(Settings, Vec<String>), String> {
    let mut warnings: Vec<String> = Vec::new();
    // Tolerate a UTF-8 BOM written by Windows editors/PowerShell; schema/fields still validate.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.len() > MAX_SETTINGS_FILE_BYTES {
        return Err(settings_too_large(text.len()));
    }
    let v: Value = serde_json::from_str(text).map_err(|e| format!("settings JSON parse failed: {e}"))?;
    let obj = v.as_object().ok_or_else(|| "settings JSON must be an object".to_string())?;
    let schema = obj
        .get("schema")
        .and_then(Value::as_str)
        .ok_or_else(|| "settings is missing string field 'schema'".to_string())?;
    if schema != SETTINGS_SCHEMA {
        return Err(format!("unsupported settings schema '{schema}' (expected '{SETTINGS_SCHEMA}')"));
    }
    let mut settings = Settings::default();
    if let Some(theme) = obj.get("theme") {
        let t = theme.as_str().ok_or_else(|| "settings field 'theme' must be a string".to_string())?;
        settings.theme = ThemeMode::parse(t).ok_or_else(|| format!("settings field 'theme' has unknown value '{t}' (expected dark or light)"))?;
    }
    if let Some(speech) = obj.get("speech") {
        let s = speech.as_object().ok_or_else(|| "settings field 'speech' must be an object".to_string())?;
        if let Some(v) = s.get("model_id") {
            settings.speech.model_id = capped_string(v, "speech.model_id", MAX_SETTING_FIELD_CHARS)?.trim().to_string();
        }
        if let Some(v) = s.get("language") {
            let raw = v.as_str().ok_or_else(|| "speech.language must be a string".to_string())?;
            settings.speech.language = SpeechLanguage::parse(raw)
                .ok_or_else(|| format!("speech.language has unknown value '{raw}' (expected auto, en or zh)"))?;
        }
        if let Some(v) = s.get("cleanup_style") {
            let raw = v.as_str().ok_or_else(|| "speech.cleanup_style must be a string".to_string())?;
            settings.speech.cleanup_style = CleanupStyle::parse(raw)
                .ok_or_else(|| format!("speech.cleanup_style has unknown value '{raw}' (expected polished, casual, notes or verbatim)"))?;
        }
        if let Some(v) = s.get("vocabulary_note") {
            let note = v.as_str().ok_or_else(|| "speech.vocabulary_note must be a string".to_string())?;
            if let Some(problem) = vocabulary_note_problem(note) {
                return Err(format!("speech.{problem}"));
            }
            settings.speech.vocabulary_note = note.to_string();
        }
    }
    if let Some(voice) = obj.get("voice") {
        let s = voice.as_object().ok_or_else(|| "settings field 'voice' must be an object".to_string())?;
        if let Some(v) = s.get("enabled") {
            settings.voice.enabled = v.as_bool().ok_or_else(|| "voice.enabled must be a boolean".to_string())?;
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
            Value::Null => settings.models_dir = None,
            Value::String(s) => {
                let n = s.chars().count();
                if n > MAX_SETTING_FIELD_CHARS {
                    return Err(format!(
                        "settings field 'models_dir' is too long ({n} characters; limit {MAX_SETTING_FIELD_CHARS})"
                    ));
                }
                let t = s.trim();
                settings.models_dir = if t.is_empty() { None } else { Some(t.to_string()) };
            }
            _ => return Err("settings field 'models_dir' must be a string or null".to_string()),
        }
    }
    if let Some(v) = obj.get("recent_plans") {
        match v {
            Value::Array(arr) => {
                let mut recent: Vec<String> = Vec::new();
                for (i, item) in arr.iter().enumerate() {
                    let Some(s) = item.as_str() else {
                        warnings.push(format!(
                            "recent_plans entry #{} is not a string — ignored",
                            i + 1
                        ));
                        continue;
                    };
                    if let Some(problem) = recent_path_problem(s) {
                        warnings.push(format!(
                            "recent_plans entry #{} ignored ({problem})",
                            i + 1
                        ));
                        continue;
                    }
                    if recent.iter().any(|p| p == s) {
                        continue;
                    }
                    if recent.len() >= MAX_RECENT_PLANS {
                        warnings.push(format!(
                            "recent_plans entry #{} ignored (stored limit is {MAX_RECENT_PLANS} entries)",
                            i + 1
                        ));
                        continue;
                    }
                    recent.push(s.to_string());
                }
                settings.recent_plans = recent;
            }
            _ => warnings.push("settings field 'recent_plans' is not an array — ignored".to_string()),
        }
    }
    Ok((settings, warnings))
}

pub fn settings_to_json(settings: &Settings) -> String {
    let mut root = serde_json::Map::new();
    root.insert("schema".into(), json!(SETTINGS_SCHEMA));
    root.insert("theme".into(), json!(match settings.theme { ThemeMode::Dark => "dark", ThemeMode::Light => "light" }));
    root.insert(
        "speech".into(),
        json!({
            "model_id": settings.speech.model_id,
            "language": settings.speech.language.id(),
            "cleanup_style": settings.speech.cleanup_style.id(),
            "vocabulary_note": settings.speech.vocabulary_note,
        }),
    );
    root.insert(
        "voice".into(),
        json!({
            "enabled": settings.voice.enabled,
            "engine": settings.voice.engine,
            "voice_id": settings.voice.voice_id,
        }),
    );
    if let Some(dir) = settings.models_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        root.insert("models_dir".into(), json!(dir));
    }
    if !settings.recent_plans.is_empty() {
        root.insert("recent_plans".into(), json!(settings.recent_plans));
    }
    let mut text = serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_else(|_| "{}".to_string());
    text.push('\n');
    text
}

/// Save settings atomically (reusing the shell's temp-sibling + fsync + atomic replace helper).
/// Parent directories are created as needed; no API keys are ever written.
pub fn save_settings(path: &Path, settings: &Settings) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("settings path is empty".into());
    }
    if let Some(problem) = vocabulary_note_problem(&settings.speech.vocabulary_note) {
        return Err(format!("cannot save settings: {problem}"));
    }
    for p in &settings.recent_plans {
        if let Some(problem) = recent_path_problem(p) {
            return Err(format!("cannot save settings: invalid recent_plans entry ({problem})"));
        }
    }
    if settings.recent_plans.len() > MAX_RECENT_PLANS {
        return Err(format!("cannot save settings: recent_plans exceeds {MAX_RECENT_PLANS} entries"));
    }
    let text = settings_to_json(settings);
    if text.len() > MAX_SETTINGS_FILE_BYTES {
        return Err(format!("cannot save settings: {}", settings_too_large(text.len())));
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("cannot create settings folder {}: {e}", parent.display()))?;
    }
    atomic_write_bytes(path, text.as_bytes()).map_err(|e| format!("cannot save settings {}: {e}", path.display()))
}

// ------------------------------------------------------------ speech CLI ----

#[derive(Clone, Debug, PartialEq)]
pub struct SpeechModel {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub languages: Vec<String>,
    pub size_bytes: u64,
    pub streaming: bool,
    pub punctuation: bool,
    pub licence: String,
    pub attribution: Option<String>,
    pub licence_url: Option<String>,
    pub installed: bool,
    /// Real CLI `file_present`: the installed file exists and its byte length equals the recorded
    /// manifest size (so `false` covers both a missing file and a size mismatch). Contract shapes
    /// that omit it default to `installed`.
    pub file_present: bool,
    pub active: bool,
    pub path: Option<String>,
    pub url: Option<String>,
    pub speed_note: Option<String>,
    pub recommended: bool,
}

impl SpeechModel {
    /// Installed in the manifest and present on disk with the recorded size — the only state
    /// that can be selected as active, set active or used for recognition.
    pub fn is_usable(&self) -> bool {
        self.installed && self.file_present
    }

    /// Manifest entry exists but the file is missing or size-mismatched (`file_present:false`).
    pub fn file_unavailable(&self) -> bool {
        self.installed && !self.file_present
    }
}

/// One entry of `models status --json` `installed[]`.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusInstalledModel {
    pub id: String,
    /// File exists with `size_bytes` (the manifest-recorded size); false on missing or size mismatch.
    pub file_present: bool,
    /// Manifest-recorded size in bytes (not necessarily the catalog size).
    pub size_bytes: Option<u64>,
    pub path: Option<String>,
    pub active: bool,
    pub in_catalog: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpeechStatusInfo {
    pub models_dir: Option<String>,
    pub installed_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub active_model: Option<String>,
    /// True when status JSON carried an `active`/`active_model` key (even null/empty = none).
    pub active_reported: bool,
    /// True when status JSON carried an `installed` array (the real CLI always does, even empty).
    pub installed_reported: bool,
    pub active_path: Option<String>,
    /// Real CLI `active_problem` when the manifest active id resolves to a missing/size-mismatched
    /// file or is not installed; status still exits 0 so the UI can report it honestly.
    pub active_problem: Option<String>,
    pub installed_models: Vec<StatusInstalledModel>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StorageSummary {
    pub installed_bytes: u64,
    pub total_bytes: u64,
    pub installed_count: usize,
    pub total_count: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VoiceInfo {
    pub summary: String,
    pub engine: Option<String>,
    pub voices: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SpeechExeStatus {
    Found(PathBuf),
    Missing(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: u64,
    pub done: bool,
    pub error: Option<String>,
    pub status: String,
}

impl DownloadProgress {
    pub fn fraction(&self) -> f32 {
        if self.done && self.total == 0 {
            return 1.0;
        }
        if self.total > 0 {
            ((self.downloaded as f64 / self.total as f64).clamp(0.0, 1.0)) as f32
        } else {
            0.0
        }
    }
}

pub enum DownloadMessage {
    Progress(DownloadProgress),
    Finished { success: bool, code: Option<i32>, stderr: String, cancelled: bool },
}

pub struct DownloadHandle {
    pub child: Arc<Mutex<Option<Child>>>,
    pub cancel: Arc<AtomicBool>,
    pub events: mpsc::Receiver<DownloadMessage>,
}

fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Build a command for a real `scarpa-speech` binary or a mock script used by tests
/// (Windows `.cmd`/`.bat` via `cmd.exe /C`; Unix executable scripts via their shebang).
fn speech_command(exe: &Path) -> Command {
    #[cfg(windows)]
    {
        let ext = exe.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext == "cmd" || ext == "bat" {
            let mut c = Command::new("cmd.exe");
            c.arg("/C").arg(exe);
            no_window(&mut c);
            return c;
        }
    }
    let mut c = Command::new(exe);
    no_window(&mut c);
    c
}

fn with_models_dir(cmd: &mut Command, models_dir: &Path) {
    cmd.env("SCARPA_MODEL_DIR", models_dir);
}

fn strip_speech_error(raw: &str) -> String {
    for line in raw.lines().rev() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if let Some((_, tail)) = l.split_once(": ") {
            if l.starts_with("scarpa-speech for ") || l.starts_with("scarpa-speech") {
                return tail.trim().to_string();
            }
        }
        if let Some(rest) = l.strip_prefix("scarpa-speech: ") {
            return rest.trim().to_string();
        }
        return l.to_string();
    }
    "scarpa-speech command failed without an error message".into()
}

/// Locate `scarpa-speech`: `SCARPA_SPEECH_EXE`, then `CARGO_TARGET_DIR/release/scarpa-speech.exe`,
/// then `target/release/scarpa-speech.exe` / `build/scarpa-speech.exe` beside the working
/// directory/executable/manifest ancestors.
pub fn resolve_speech_exe(
    env: impl Fn(&str) -> Option<String>,
    exists: impl Fn(&Path) -> bool,
    roots: &[PathBuf],
) -> SpeechExeStatus {
    resolve_speech_exe_with_exe(env, exists, roots, None)
}

pub fn resolve_speech_exe_with_exe(
    env: impl Fn(&str) -> Option<String>,
    exists: impl Fn(&Path) -> bool,
    roots: &[PathBuf],
    exe_path: Option<&Path>,
) -> SpeechExeStatus {
    let platform = crate::platform::CURRENT;
    let exe_name = platform.exe_file_name("scarpa-speech");
    if let Some(explicit) = env("SCARPA_SPEECH_EXE") {
        let t = explicit.trim();
        if !t.is_empty() {
            let p = PathBuf::from(t);
            if exists(&p) {
                return SpeechExeStatus::Found(p);
            }
            return SpeechExeStatus::Missing(format!(
                "scarpa-speech not found at SCARPA_SPEECH_EXE='{t}' — build scarpa-speech or clear SCARPA_SPEECH_EXE"
            ));
        }
    }
    // Beside the executable (same directory; also macOS Contents/Resources) first.
    for cand in crate::platform::beside_exe_candidates(platform, "scarpa-speech", exe_path) {
        if exists(&cand) {
            return SpeechExeStatus::Found(cand);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(target) = env("CARGO_TARGET_DIR").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        let base = PathBuf::from(&target);
        candidates.push(base.join("release").join(&exe_name));
        candidates.push(base.join(&exe_name));
    }
    for root in roots {
        for anc in root.ancestors() {
            candidates.push(anc.join("target").join("release").join(&exe_name));
            candidates.push(anc.join("build").join(&exe_name));
        }
    }
    for cand in &candidates {
        if exists(cand) {
            return SpeechExeStatus::Found(cand.clone());
        }
    }
    let expected = candidates
        .first()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("target/release").join(&exe_name));
    SpeechExeStatus::Missing(format!(
        "scarpa-speech not built/found — expected {} (build loop/speech with: cargo build --release --manifest-path loop/speech/Cargo.toml, or set SCARPA_SPEECH_EXE)",
        expected.display()
    ))
}

pub fn locate_speech_exe() -> SpeechExeStatus {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    let exe_path = std::env::current_exe().ok();
    if let Some(exe) = &exe_path {
        roots.push(exe.clone());
    }
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    resolve_speech_exe_with_exe(|k| std::env::var(k).ok(), |p| p.is_file(), &roots, exe_path.as_deref())
}

pub fn run_speech_command(exe: &Path, models_dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = speech_command(exe);
    with_models_dir(&mut cmd, models_dir);
    cmd.args(args);
    cmd.stdin(Stdio::null());
    let out = cmd.output().map_err(|e| format!("cannot run scarpa-speech: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let msg = strip_speech_error(&stderr);
        return Err(format!("scarpa-speech {} failed: {msg}", args.join(" ")));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

pub fn list_models(exe: &Path, models_dir: &Path) -> Result<Vec<SpeechModel>, String> {
    let text = run_speech_command(exe, models_dir, &["models", "list", "--json"])?;
    parse_models_json(&text)
}

pub fn parse_models_json(text: &str) -> Result<Vec<SpeechModel>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("models list JSON parse failed: {e}"))?;
    let top_active = v.get("active").and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let arr = if let Some(a) = v.as_array() {
        a
    } else if let Some(a) = v.get("models").and_then(Value::as_array) {
        a
    } else {
        return Err("models list JSON must be an array or an object with a 'models' array".into());
    };
    let mut out = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        let obj = item.as_object().ok_or_else(|| format!("model entry #{i} is not an object"))?;
        let id = obj
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("model entry #{i} is missing a nonempty string 'id'"))?
            .to_string();
        let name = obj.get("name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&id).to_string();
        let engine = obj.get("engine").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let languages = match obj.get("languages") {
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            Some(Value::String(s)) => s.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect(),
            _ => Vec::new(),
        };
        let size_bytes = obj.get("size_bytes").and_then(Value::as_u64).unwrap_or(0);
        let streaming = obj.get("streaming").and_then(Value::as_bool).unwrap_or(false);
        let punctuation = obj
            .get("punctuation")
            .and_then(Value::as_bool)
            .or_else(|| obj.get("itn").and_then(Value::as_bool))
            .unwrap_or(false);
        let licence = obj.get("licence").and_then(Value::as_str).unwrap_or("not stated").trim().to_string();
        let attribution = obj.get("attribution").and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let licence_url = obj.get("licence_url").and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let installed = obj.get("installed").and_then(Value::as_bool).unwrap_or(false);
        // `file_present` is the CLI's "file exists with recorded size" flag (false on missing or
        // size mismatch). Older/contract arrays without the field treat an installed entry as
        // present; a non-installed entry stays unavailable regardless.
        let file_present = obj
            .get("file_present")
            .and_then(Value::as_bool)
            .unwrap_or(installed);
        let active = obj.get("active").and_then(Value::as_bool).unwrap_or(false)
            || top_active.as_deref() == Some(id.as_str());
        // The contract label is `path`; the real scarpa-speech CLI names it `installed_path`.
        let path = obj
            .get("path")
            .or_else(|| obj.get("installed_path"))
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let url = obj.get("url").and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let speed_note = obj.get("speed_note").and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let recommended = obj.get("recommended").and_then(Value::as_bool).unwrap_or(false);
        out.push(SpeechModel {
            id,
            name,
            engine,
            languages,
            size_bytes,
            streaming,
            punctuation,
            licence,
            attribution,
            licence_url,
            installed,
            file_present,
            active,
            path,
            url,
            speed_note,
            recommended,
        });
    }
    Ok(out)
}

pub fn parse_status_json(text: &str) -> Result<SpeechStatusInfo, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("models status JSON parse failed: {e}"))?;
    let obj = v.as_object().ok_or_else(|| "models status JSON must be an object".to_string())?;
    let active_reported = obj.contains_key("active_model") || obj.contains_key("active");
    let active_model = obj
        .get("active_model")
        .and_then(Value::as_str)
        .or_else(|| obj.get("active").and_then(Value::as_str))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let installed_reported = obj.get("installed").map(Value::is_array).unwrap_or(false);
    let mut installed_models = Vec::new();
    if let Some(arr) = obj.get("installed").and_then(Value::as_array) {
        for item in arr {
            let Some(o) = item.as_object() else { continue };
            let Some(id) = o
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            // An entry in `installed[]` implies a manifest entry; if `file_present` is omitted
            // (older shape) treat it as present rather than inventing a failure.
            let file_present = o.get("file_present").and_then(Value::as_bool).unwrap_or(true);
            installed_models.push(StatusInstalledModel {
                id: id.to_string(),
                file_present,
                size_bytes: o.get("size_bytes").and_then(Value::as_u64),
                path: o.get("path").and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
                active: o.get("active").and_then(Value::as_bool).unwrap_or(false),
                in_catalog: o.get("in_catalog").and_then(Value::as_bool).unwrap_or(true),
            });
        }
    }
    Ok(SpeechStatusInfo {
        models_dir: obj.get("models_dir").and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        installed_bytes: obj
            .get("installed_bytes")
            .and_then(Value::as_u64)
            .or_else(|| obj.get("disk_used_bytes").and_then(Value::as_u64)),
        total_bytes: obj.get("total_bytes").and_then(Value::as_u64),
        active_model,
        active_reported,
        installed_reported,
        active_path: obj.get("active_path").and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        active_problem: obj.get("active_problem").and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        installed_models,
    })
}

pub fn models_status(exe: &Path, models_dir: &Path) -> Result<SpeechStatusInfo, String> {
    let text = run_speech_command(exe, models_dir, &["models", "status", "--json"])?;
    parse_status_json(&text)
}

pub fn speech_info(exe: &Path, models_dir: &Path) -> Result<VoiceInfo, String> {
    let text = run_speech_command(exe, models_dir, &["info"])?;
    Ok(parse_voice_info(&text))
}

pub fn parse_voice_info(text: &str) -> VoiceInfo {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return VoiceInfo { summary: "scarpa-speech info returned no status".into(), engine: None, voices: Vec::new() };
    }
    if trimmed.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            let mut engine: Option<String> = None;
            let mut voices: Vec<String> = Vec::new();
            if let Some(o) = v.as_object() {
                // Real `scarpa-speech info --json` nests TTS under tts.windows.
                if let Some(win) = o.get("tts").and_then(|t| t.get("windows")).and_then(Value::as_object) {
                    if win.get("available").and_then(Value::as_bool) == Some(true) {
                        engine = Some("Windows SAPI / OneCore".into());
                        if let Some(arr) = win.get("voices").and_then(Value::as_array) {
                            for item in arr {
                                if let Some(m) = item.as_object() {
                                    let name = m.get("display_name").and_then(Value::as_str).unwrap_or("").trim();
                                    let lang = m.get("language").and_then(Value::as_str).unwrap_or("").trim();
                                    let is_default = m.get("is_default").and_then(Value::as_bool).unwrap_or(false);
                                    if !name.is_empty() {
                                        let mut label = if lang.is_empty() { name.to_string() } else { format!("{name} [{lang}]") };
                                        if is_default {
                                            label.push_str(" [default]");
                                        }
                                        voices.push(label);
                                    }
                                }
                            }
                        }
                    }
                }
                for key in ["engine", "tts_engine", "tts_provider", "provider"] {
                    if engine.is_some() {
                        break;
                    }
                    if let Some(s) = o.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                        engine = Some(s.to_string());
                        break;
                    }
                }
                for key in ["voices", "tts_voices"] {
                    if !voices.is_empty() {
                        break;
                    }
                    if let Some(arr) = o.get(key).and_then(Value::as_array) {
                        for item in arr {
                            if let Some(s) = item.as_str() {
                                voices.push(s.trim().to_string());
                            } else if let Some(m) = item.as_object() {
                                let name = m
                                    .get("display_name")
                                    .or_else(|| m.get("name"))
                                    .or_else(|| m.get("id"))
                                    .and_then(Value::as_str)
                                    .map(str::trim)
                                    .unwrap_or("");
                                let lang = m.get("language").and_then(Value::as_str).unwrap_or("").trim();
                                if !name.is_empty() {
                                    voices.push(if lang.is_empty() { name.to_string() } else { format!("{name} [{lang}]") });
                                }
                            }
                        }
                    }
                }
                if voices.is_empty() {
                    for key in ["voice", "default_voice", "voice_id"] {
                        if let Some(s) = o.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                            voices.push(s.to_string());
                            break;
                        }
                    }
                }
            }
            let compact = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
            let summary = truncate_chars(&compact, 280);
            return VoiceInfo { summary, engine, voices };
        }
    }
    // Plain-text `scarpa-speech info`: extract the TTS provider block and voice list.
    let mut engine: Option<String> = None;
    let mut voices: Vec<String> = Vec::new();
    let mut tts_lines: Vec<String> = Vec::new();
    let mut in_tts = false;
    for line in trimmed.lines() {
        let l = line.trim();
        if l.starts_with("tts providers:") {
            in_tts = true;
            tts_lines.push(l.to_string());
            continue;
        }
        if in_tts {
            if l.is_empty() || (!line.starts_with(' ') && !line.starts_with('\t')) {
                break;
            }
            tts_lines.push(l.to_string());
            if l.contains("SAPI/OneCore") || l.starts_with("windows:") {
                engine = Some(if l.contains("SAPI/OneCore") { "Windows SAPI / OneCore".to_string() } else { l.trim_start_matches("windows:").trim().to_string() });
            }
            if l.starts_with("- ") || l.starts_with("* ") {
                let mut name = l[2..].trim().to_string();
                if name.ends_with("[default]") {
                    name = name.trim_end_matches("[default]").trim().to_string();
                }
                if !name.is_empty() {
                    voices.push(name);
                }
            }
        }
    }
    let joined = if tts_lines.is_empty() {
        trimmed.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" · ")
    } else {
        tts_lines.join(" · ")
    };
    VoiceInfo { summary: truncate_chars(&joined, 280), engine, voices }
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max).collect();
    format!("{cut}…")
}

pub fn set_active_model(exe: &Path, models_dir: &Path, id: &str) -> Result<(), String> {
    run_speech_command(exe, models_dir, &["models", "set-active", id]).map(|_| ())
}

pub fn remove_model(exe: &Path, models_dir: &Path, id: &str) -> Result<(), String> {
    run_speech_command(exe, models_dir, &["models", "remove", id]).map(|_| ())
}

pub fn cancel_model(exe: &Path, models_dir: &Path, id: &str) -> Result<(), String> {
    run_speech_command(exe, models_dir, &["models", "cancel", id]).map(|_| ())
}

/// Parse one JSON progress line from `models download <id> --json-progress`.
/// Accepts `downloaded_bytes`/`downloaded`/`bytes`, `total_bytes`/`total`/`size_bytes`,
/// `progress` (0..1) or `percent` (0..100), `done`/`complete`/`completed`, `status`/`stage`/`event`,
/// and `error`/`message`. Non-JSON or irrelevant lines return `None`.
pub fn parse_progress_line(line: &str) -> Option<DownloadProgress> {
    let trimmed = line.trim();
    if trimmed.is_empty() || !trimmed.starts_with('{') {
        return None;
    }
    let v: Value = serde_json::from_str(trimmed).ok()?;
    let obj = v.as_object()?;
    let mut p = DownloadProgress::default();
    for key in ["downloaded_bytes", "downloaded", "bytes", "received_bytes"] {
        if let Some(n) = obj.get(key).and_then(Value::as_u64) {
            p.downloaded = n;
            break;
        }
    }
    for key in ["total_bytes", "total", "size_bytes", "expected_bytes"] {
        if let Some(n) = obj.get(key).and_then(Value::as_u64) {
            p.total = n;
            break;
        }
    }
    if p.downloaded == 0 && p.total > 0 {
        if let Some(f) = obj.get("progress").and_then(Value::as_f64) {
            let frac = if f > 1.0 { f / 100.0 } else { f };
            p.downloaded = ((frac.clamp(0.0, 1.0)) * p.total as f64).round() as u64;
        } else if let Some(pct) = obj.get("percent").and_then(Value::as_f64) {
            p.downloaded = (((pct / 100.0).clamp(0.0, 1.0)) * p.total as f64).round() as u64;
        }
    }
    let status_raw = ["status", "stage", "phase", "event", "type"]
        .iter()
        .find_map(|k| obj.get(*k).and_then(Value::as_str))
        .map(|s| s.trim().to_string());
    if let Some(s) = status_raw.as_deref() {
        let low = s.to_ascii_lowercase();
        p.status = s.to_string();
        if matches!(low.as_str(), "done" | "complete" | "completed" | "finished" | "success") {
            p.done = true;
        }
        if matches!(low.as_str(), "error" | "failed" | "failure") {
            p.error = obj
                .get("error")
                .or_else(|| obj.get("message"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| Some(s.to_string()));
        }
    }
    for key in ["done", "complete", "completed"] {
        if let Some(b) = obj.get(key).and_then(Value::as_bool) {
            if b {
                p.done = true;
            }
        }
    }
    if p.error.is_none() {
        if let Some(e) = obj.get("error").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            p.error = Some(e.to_string());
        }
    }
    if p.error.is_none() && p.downloaded == 0 && p.total == 0 && !p.done && p.status.is_empty() {
        return None;
    }
    Some(p)
}

pub fn spawn_download(exe: &Path, models_dir: &Path, model_id: &str) -> Result<DownloadHandle, String> {
    let mut cmd = speech_command(exe);
    with_models_dir(&mut cmd, models_dir);
    cmd.args(["models", "download", model_id, "--json-progress"]);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("cannot start scarpa-speech download: {e}"))?;
    let stdout = child.stdout.take().ok_or_else(|| "cannot capture scarpa-speech download output".to_string())?;
    let stderr = child.stderr.take();
    let child_slot = Arc::new(Mutex::new(Some(child)));
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let cancel_thread = cancel.clone();
    let child_thread = child_slot.clone();
    let stderr_shared = Arc::new(Mutex::new(String::new()));
    let stderr_thread = stderr_shared.clone();
    let stderr_handle = stderr.map(|err| {
        let buf = stderr_thread;
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = BufReader::new(err).read_to_string(&mut s);
            if let Ok(mut g) = buf.lock() {
                *g = s;
            }
        })
    });
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            match line {
                Ok(l) => {
                    if let Some(p) = parse_progress_line(&l) {
                        let _ = tx.send(DownloadMessage::Progress(p));
                    }
                }
                Err(_) => break,
            }
        }
        // Wait for the child WITHOUT holding its mutex across a blocking `wait()`: if stdout
        // closes before the child exits (or cancel is racing it), the UI/cancel thread must
        // still be able to inspect, take or kill the child. Poll `try_wait` with the lock held
        // only for that non-blocking call.
        enum Poll {
            Done(Option<i32>, Option<String>),
            Pending,
            Err(String, Option<Child>),
        }
        let (code, wait_err) = loop {
            let poll = {
                let mut guard = child_thread.lock().unwrap_or_else(|e| e.into_inner());
                match guard.as_mut() {
                    None => Poll::Done(None, None),
                    Some(ch) => match ch.try_wait() {
                        Ok(Some(st)) => {
                            let _ = guard.take();
                            Poll::Done(st.code(), None)
                        }
                        Ok(None) => Poll::Pending,
                        Err(e) => Poll::Err(e.to_string(), guard.take()),
                    },
                }
            };
            match poll {
                Poll::Done(code, err) => break (code, err),
                Poll::Pending => std::thread::sleep(std::time::Duration::from_millis(20)),
                Poll::Err(err, taken) => {
                    if let Some(mut ch) = taken {
                        let _ = ch.kill();
                        let _ = ch.wait();
                    }
                    break (None, Some(err));
                }
            }
        };
        if let Some(h) = stderr_handle {
            let _ = h.join();
        }
        let stderr_text = stderr_shared.lock().map(|g| g.clone()).unwrap_or_default();
        let cancelled = cancel_thread.load(Ordering::Relaxed);
        let success = code == Some(0) && !cancelled && wait_err.is_none();
        let err = wait_err.unwrap_or_else(|| if !success && !stderr_text.trim().is_empty() { strip_speech_error(&stderr_text) } else { String::new() });
        let _ = tx.send(DownloadMessage::Finished { success, code, stderr: err, cancelled });
    });
    Ok(DownloadHandle { child: child_slot, cancel, events: rx })
}

/// Give a download child a short grace period to observe the CLI cancel marker and clean its
/// `.part` file, then kill/reap it if it has not exited. Returns `true` when the child exited on
/// its own (after the marker), `false` when it had to be killed.
pub fn wait_or_kill_download_child(child: &Arc<Mutex<Option<Child>>>, grace: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + grace;
    loop {
        let exited = {
            let mut guard = child.lock().unwrap_or_else(|e| e.into_inner());
            match guard.as_mut() {
                Some(ch) => match ch.try_wait() {
                    Ok(Some(_)) => {
                        let _ = guard.take();
                        true
                    }
                    Ok(None) => false,
                    Err(_) => {
                        if let Some(mut ch) = guard.take() {
                            let _ = ch.kill();
                            let _ = ch.wait();
                        }
                        true
                    }
                },
                None => true,
            }
        };
        if exited {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    kill_download_child(child);
    false
}

#[derive(Clone, Debug, PartialEq)]
pub struct CancelOutcome {
    /// Result of `scarpa-speech models cancel <id>` (writes the cancel marker).
    pub cleanup: Result<(), String>,
    /// True when the child exited during the grace period on its own; false when it was killed.
    pub exited_on_own: bool,
}

/// Cooperative cancel for a background thread: call `models cancel <id>` first (so a live child
/// can observe the marker and clean its `.part`), wait up to `grace` for it to exit, then kill
/// and reap it. Never call this on the UI thread.
pub fn cancel_download_blocking(
    exe: &Path,
    models_dir: &Path,
    model_id: &str,
    child: &Arc<Mutex<Option<Child>>>,
    grace: std::time::Duration,
) -> CancelOutcome {
    let cleanup = cancel_model(exe, models_dir, model_id);
    let exited_on_own = wait_or_kill_download_child(child, grace);
    CancelOutcome { cleanup, exited_on_own }
}

/// Kill the download child and reap it. Safe to call from the UI thread; the reader thread sees
/// the slot empty and reports a finished event with `cancelled` set when its flag was set.
/// The child is taken under the lock and killed/waited outside it so a concurrent reader/cancel
/// never blocks on a mutex held across a blocking wait.
pub fn kill_download_child(child: &Arc<Mutex<Option<Child>>>) {
    let taken = {
        let mut guard = child.lock().unwrap_or_else(|e| e.into_inner());
        guard.take()
    };
    if let Some(mut ch) = taken {
        let _ = ch.kill();
        let _ = ch.wait();
    }
}

pub fn fmt_bytes(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.2} GB", bytes as f64 / 1_000_000_000.0)
    } else if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{:.0} KB", bytes as f64 / 1_000.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn storage_summary(models: &[SpeechModel], status: &SpeechStatusInfo) -> StorageSummary {
    let installed_bytes: u64 = models.iter().filter(|m| m.is_usable()).map(|m| m.size_bytes).sum();
    let total_bytes: u64 = models.iter().map(|m| m.size_bytes).sum();
    StorageSummary {
        installed_bytes: status.installed_bytes.unwrap_or(installed_bytes),
        total_bytes: status.total_bytes.unwrap_or(total_bytes),
        installed_count: models.iter().filter(|m| m.is_usable()).count(),
        total_count: models.len(),
    }
}

/// The model that is installed, has its file present with the recorded size, and is reported
/// active by `scarpa-speech`. An active flag on a missing/uninstalled/size-mismatched model never
/// counts as active (no false ACTIVE state).
pub fn active_model(models: &[SpeechModel]) -> Option<&SpeechModel> {
    models.iter().find(|m| m.active && m.is_usable())
}

/// Reconcile list flags with `models status --json`: when status reports an active id it is
/// authoritative, so stale list flags are cleared and only that catalog entry stays flagged.
pub fn apply_status_active(models: &mut [SpeechModel], status: &SpeechStatusInfo) {
    if let Some(active_id) = status
        .active_model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        for m in models.iter_mut() {
            m.active = m.id == active_id;
        }
    }
}

/// Reconcile the whole catalogue snapshot with `models status --json`:
/// - active marker: status `active`/`active_model` (including explicit null) or the `active` flags
///   inside `installed[]` are authoritative when reported;
/// - installed entries and `file_present` (missing file OR size mismatch): status `installed[]`
///   overrides stale list flags when reported, and models absent from it are no longer installed.
/// Status shapes without those fields (older contract/mocks) leave list data untouched.
pub fn apply_status_snapshot(models: &mut [SpeechModel], status: &SpeechStatusInfo) {
    let status_id = status
        .active_model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let active_known = status.active_reported || status.installed_reported || status_id.is_some();
    if active_known {
        let active_id = if status_id.is_some() || status.active_reported {
            status_id
        } else {
            status
                .installed_models
                .iter()
                .find(|s| s.active)
                .map(|s| s.id.clone())
        };
        for m in models.iter_mut() {
            m.active = active_id.as_deref() == Some(m.id.as_str());
        }
    }
    if status.installed_reported {
        for m in models.iter_mut() {
            if let Some(inst) = status.installed_models.iter().find(|s| s.id == m.id) {
                m.installed = true;
                m.file_present = inst.file_present;
                if let Some(p) = &inst.path {
                    if m.path.is_none() {
                        m.path = Some(p.clone());
                    }
                }
                // Keep `active` as the raw CLI marker; active_model/row_is_active require
                // is_usable(), while cli_active_id can still report a broken active id honestly.
            } else {
                m.installed = false;
                m.file_present = false;
                m.active = false;
            }
        }
    }
}

/// The id `scarpa-speech` reports active: status's `active_model`/`active` first (explicit status
/// none = None), then status `installed[].active`, then the list's active flags (even if that
/// model is missing/unusable — callers must check `is_usable` for chips/actions).
pub fn cli_active_id(models: &[SpeechModel], status: &SpeechStatusInfo) -> Option<String> {
    let status_id = status
        .active_model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            if status.installed_reported {
                status.installed_models.iter().find(|s| s.active).map(|s| s.id.clone())
            } else {
                None
            }
        });
    if status.active_reported || status.installed_reported || status_id.is_some() {
        return status_id;
    }
    models.iter().find(|m| m.active).map(|m| m.id.clone())
}

/// Truthful selected-vs-active state: `scarpa-speech` active means installed + selected + CLI
/// agreement; mismatches and missing selections are explicit, never silently green.
#[derive(Clone, Debug, PartialEq)]
pub enum ModelActiveState {
    NoSelection { cli_active: Option<String> },
    Active { id: String, name: String },
    NotActiveInCli { id: String, name: String, cli_active: Option<String> },
    SelectedUnavailable { id: String, message: String },
}

pub fn model_active_state(models: &[SpeechModel], selected_id: &str, status: &SpeechStatusInfo) -> ModelActiveState {
    let sel = selected_id.trim();
    let cli = cli_active_id(models, status);
    if sel.is_empty() {
        return ModelActiveState::NoSelection { cli_active: cli };
    }
    if let Some(message) = selected_model_problem(models, sel) {
        return ModelActiveState::SelectedUnavailable { id: sel.to_string(), message };
    }
    let Some(m) = models.iter().find(|m| m.id == sel) else {
        return ModelActiveState::SelectedUnavailable {
            id: sel.to_string(),
            message: selected_model_problem(models, sel).unwrap_or_else(|| format!("selected speech model '{sel}' is unavailable")),
        };
    };
    if cli.as_deref() == Some(sel) {
        ModelActiveState::Active { id: m.id.clone(), name: m.name.clone() }
    } else {
        ModelActiveState::NotActiveInCli { id: m.id.clone(), name: m.name.clone(), cli_active: cli }
    }
}

/// True only for the row that is installed with its file present, selected in settings, and
/// confirmed active by the CLI. Used for the green ACTIVE chip and to decide whether "Set active"
/// is offered.
pub fn row_is_active(m: &SpeechModel, selected_id: &str, cli_active: Option<&str>) -> bool {
    let sel = selected_id.trim();
    m.is_usable() && !sel.is_empty() && sel == m.id && cli_active == Some(m.id.as_str())
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActiveModelSummary {
    pub text: String,
    /// True only when installed + selected + CLI-active (the only success/green state).
    pub ok: bool,
    /// True when the user's selection/active state needs attention (warning tone).
    pub warning: bool,
    pub state: ModelActiveState,
}

pub fn active_model_summary(models: &[SpeechModel], selected_id: &str, status: &SpeechStatusInfo) -> ActiveModelSummary {
    let state = model_active_state(models, selected_id, status);
    let (text, ok, warning) = match &state {
        ModelActiveState::NoSelection { cli_active: None } => (
            "Selected model: none — speech recognition is unavailable until a model is installed and selected.".to_string(),
            false,
            false,
        ),
        ModelActiveState::NoSelection { cli_active: Some(cid) } => {
            let detail = match models.iter().find(|m| m.id == *cid) {
                Some(m) if !m.installed => format!(
                    "scarpa-speech reports active '{cid}' (not installed), but no model is selected in Preferences — speech recognition is unavailable until you install and select one"
                ),
                Some(m) if !m.file_present => format!(
                    "scarpa-speech reports active '{cid}' but its file is missing or size-mismatched (not usable), and no model is selected in Preferences — speech recognition is unavailable until you repair and select a model"
                ),
                Some(_) => format!(
                    "scarpa-speech reports active '{cid}', but no model is selected in Preferences — click Set active on a model to select it"
                ),
                None => format!(
                    "scarpa-speech reports active '{cid}', which is not in the catalog, and no model is selected in Preferences — speech recognition is unavailable until you select a model"
                ),
            };
            (format!("Selected model: none — {detail}."), false, true)
        }
        ModelActiveState::Active { id, name } => (
            format!("Active model: {name} ({id}) — installed and selected, and scarpa-speech agrees."),
            true,
            false,
        ),
        ModelActiveState::NotActiveInCli { id, name, cli_active: Some(cid) } => (
            format!(
                "Selected model: {name} ({id}) is installed, but scarpa-speech reports active '{cid}' — click Set active on {name} to align speech recognition with your selection."
            ),
            false,
            true,
        ),
        ModelActiveState::NotActiveInCli { id, name, cli_active: None } => (
            format!(
                "Selected model: {name} ({id}) is installed, but scarpa-speech reports no active model — click Set active on {name} to activate it."
            ),
            false,
            true,
        ),
        ModelActiveState::SelectedUnavailable { id, .. } => (
            format!(
                "Selected model unavailable: '{id}' — speech recognition is unavailable until the selected model is downloaded, repaired or restored (no fallback model is used)."
            ),
            false,
            true,
        ),
    };
    ActiveModelSummary { text, ok, warning, state }
}

/// If the user's selected model is not installed (or its file is missing/size-mismatched),
/// speech recognition is unavailable; never silently fall back to another model.
pub fn selected_model_problem(models: &[SpeechModel], model_id: &str) -> Option<String> {
    let id = model_id.trim();
    if id.is_empty() {
        return None;
    }
    match models.iter().find(|m| m.id == id) {
        None => Some(format!("selected speech model '{id}' is not in the catalog — speech recognition is unavailable until it is restored (no fallback model is used)")),
        Some(m) if !m.installed => Some(format!("selected speech model '{id}' is not installed — speech recognition is unavailable until it is downloaded (no fallback model is used)")),
        Some(m) if !m.file_present => Some(format!(
            "selected speech model '{id}' has a manifest entry but its file is missing or its size does not match the recorded size (file_present:false) — speech recognition is unavailable until it is re-downloaded or restored (no fallback model is used)"
        )),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("scarpa-prefs-test-{tag}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_round_trip_serializes_schema_and_fields_without_keys() {
        let mut s = Settings::default();
        s.theme = ThemeMode::Light;
        s.speech.model_id = "parakeet-unified-en-0.6b".into();
        s.speech.language = SpeechLanguage::Zh;
        s.speech.cleanup_style = CleanupStyle::Notes;
        s.speech.vocabulary_note = "archivolt, girih, soffit, mullion".into();
        s.voice.enabled = true;
        s.voice.engine = "sapi".into();
        s.voice.voice_id = "Microsoft Zira".into();
        s.models_dir = Some("D:/Scarpa/models".into());
        let text = settings_to_json(&s);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["schema"], "scarpa.settings/1");
        assert_eq!(v["theme"], "light");
        assert_eq!(v["speech"]["model_id"], "parakeet-unified-en-0.6b");
        assert_eq!(v["speech"]["language"], "zh");
        assert_eq!(v["speech"]["cleanup_style"], "notes");
        assert_eq!(v["speech"]["vocabulary_note"], "archivolt, girih, soffit, mullion");
        assert_eq!(v["voice"]["enabled"], true);
        assert_eq!(v["voice"]["engine"], "sapi");
        assert_eq!(v["voice"]["voice_id"], "Microsoft Zira");
        assert_eq!(v["models_dir"], "D:/Scarpa/models");
        assert!(v.get("api_key").is_none() && v.get("api_keys").is_none() && !text.to_ascii_lowercase().contains("secret"));
        let parsed = parse_settings(&text).unwrap();
        assert_eq!(parsed, s);
        let bom_text = format!("\u{feff}{text}");
        assert_eq!(parse_settings(&bom_text).unwrap(), s, "UTF-8 BOM is tolerated");
        // Default models_dir is omitted; null also loads as None.
        let mut d = Settings::default();
        d.models_dir = None;
        let dt = settings_to_json(&d);
        let dv: Value = serde_json::from_str(&dt).unwrap();
        assert!(dv.get("models_dir").is_none());
        assert_eq!(parse_settings(&dt).unwrap(), d);
        let with_null = dt.replace("\"voice\"", "\"models_dir\": null, \"voice\"");
        assert_eq!(parse_settings(&with_null).unwrap().models_dir, None);
    }

    #[test]
    fn settings_recent_plans_record_dedupe_order_cap_truncation_and_persistence() {
        let mut s = Settings::default();
        for i in 0..10 {
            assert!(record_recent_plan(&mut s, &format!("C:/plans/p{i}.scarpa")));
        }
        assert_eq!(s.recent_plans.len(), MAX_RECENT_PLANS, "capped at 8 stored");
        assert_eq!(s.recent_plans[0], "C:/plans/p9.scarpa", "newest first");
        assert_eq!(s.recent_plans[7], "C:/plans/p2.scarpa", "oldest kept after cap");
        // Exact-string dedupe moves the existing path to the front without duplicating.
        assert!(record_recent_plan(&mut s, "C:/plans/p5.scarpa"));
        assert_eq!(s.recent_plans[0], "C:/plans/p5.scarpa");
        assert_eq!(s.recent_plans.iter().filter(|p| p.as_str() == "C:/plans/p5.scarpa").count(), 1);
        assert!(record_recent_plan(&mut s, "C:/plans/p3.scarpa"));
        assert_eq!(s.recent_plans.len(), MAX_RECENT_PLANS);
        // Invalid entries are ignored (no change).
        let before = s.recent_plans.clone();
        assert!(!record_recent_plan(&mut s, ""));
        assert!(!record_recent_plan(&mut s, "   "));
        assert!(!record_recent_plan(&mut s, &"x".repeat(MAX_RECENT_PATH_CHARS + 1)));
        assert!(!record_recent_plan(&mut s, "C:/bad\npath.scarpa"));
        assert_eq!(s.recent_plans, before);

        // Persists atomically and loads back (missing field in existing settings defaults to []).
        let dir = temp_dir("recent-save");
        let path = dir.join("Scarpa").join("settings.json");
        save_settings(&path, &s).unwrap();
        let loaded = load_settings(&path);
        assert_eq!(loaded.status, SettingsLoadStatus::Loaded);
        assert_eq!(loaded.settings.recent_plans, s.recent_plans);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let raw = std::fs::read_to_string(&path).unwrap();
        let v: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["recent_plans"].as_array().unwrap().len(), MAX_RECENT_PLANS);

        // Clear persists empty, and the field is omitted again when empty.
        s.recent_plans.clear();
        save_settings(&path, &s).unwrap();
        assert!(load_settings(&path).settings.recent_plans.is_empty());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(v.get("recent_plans").is_none());

        // Missing recent_plans in an existing file is fine (no warning, empty default).
        std::fs::write(&path, r#"{"schema":"scarpa.settings/1","theme":"dark"}"#).unwrap();
        let legacy = load_settings(&path);
        assert_eq!(legacy.status, SettingsLoadStatus::Loaded);
        assert!(legacy.settings.recent_plans.is_empty());
        assert!(legacy.warnings.is_empty());

        // Invalid/overlong/non-string/excess entries are ignored honestly with warnings, no crash.
        let long = "L".repeat(MAX_RECENT_PATH_CHARS + 1);
        let text = format!(
            r#"{{"schema":"scarpa.settings/1","recent_plans":["a.scarpa", 7, "", "{long}", "a.scarpa", "b.scarpa", "c.scarpa", "d.scarpa", "e.scarpa", "f.scarpa", "g.scarpa", "h.scarpa", "i.scarpa"]}}"#
        );
        let (parsed, warnings) = parse_settings_with_warnings(&text).unwrap();
        assert_eq!(parsed.recent_plans, vec!["a.scarpa", "b.scarpa", "c.scarpa", "d.scarpa", "e.scarpa", "f.scarpa", "g.scarpa", "h.scarpa"]);
        assert!(warnings.iter().any(|w| w.contains("entry #2") && w.contains("not a string")), "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("empty path")), "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("too long")), "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("stored limit is 8")), "{warnings:?}");
        let dir2 = temp_dir("recent-warn");
        let p2 = dir2.join("settings.json");
        std::fs::write(&p2, &text).unwrap();
        let loaded = load_settings(&p2);
        assert_eq!(loaded.status, SettingsLoadStatus::Loaded);
        assert_eq!(loaded.settings.recent_plans.len(), 8);
        assert!(!loaded.warnings.is_empty());
        // Non-array recent_plans is ignored with a warning rather than rejecting all settings.
        let (parsed, warnings) = parse_settings_with_warnings(r#"{"schema":"scarpa.settings/1","recent_plans":"nope"}"#).unwrap();
        assert!(parsed.recent_plans.is_empty());
        assert!(warnings.iter().any(|w| w.contains("not an array")), "{warnings:?}");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn settings_missing_corrupt_and_partial_fallback() {
        let dir = temp_dir("settings-load");
        let missing = dir.join("nope").join("settings.json");
        let load = load_settings(&missing);
        assert_eq!(load.status, SettingsLoadStatus::Missing);
        assert_eq!(load.settings, Settings::default());

        let corrupt = dir.join("corrupt.json");
        std::fs::write(&corrupt, b"{not json").unwrap();
        let load = load_settings(&corrupt);
        assert!(matches!(load.status, SettingsLoadStatus::Corrupt(_)));
        assert_eq!(load.settings, Settings::default());

        let wrong = dir.join("wrong.json");
        std::fs::write(&wrong, r#"{"schema":"something/9"}"#).unwrap();
        assert!(matches!(load_settings(&wrong).status, SettingsLoadStatus::Corrupt(_)));
        let bad_theme = dir.join("theme.json");
        std::fs::write(&bad_theme, r#"{"schema":"scarpa.settings/1","theme":"sepia"}"#).unwrap();
        let err = match load_settings(&bad_theme).status {
            SettingsLoadStatus::Corrupt(e) => e,
            other => panic!("expected corrupt, got {other:?}"),
        };
        assert!(err.contains("theme"), "{err}");
        let bad_lang = dir.join("lang.json");
        std::fs::write(&bad_lang, r#"{"schema":"scarpa.settings/1","speech":{"language":"fr"}}"#).unwrap();
        assert!(matches!(load_settings(&bad_lang).status, SettingsLoadStatus::Corrupt(_)));
        let bad_cleanup = dir.join("cleanup.json");
        std::fs::write(&bad_cleanup, r#"{"schema":"scarpa.settings/1","speech":{"cleanup_style":"llm"}}"#).unwrap();
        assert!(matches!(load_settings(&bad_cleanup).status, SettingsLoadStatus::Corrupt(_)));
        // Partial valid settings inherit defaults for omitted fields.
        let partial = dir.join("partial.json");
        std::fs::write(&partial, r#"{"schema":"scarpa.settings/1","theme":"light","speech":{"language":"en"}}"#).unwrap();
        let load = load_settings(&partial);
        assert_eq!(load.status, SettingsLoadStatus::Loaded);
        assert_eq!(load.settings.theme, ThemeMode::Light);
        assert_eq!(load.settings.speech.language, SpeechLanguage::En);
        assert_eq!(load.settings.speech.cleanup_style, CleanupStyle::Polished);
        assert_eq!(load.settings.voice.enabled, false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_save_is_atomic_creates_parent_and_replaces_corrupt_file() {
        let dir = temp_dir("settings-save");
        let path = dir.join("Scarpa").join("settings.json");
        let mut s = Settings::default();
        s.theme = ThemeMode::Light;
        s.speech.language = SpeechLanguage::En;
        save_settings(&path, &s).unwrap();
        assert!(path.is_file());
        let loaded = load_settings(&path);
        assert_eq!(loaded.status, SettingsLoadStatus::Loaded);
        assert_eq!(loaded.settings, s);
        let sibling_temps: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.contains(".tmp-"))
            .collect();
        assert!(sibling_temps.is_empty(), "atomic settings write must not leave temp siblings: {sibling_temps:?}");
        // Overwrite an existing corrupt file atomically.
        std::fs::write(&path, b"CORRUPT").unwrap();
        s.speech.cleanup_style = CleanupStyle::Verbatim;
        save_settings(&path, &s).unwrap();
        assert_eq!(load_settings(&path).settings, s);
        assert!(std::fs::read_to_string(&path).unwrap().starts_with('{'));
        // Parent is a file -> typed error, old bytes preserved.
        let blocked_dir = dir.join("blocked");
        std::fs::write(&blocked_dir, b"not a dir").unwrap();
        let blocked = blocked_dir.join("settings.json");
        let err = save_settings(&blocked, &s).unwrap_err();
        assert!(err.contains("settings"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_path_and_models_dir_resolution_precedence() {
        use crate::platform::Platform;

        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());

        // Explicit env overrides win on every platform (including through the prefs wrappers).
        let all_override = env(&[
            ("SCARPA_SETTINGS_PATH", "C:/custom/s.json"),
            ("SCARPA_MODEL_DIR", "E:/env-models"),
            ("APPDATA", "C:/Roaming"),
            ("LOCALAPPDATA", "C:/Local"),
            ("USERPROFILE", "C:/Users/ana"),
            ("HOME", "/Users/ana"),
            ("XDG_CONFIG_HOME", "/home/ana/.xdg-config"),
            ("XDG_DATA_HOME", "/home/ana/.xdg-data"),
        ]);
        assert_eq!(resolve_settings_path(all_override), PathBuf::from("C:/custom/s.json"));
        assert_eq!(resolve_models_dir(Some("D:/my-models"), all_override), PathBuf::from("D:/my-models"));
        assert_eq!(resolve_models_dir(None, all_override), PathBuf::from("E:/env-models"));
        for platform in [Platform::Windows, Platform::MacOs, Platform::Linux] {
            assert_eq!(platform.settings_path(all_override), PathBuf::from("C:/custom/s.json"));
            assert_eq!(platform.models_dir(None, all_override), PathBuf::from("E:/env-models"));
            assert_eq!(platform.models_dir(Some("D:/my-models"), all_override), PathBuf::from("D:/my-models"));
        }

        // Blank overrides fall through to each platform's own default; test all three rules explicitly.
        let blank = env(&[
            ("SCARPA_SETTINGS_PATH", "  "),
            ("SCARPA_MODEL_DIR", " "),
            ("APPDATA", "C:/Roaming"),
            ("LOCALAPPDATA", "C:/Local"),
            ("HOME", "/Users/ana"),
            ("XDG_CONFIG_HOME", "/home/ana/.xdg-config"),
            ("XDG_DATA_HOME", "/home/ana/.xdg-data"),
        ]);
        assert_eq!(
            Platform::Windows.settings_path(blank),
            PathBuf::from("C:/Roaming").join("Scarpa").join("settings.json")
        );
        assert_eq!(
            Platform::Windows.models_dir(Some(" "), blank),
            PathBuf::from("C:/Local").join("Scarpa").join("models")
        );
        assert_eq!(
            Platform::MacOs.settings_path(blank),
            PathBuf::from("/Users/ana").join("Library").join("Application Support").join("Scarpa").join("settings.json")
        );
        assert_eq!(
            Platform::MacOs.models_dir(Some(" "), blank),
            PathBuf::from("/Users/ana").join("Library").join("Application Support").join("Scarpa").join("models")
        );
        assert_eq!(
            Platform::Linux.settings_path(blank),
            PathBuf::from("/home/ana/.xdg-config").join("scarpa").join("settings.json")
        );
        assert_eq!(
            Platform::Linux.models_dir(None, blank),
            PathBuf::from("/home/ana/.xdg-data").join("scarpa").join("models")
        );

        // Fallback chains without XDG/APPDATA/LOCALAPPDATA.
        let linux_home = env(&[("HOME", "/home/ana")]);
        assert_eq!(
            Platform::Linux.settings_path(linux_home),
            PathBuf::from("/home/ana").join(".config").join("scarpa").join("settings.json")
        );
        assert_eq!(
            Platform::Linux.models_dir(None, linux_home),
            PathBuf::from("/home/ana").join(".local").join("share").join("scarpa").join("models")
        );
        let windows_profile = env(&[("USERPROFILE", "C:/Users/ana")]);
        assert_eq!(
            Platform::Windows.settings_path(windows_profile),
            PathBuf::from("C:/Users/ana").join("AppData").join("Roaming").join("Scarpa").join("settings.json")
        );

        // The prefs wrappers follow CURRENT (macOS uses HOME/Library, Linux uses XDG/HOME).
        let current = crate::platform::CURRENT;
        assert_eq!(resolve_settings_path(blank), current.settings_path(blank));
        assert_eq!(resolve_models_dir(Some(" "), blank), current.models_dir(Some(" "), blank));
        assert_eq!(resolve_models_dir(None, blank), current.models_dir(None, blank));
    }

    #[test]
    fn speech_exe_resolution_prefers_env_and_reports_missing_honestly() {
        let roots = vec![PathBuf::from("C:/work/repo")];
        let fake_suffix = crate::platform::current_exe_file_name("speech");
        let fake_path = PathBuf::from("C:/fake").join(&fake_suffix);
        let fake_text = fake_path.to_string_lossy().to_string();
        let found = resolve_speech_exe(
            |k| (k == "SCARPA_SPEECH_EXE").then(|| fake_text.clone()),
            |p| p == fake_path,
            &roots,
        );
        assert_eq!(found, SpeechExeStatus::Found(fake_path));
        let missing_text = PathBuf::from("C:/fake").join(crate::platform::current_exe_file_name("missing")).to_string_lossy().to_string();
        let bad = resolve_speech_exe(
            |k| (k == "SCARPA_SPEECH_EXE").then(|| missing_text.clone()),
            |_| false,
            &roots,
        );
        match bad {
            SpeechExeStatus::Missing(m) => assert!(m.contains("SCARPA_SPEECH_EXE") && m.contains("not found"), "{m}"),
            other => panic!("expected missing, got {other:?}"),
        }
        let exe_name = crate::platform::current_exe_file_name("scarpa-speech");
        let release_path = PathBuf::from("T:/shared").join("release").join(&exe_name);
        let from_target = resolve_speech_exe(
            |k| (k == "CARGO_TARGET_DIR").then(|| "T:/shared".to_string()),
            |p| p == release_path,
            &roots,
        );
        assert_eq!(from_target, SpeechExeStatus::Found(release_path.clone()));
        // Beside the current executable wins over the repo dev fallback (platform exe suffix).
        let exe_dir = PathBuf::from("P:/Apps/Scarpa");
        let ui_exe = exe_dir.join(crate::platform::current_exe_file_name("scarpa-ui"));
        let beside = exe_dir.join(&exe_name);
        let found = resolve_speech_exe_with_exe(
            |_| None,
            |p| p == beside || p == release_path,
            &roots,
            Some(&ui_exe),
        );
        assert_eq!(found, SpeechExeStatus::Found(beside));
        let none = resolve_speech_exe(|_| None, |_| false, &roots);
        match none {
            SpeechExeStatus::Missing(m) => assert!(m.contains("not built/found") && m.contains("scarpa-speech"), "{m}"),
            other => panic!("expected missing, got {other:?}"),
        }
    }

    const MODELS_ARRAY: &str = r#"[
      {"id":"parakeet-unified-en-0.6b","name":"Parakeet Unified English 0.6B","engine":"transcribe.cpp GGUF","languages":["en"],"size_bytes":733000000,"streaming":true,"punctuation":true,"licence":"MIT / Apache-2.0","installed":true,"active":true,"path":"C:/models/parakeet.gguf"},
      {"id":"qwen3-asr-0.6b","name":"Qwen3 ASR 0.6B","engine":"transcribe.cpp GGUF","languages":["zh","en","ja"],"size_bytes":1200000000,"streaming":false,"punctuation":true,"licence":"Apache-2.0","installed":false,"active":false,"path":null,"url":"https://example.invalid/qwen3"}
    ]"#;

    #[test]
    fn models_json_parses_catalog_labels_array_and_object_forms() {
        let models = parse_models_json(MODELS_ARRAY).unwrap();
        assert_eq!(models.len(), 2);
        let m = &models[0];
        assert_eq!(m.id, "parakeet-unified-en-0.6b");
        assert_eq!(m.name, "Parakeet Unified English 0.6B");
        assert_eq!(m.engine, "transcribe.cpp GGUF");
        assert_eq!(m.languages, vec!["en"]);
        assert_eq!(m.size_bytes, 733_000_000);
        assert!(m.streaming && m.punctuation && m.installed && m.active);
        assert_eq!(m.licence, "MIT / Apache-2.0");
        assert_eq!(m.path.as_deref(), Some("C:/models/parakeet.gguf"));
        let q = &models[1];
        assert!(!q.installed && !q.streaming && q.punctuation);
        assert_eq!(q.languages, vec!["zh", "en", "ja"]);
        assert_eq!(q.path, None);
        assert_eq!(q.url.as_deref(), Some("https://example.invalid/qwen3"));
        let wrapped = format!(r#"{{"models": {MODELS_ARRAY}}}"#);
        assert_eq!(parse_models_json(&wrapped).unwrap(), models);
        assert!(parse_models_json("{}").is_err());
        assert!(parse_models_json(r#"[{"name":"no id"}]"#).unwrap_err().contains("id"));
        // comma string languages and itn fallback are tolerated
        let alt = parse_models_json(r#"[{"id":"x","languages":"en, zh","itn":true}]"#).unwrap();
        assert_eq!(alt[0].languages, vec!["en", "zh"]);
        assert!(alt[0].punctuation);
    }

    #[test]
    fn real_scarpa_speech_cli_json_and_text_shapes_parse() {
        let real_list = r##"{"schema":"scarpa.models.catalog/1","models_dir":"C:\\models","active":"parakeet-unified-en-0.6b","disk_used_bytes":731357568,"models":[
          {"id":"parakeet-unified-en-0.6b","name":"Parakeet Unified English 0.6B","engine":"transcribe.cpp","languages":["en"],"size_bytes":731357568,"streaming":true,"punctuation":true,"itn":true,"licence":"NVIDIA Open Model License","licence_url":"https://example.invalid/LICENSE","attribution":"NVIDIA parakeet, converted by handy-computer","installed":true,"active":false,"installed_path":"C:\\models\\parakeet.gguf","url":"https://example.invalid/model.gguf","speed_note":"fast CPU","recommended":true}
        ]}"##;
        let models = parse_models_json(real_list).unwrap();
        assert_eq!(models.len(), 1);
        let m = &models[0];
        assert!(m.installed && m.active, "top-level active marks the model active");
        assert_eq!(m.path.as_deref(), Some("C:\\models\\parakeet.gguf"), "installed_path maps to path");
        assert_eq!(m.attribution.as_deref(), Some("NVIDIA parakeet, converted by handy-computer"));
        assert_eq!(m.licence_url.as_deref(), Some("https://example.invalid/LICENSE"));
        assert!(m.punctuation, "itn fallback for punctuation");
        let real_status = r##"{"schema":"scarpa.models.status/1","models_dir":"C:\\models","active":"parakeet-unified-en-0.6b","disk_used_bytes":731357568,"installed":[],"in_progress":[]}"##;
        let st = parse_status_json(real_status).unwrap();
        assert_eq!(st.models_dir.as_deref(), Some("C:\\models"));
        assert_eq!(st.installed_bytes, Some(731_357_568));
        assert_eq!(st.total_bytes, None);
        assert_eq!(st.active_model.as_deref(), Some("parakeet-unified-en-0.6b"));
        let info_text = "scarpa-speech 0.1.0 (windows x86_64)\nasr providers:\n  transcribe.cpp: not configured\n  mock: available (tests/dev)\ntts providers:\n  windows: available (SAPI/OneCore, output PCM16 16 kHz mono; default voice: Microsoft George [en-GB])\n  windows voices (2):\n    - Microsoft Hortense [fr-FR] (female)\n    * Microsoft George [en-GB] (male) [default]\n  mock: available (tests/dev)\nmodels:\n  dir: C:\\models\n";
        let vi = parse_voice_info(info_text);
        assert_eq!(vi.engine.as_deref(), Some("Windows SAPI / OneCore"));
        assert_eq!(vi.voices, vec!["Microsoft Hortense [fr-FR] (female)", "Microsoft George [en-GB] (male)"]);
        assert!(vi.summary.contains("tts providers:") && vi.summary.contains("windows voices"), "{}", vi.summary);
        assert!(!vi.summary.contains("asr providers:"), "{}", vi.summary);
        let info_json = r#"{"tts":{"windows":{"available":true,"default_voice":{"display_name":"Microsoft George","language":"en-GB","is_default":true},"voices":[{"display_name":"Microsoft George","language":"en-GB","is_default":true},{"display_name":"Microsoft Susan","language":"en-GB","is_default":false}]}}}"#;
        let vj = parse_voice_info(info_json);
        assert_eq!(vj.engine.as_deref(), Some("Windows SAPI / OneCore"));
        assert_eq!(vj.voices, vec!["Microsoft George [en-GB] [default]", "Microsoft Susan [en-GB]"]);
    }

    #[test]
    fn progress_lines_parse_bytes_percent_done_and_error_shapes() {
        let p = parse_progress_line(r#"{"downloaded_bytes":250000000,"total_bytes":733000000,"stage":"downloading"}"#).unwrap();
        assert_eq!(p.downloaded, 250_000_000);
        assert_eq!(p.total, 733_000_000);
        assert!(!p.done);
        assert_eq!(p.status, "downloading");
        assert!((p.fraction() - 250.0 / 733.0).abs() < 1e-4);
        let p2 = parse_progress_line(r#"{"total":100,"progress":0.5}"#).unwrap();
        assert_eq!(p2.downloaded, 50);
        let p3 = parse_progress_line(r#"{"downloaded":80,"total":100,"status":"done"}"#).unwrap();
        assert!(p3.done);
        assert_eq!(p3.fraction(), 0.8);
        let p4 = parse_progress_line(r#"{"percent":25,"total_bytes":4000}"#).unwrap();
        assert_eq!(p4.downloaded, 1000);
        let p5 = parse_progress_line(r#"{"status":"error","message":"checksum mismatch"}"#).unwrap();
        assert_eq!(p5.error.as_deref(), Some("checksum mismatch"));
        let p6 = parse_progress_line(r#"{"error":"network reset"}"#).unwrap();
        assert_eq!(p6.error.as_deref(), Some("network reset"));
        assert!(parse_progress_line("not json").is_none());
        assert!(parse_progress_line("{}").is_none());
        assert!(parse_progress_line("").is_none());
        assert!(parse_progress_line(r#"{"id":"x"}"#).is_none());
    }

    #[test]
    fn storage_summary_formatting_and_voice_info_parsing() {
        let models = parse_models_json(MODELS_ARRAY).unwrap();
        let s = storage_summary(&models, &SpeechStatusInfo::default());
        assert_eq!(s.installed_count, 1);
        assert_eq!(s.total_count, 2);
        assert_eq!(s.installed_bytes, 733_000_000);
        assert_eq!(s.total_bytes, 1_933_000_000);
        assert!(active_model(&models).unwrap().id == "parakeet-unified-en-0.6b");
        assert!(selected_model_problem(&models, "qwen3-asr-0.6b").unwrap().contains("not installed"));
        assert!(selected_model_problem(&models, "missing-model").unwrap().contains("not in the catalog"));
        assert_eq!(selected_model_problem(&models, "parakeet-unified-en-0.6b"), None);
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(1_500), "2 KB");
        assert_eq!(fmt_bytes(733_000_000), "733.0 MB");
        assert_eq!(fmt_bytes(1_933_000_000), "1.93 GB");
        let status = SpeechStatusInfo {
            models_dir: Some("D:/m".into()),
            installed_bytes: Some(42),
            total_bytes: Some(99),
            active_model: Some("x".into()),
            active_reported: true,
            ..Default::default()
        };
        let s2 = storage_summary(&models, &status);
        assert_eq!((s2.installed_bytes, s2.total_bytes), (42, 99));
        let st = parse_status_json(r#"{"models_dir":"D:/m","installed_bytes":42,"total_bytes":99,"active_model":"x"}"#).unwrap();
        assert_eq!(st, status);
        let vi = parse_voice_info(r#"{"tts_engine":"Windows SAPI","voices":[{"name":"Microsoft Zira"},{"id":"Microsoft David"}]}"#);
        assert_eq!(vi.engine.as_deref(), Some("Windows SAPI"));
        assert_eq!(vi.voices, vec!["Microsoft Zira", "Microsoft David"]);
        let text = parse_voice_info("providers: mock\nvoices: Zira\n");
        assert_eq!(text.summary, "providers: mock · voices: Zira");
    }

    fn write_script(dir: &Path, body: &str) -> PathBuf {
        #[cfg(windows)]
        let path = dir.join("scarpa-speech.cmd");
        #[cfg(not(windows))]
        let path = dir.join("scarpa-speech");
        std::fs::write(&path, body.as_bytes()).unwrap();
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&path).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&path, perms).unwrap();
        }
        path
    }

    #[cfg(not(windows))]
    fn sh_quote(path: &Path) -> String {
        format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
    }

    #[cfg(windows)]
    fn cli_progress_script(list: &Path, status: &Path, info: &Path, progress: &Path) -> String {
        format!(
            "@echo off\r\nif \"%1\"==\"models\" if \"%2\"==\"list\" goto list\r\nif \"%1\"==\"models\" if \"%2\"==\"status\" goto status\r\nif \"%1\"==\"models\" if \"%2\"==\"download\" goto download\r\nif \"%1\"==\"info\" goto info\r\nexit /b 2\r\n:list\r\ntype \"{}\"\r\nexit /b 0\r\n:status\r\ntype \"{}\"\r\nexit /b 0\r\n:info\r\ntype \"{}\"\r\nexit /b 0\r\n:download\r\ntype \"{}\"\r\nexit /b 0\r\n",
            list.display(),
            status.display(),
            info.display(),
            progress.display()
        )
    }

    #[cfg(not(windows))]
    fn cli_progress_script(list: &Path, status: &Path, info: &Path, progress: &Path) -> String {
        let (list, status, info, progress) = (sh_quote(list), sh_quote(status), sh_quote(info), sh_quote(progress));
        format!(
            r#"#!/bin/sh
if [ "$1" = "models" ] && [ "$2" = "list" ]; then cat {list}; exit 0; fi
if [ "$1" = "models" ] && [ "$2" = "status" ]; then cat {status}; exit 0; fi
if [ "$1" = "models" ] && [ "$2" = "download" ]; then cat {progress}; exit 0; fi
if [ "$1" = "info" ]; then cat {info}; exit 0; fi
printf '%s\n' "scarpa-speech: unsupported command $*" >&2
exit 2
"#
        )
    }

    #[cfg(windows)]
    fn cancel_script(_marker: &Path) -> String {
        "@echo off\r\n\
if \"%1\"==\"models\" if \"%2\"==\"download\" goto download\r\n\
if \"%1\"==\"models\" if \"%2\"==\"cancel\" goto cancel\r\n\
if \"%1\"==\"models\" if \"%2\"==\"list\" goto list\r\n\
exit /b 2\r\n\
:list\r\n\
echo [{\"id\":\"qwen3-asr-0.6b\",\"name\":\"Qwen3\",\"installed\":false,\"active\":false}]\r\n\
exit /b 0\r\n\
:download\r\n\
echo {\"downloaded_bytes\":10,\"total_bytes\":100,\"stage\":\"downloading\"}\r\n\
ping -n 2 127.0.0.1 >nul\r\n\
exit /b 0\r\n\
:cancel\r\n\
echo %3> \"%~dp0cancel.id\"\r\n\
exit /b 0\r\n"
            .to_string()
    }

    #[cfg(not(windows))]
    fn cancel_script(marker: &Path) -> String {
        let marker = sh_quote(marker);
        format!(
            r#"#!/bin/sh
if [ "$1" = "models" ] && [ "$2" = "download" ]; then
  printf '%s\n' '{{"downloaded_bytes":10,"total_bytes":100,"stage":"downloading"}}'
  exec sleep 2
fi
if [ "$1" = "models" ] && [ "$2" = "cancel" ]; then printf '%s\n' "$3" > {marker}; exit 0; fi
if [ "$1" = "models" ] && [ "$2" = "list" ]; then printf '%s\n' '[{{"id":"qwen3-asr-0.6b","name":"Qwen3","installed":false,"active":false}}]'; exit 0; fi
printf '%s\n' "scarpa-speech: unsupported command $*" >&2
exit 2
"#
        )
    }

    #[test]
    fn fake_speech_script_list_info_and_download_progress_events_work_through_cli() {
        let dir = temp_dir("speech-cli");
        let list = dir.join("list.json");
        let status = dir.join("status.json");
        let info = dir.join("info.txt");
        let progress = dir.join("progress.jsonl");
        std::fs::write(&list, MODELS_ARRAY).unwrap();
        std::fs::write(&status, r#"{"models_dir":"D:/m","installed_bytes":733000000,"total_bytes":1933000000}"#).unwrap();
        std::fs::write(&info, "providers: tts=sapi voices=2\n").unwrap();
        std::fs::write(
            &progress,
            "{\"downloaded_bytes\":100,\"total_bytes\":400,\"stage\":\"downloading\"}\n{\"downloaded_bytes\":400,\"total_bytes\":400,\"status\":\"done\"}\n",
        )
        .unwrap();
        let script = cli_progress_script(&list, &status, &info, &progress);
        let exe = write_script(&dir, &script);
        let models_dir = dir.join("models");
        let models = list_models(&exe, &models_dir).unwrap();
        assert_eq!(models.len(), 2);
        assert!(models[0].installed && models[0].active);
        let st = models_status(&exe, &models_dir).unwrap();
        assert_eq!(st.installed_bytes, Some(733_000_000));
        let vi = speech_info(&exe, &models_dir).unwrap();
        assert!(vi.summary.contains("tts=sapi"));
        let handle = spawn_download(&exe, &models_dir, "qwen3-asr-0.6b").unwrap();
        let mut events = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut finished = false;
        while Instant::now() < deadline && !finished {
            match handle.events.recv_timeout(Duration::from_millis(250)) {
                Ok(DownloadMessage::Progress(p)) => events.push(p),
                Ok(DownloadMessage::Finished { success, cancelled, .. }) => {
                    assert!(success && !cancelled);
                    finished = true;
                }
                Err(_) => {}
            }
        }
        assert!(finished, "download script should finish");
        assert_eq!(events.len(), 2);
        assert_eq!((events[0].downloaded, events[0].total), (100, 400));
        assert!(events[1].done);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn active_model_state_requires_installed_selection_and_cli_agreement() {
        let catalog = r#"[
          {"id":"parakeet-unified-en-0.6b","name":"Parakeet","installed":true,"active":true},
          {"id":"qwen3-asr-0.6b","name":"Qwen3","installed":false,"active":true},
          {"id":"whisper-small","name":"Whisper","installed":true,"active":false}
        ]"#;
        let mut models = parse_models_json(catalog).unwrap();
        // A missing model flagged active by the CLI never counts as the active model.
        assert_eq!(active_model(&models).map(|m| m.id.as_str()), Some("parakeet-unified-en-0.6b"));
        let mut only_missing = parse_models_json(r#"[{"id":"qwen3-asr-0.6b","name":"Qwen3","installed":false,"active":true}]"#).unwrap();
        assert!(active_model(&only_missing).is_none());
        assert!(active_model(&only_missing).is_none(), "missing active flag must not be returned");

        // Status active is authoritative over stale list flags.
        let status_whisper = SpeechStatusInfo { active_model: Some("whisper-small".into()), ..Default::default() };
        apply_status_active(&mut models, &status_whisper);
        assert_eq!(active_model(&models).map(|m| m.id.as_str()), Some("whisper-small"));
        assert!(!models[0].active && models[2].active);

        // Selected installed but CLI reports another active model: warning, not green.
        let mismatch = active_model_summary(&models, "parakeet-unified-en-0.6b", &status_whisper);
        assert!(!mismatch.ok && mismatch.warning, "{mismatch:?}");
        assert_eq!(
            mismatch.state,
            ModelActiveState::NotActiveInCli {
                id: "parakeet-unified-en-0.6b".into(),
                name: "Parakeet".into(),
                cli_active: Some("whisper-small".into()),
            }
        );
        assert!(mismatch.text.contains("scarpa-speech reports active 'whisper-small'"), "{}", mismatch.text);
        assert!(mismatch.text.contains("Set active"), "{}", mismatch.text);
        assert!(!row_is_active(&models[0], "parakeet-unified-en-0.6b", Some("whisper-small")));
        assert!(row_is_active(&models[2], "whisper-small", Some("whisper-small")));

        // Selected missing model: explicit unavailable state even while another model is CLI-active.
        let missing = active_model_summary(&models, "qwen3-asr-0.6b", &status_whisper);
        assert!(!missing.ok && missing.warning, "{missing:?}");
        assert!(matches!(missing.state, ModelActiveState::SelectedUnavailable { .. }));
        assert!(missing.text.contains("Selected model unavailable") && missing.text.contains("qwen3-asr-0.6b"), "{}", missing.text);
        assert!(!row_is_active(&models[2], "qwen3-asr-0.6b", Some("whisper-small")), "no false ACTIVE chip for another model");

        // Installed + selected + CLI agrees is the only success state.
        let ok = active_model_summary(&models, "whisper-small", &status_whisper);
        assert!(ok.ok && !ok.warning, "{ok:?}");
        assert_eq!(ok.state, ModelActiveState::Active { id: "whisper-small".into(), name: "Whisper".into() });
        assert!(ok.text.starts_with("Active model: Whisper (whisper-small)"));

        // No selection in settings: never green even if the CLI reports an active model.
        let none = active_model_summary(&models, "", &status_whisper);
        assert!(!none.ok && none.warning, "{none:?}");
        assert_eq!(none.state, ModelActiveState::NoSelection { cli_active: Some("whisper-small".into()) });
        assert!(none.text.contains("no model is selected"), "{}", none.text);
        assert!(!row_is_active(&models[2], "", Some("whisper-small")));

        // Status reports no active model while selected model is installed: honest not-active state.
        let mut no_active_models = parse_models_json(catalog).unwrap();
        for m in no_active_models.iter_mut() {
            m.active = false;
        }
        let no_cli = active_model_summary(&no_active_models, "parakeet-unified-en-0.6b", &SpeechStatusInfo::default());
        assert!(!no_cli.ok && no_cli.warning, "{no_cli:?}");
        assert!(matches!(no_cli.state, ModelActiveState::NotActiveInCli { cli_active: None, .. }));
        assert!(no_cli.text.contains("scarpa-speech reports no active model"), "{}", no_cli.text);

        // Reconcile to a missing status-active id clears all installed flags.
        let status_missing = SpeechStatusInfo { active_model: Some("qwen3-asr-0.6b".into()), ..Default::default() };
        apply_status_active(&mut models, &status_missing);
        assert!(active_model(&models).is_none());
        assert!(models.iter().all(|m| !m.active || !m.installed));
        assert_eq!(cli_active_id(&models, &status_missing).as_deref(), Some("qwen3-asr-0.6b"));
    }

    #[test]
    fn settings_caps_reject_oversized_file_and_vocabulary_note() {
        let dir = temp_dir("settings-caps");
        let path = dir.join("settings.json");
        let huge = " ".repeat(MAX_SETTINGS_FILE_BYTES + 1);
        let err = parse_settings(&huge).unwrap_err();
        assert!(err.contains("too large") && err.contains("limit"), "{err}");
        std::fs::write(&path, huge.as_bytes()).unwrap();
        let loaded = load_settings(&path);
        assert!(matches!(loaded.status, SettingsLoadStatus::Corrupt(_)), "{:?}", loaded.status);
        if let SettingsLoadStatus::Corrupt(msg) = loaded.status {
            assert!(msg.contains("too large"), "{msg}");
        }
        assert_eq!(loaded.settings, Settings::default());

        let long_note = "a".repeat(MAX_VOCABULARY_NOTE_CHARS + 1);
        let problem = vocabulary_note_problem(&long_note).expect("oversized note must be refused");
        assert!(problem.contains("too long") && problem.contains("limit"), "{problem}");
        assert!(vocabulary_note_problem(&"a".repeat(MAX_VOCABULARY_NOTE_CHARS)).is_none());
        let text = format!(r#"{{"schema":"scarpa.settings/1","speech":{{"vocabulary_note":"{long_note}"}}}}"#);
        let err = parse_settings(&text).unwrap_err();
        assert!(err.contains("vocabulary note is too long"), "{err}");
        let long_field = format!(r#"{{"schema":"scarpa.settings/1","speech":{{"model_id":"{}"}}}}"#, "m".repeat(MAX_SETTING_FIELD_CHARS + 1));
        let err = parse_settings(&long_field).unwrap_err();
        assert!(err.contains("model_id is too long"), "{err}");
        let mut s = Settings::default();
        s.speech.vocabulary_note = long_note;
        let err = save_settings(&path, &s).unwrap_err();
        assert!(err.contains("too long"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_download_blocking_writes_marker_then_kills_slow_child_after_grace() {
        let dir = temp_dir("speech-cancel");
        let script = cancel_script(&dir.join("cancel.id"));
        let exe = write_script(&dir, &script);
        let models_dir = dir.join("models");
        let handle = spawn_download(&exe, &models_dir, "qwen3-asr-0.6b").unwrap();
        // Wait until the script is actually running and emitted its progress line.
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut saw_progress = false;
        while Instant::now() < deadline && !saw_progress {
            match handle.events.recv_timeout(Duration::from_millis(200)) {
                Ok(DownloadMessage::Progress(p)) => saw_progress = p.downloaded == 10,
                Ok(DownloadMessage::Finished { .. }) => break,
                Err(_) => {}
            }
        }
        assert!(saw_progress, "mock download should start and emit progress");
        assert!(active_model(&list_models(&exe, &models_dir).unwrap()).is_none());
        handle.cancel.store(true, Ordering::Relaxed);
        let outcome = cancel_download_blocking(&exe, &models_dir, "qwen3-asr-0.6b", &handle.child, Duration::from_millis(200));
        assert_eq!(outcome.cleanup, Ok(()));
        assert!(!outcome.exited_on_own, "slow mock ignores the marker and is killed after the grace period");
        assert_eq!(std::fs::read_to_string(dir.join("cancel.id")).unwrap().trim(), "qwen3-asr-0.6b");
        // The reader thread reports a cancelled finish once the child handle is gone.
        let mut cancelled_finish = false;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && !cancelled_finish {
            match handle.events.recv_timeout(Duration::from_millis(200)) {
                Ok(DownloadMessage::Finished { success, cancelled, .. }) => {
                    assert!(!success);
                    cancelled_finish = cancelled;
                }
                Ok(DownloadMessage::Progress(_)) => {}
                Err(_) => {}
            }
        }
        assert!(cancelled_finish, "reader thread should report cancelled finish");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_present_false_marks_installed_active_model_unavailable_and_snapshot_reconciles() {
        // Real CLI list shape: manifest installed + active, but file missing or size-mismatched
        // (file_present:false). It must never count as installed/active usable.
        let list = r#"{
          "active":"moonshine-tiny",
          "models":[
            {"id":"moonshine-tiny","name":"Moonshine Tiny","engine":"transcribe.cpp","languages":["en"],"size_bytes":7,"installed":true,"file_present":false,"active":true,"installed_path":"C:/models/moonshine.bin"},
            {"id":"parakeet-unified-en-0.6b","name":"Parakeet","size_bytes":100,"installed":true,"file_present":true,"active":false,"path":"C:/models/parakeet.gguf"},
            {"id":"legacy-entry","name":"Legacy contract entry","size_bytes":50,"installed":true,"active":false},
            {"id":"not-installed","name":"Not installed but flag true","size_bytes":25,"installed":false,"file_present":true,"active":false}
          ]
        }"#;
        let mut models = parse_models_json(list).unwrap();
        let moon = &models[0];
        assert!(moon.installed && !moon.file_present && moon.active, "raw flags are parsed honestly");
        assert!(!moon.is_usable() && moon.file_unavailable(), "file_present:false is not usable");
        assert!(models[1].is_usable() && !models[1].file_unavailable());
        assert!(models[2].file_present && models[2].is_usable(), "legacy contract shape without file_present treats installed as present");
        assert!(models[3].file_present && !models[3].is_usable(), "installed:false + file_present:true is not usable");

        // Active-model state requires installed + file_present; SelectedUnavailable warning triggers.
        assert!(active_model(&models).is_none(), "file_present:false active flag must not count as active");
        let problem = selected_model_problem(&models, "moonshine-tiny").expect("missing/size-mismatch selected problem");
        assert!(
            problem.contains("file is missing") && problem.contains("size does not match") && problem.contains("file_present:false"),
            "{problem}"
        );
        let summary = active_model_summary(&models, "moonshine-tiny", &SpeechStatusInfo::default());
        assert!(!summary.ok && summary.warning, "{summary:?}");
        assert!(matches!(summary.state, ModelActiveState::SelectedUnavailable { .. }));
        assert!(summary.text.contains("Selected model unavailable") && summary.text.contains("moonshine-tiny"), "{}", summary.text);
        assert!(!row_is_active(&models[0], "moonshine-tiny", Some("moonshine-tiny")));
        assert!(row_is_active(&models[1], "parakeet-unified-en-0.6b", Some("parakeet-unified-en-0.6b")));
        let none = active_model_summary(&models, "", &SpeechStatusInfo::default());
        assert!(!none.ok && none.warning, "{none:?}");
        assert!(none.text.contains("file is missing or size-mismatched"), "{}", none.text);

        // Real `models status --json` with a missing/size-mismatched active file: active id kept,
        // active_path null, active_problem typed, installed[].file_present false, recorded size.
        let status_text = r#"{
          "schema":"scarpa.models.status/1","models_dir":"C:/models",
          "active":"whisper-small","active_path":null,
          "active_problem":"installed model size is 3 bytes, manifest records 466000000 bytes; verify or re-download",
          "disk_used_bytes":1234,
          "installed":[
            {"id":"whisper-small","file":"w.bin","path":"C:/models/w.bin","size_bytes":466000000,"active":true,"in_catalog":true,"file_present":false},
            {"id":"parakeet-unified-en-0.6b","file":"p.gguf","path":"C:/models/p.gguf","size_bytes":100,"active":false,"in_catalog":true,"file_present":true}
          ],
          "in_progress":[],"orphan_files":[]
        }"#;
        let status = parse_status_json(status_text).unwrap();
        assert!(status.active_reported && status.installed_reported);
        assert_eq!(status.active_model.as_deref(), Some("whisper-small"));
        assert!(status.active_path.is_none());
        assert!(status.active_problem.as_deref().unwrap().contains("size"));
        assert_eq!(status.installed_models.len(), 2);
        assert!(!status.installed_models[0].file_present);
        assert_eq!(status.installed_models[0].size_bytes, Some(466_000_000));
        assert!(status.installed_models[0].active && status.installed_models[0].in_catalog);

        // A stale list that claimed file_present:true is corrected by the status snapshot.
        let stale = r#"[
          {"id":"whisper-small","name":"Whisper Small","size_bytes":466000000,"installed":true,"file_present":true,"active":true},
          {"id":"parakeet-unified-en-0.6b","name":"Parakeet","size_bytes":100,"installed":true,"file_present":true,"active":false},
          {"id":"removed-id","name":"Removed","size_bytes":1,"installed":true,"file_present":true,"active":false}
        ]"#;
        let mut reconciled = parse_models_json(stale).unwrap();
        apply_status_snapshot(&mut reconciled, &status);
        let whisper = &reconciled[0];
        assert!(whisper.installed && !whisper.file_present && whisper.active, "raw CLI active marker kept with file_present:false");
        assert!(!whisper.is_usable() && !row_is_active(whisper, "whisper-small", Some("whisper-small")));
        assert!(active_model(&reconciled).is_none(), "broken active file never counts as active");
        let s_sum = active_model_summary(&reconciled, "whisper-small", &status);
        assert!(!s_sum.ok && s_sum.warning, "{s_sum:?}");
        assert!(matches!(s_sum.state, ModelActiveState::SelectedUnavailable { .. }));
        assert!(!reconciled[2].installed && !reconciled[2].is_usable() && !reconciled[2].active, "entry absent from status installed[] is no longer installed");
        let store = storage_summary(&reconciled, &status);
        assert_eq!((store.installed_count, store.total_count), (1, 3), "broken manifest entries are not counted as installed/usable");
        assert_eq!(store.installed_bytes, 1234);

        // Explicit status active null + installed[] clears stale list active/installed flags.
        let none_status = parse_status_json(r#"{"active":null,"installed":[],"disk_used_bytes":0}"#).unwrap();
        assert!(none_status.active_reported && none_status.installed_reported);
        let mut cleared = parse_models_json(stale).unwrap();
        apply_status_snapshot(&mut cleared, &none_status);
        assert!(cleared.iter().all(|m| !m.active && !m.installed && !m.is_usable()));
        assert_eq!(cli_active_id(&cleared, &none_status), None);

        // Legacy/contract status without active/installed fields leaves list data untouched.
        let legacy_status = parse_status_json(r#"{"installed_bytes":10,"total_bytes":20}"#).unwrap();
        assert!(!legacy_status.active_reported && !legacy_status.installed_reported);
        let mut legacy_models = parse_models_json(stale).unwrap();
        apply_status_snapshot(&mut legacy_models, &legacy_status);
        assert!(legacy_models[0].installed && legacy_models[0].file_present && legacy_models[0].active);
        assert_eq!(cli_active_id(&legacy_models, &legacy_status).as_deref(), Some("whisper-small"));
    }
}
