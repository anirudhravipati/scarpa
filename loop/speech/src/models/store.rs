//! Models directory resolution, installed manifest, verification, removal and active
//! selection.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{confine_join, ModelCatalog};
use crate::SpeechError;

pub const MANIFEST_SCHEMA: &str = "scarpa.models/1";
pub const INSTALLED_FILE: &str = "installed.json";

fn default_schema() -> String {
    MANIFEST_SCHEMA.to_string()
}

/// One installed model as recorded in `installed.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledModel {
    pub id: String,
    pub file: String,
    pub sha256: String,
    pub size_bytes: u64,
    /// UTC installation timestamp, `YYYY-MM-DDTHH:MM:SSZ`.
    pub installed_at: String,
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub source_url: String,
}

/// `installed.json` document (schema `scarpa.models/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledManifest {
    #[serde(default = "default_schema")]
    pub schema: String,
    /// Id of the active model (installed + selected), if any.
    #[serde(default)]
    pub active: Option<String>,
    #[serde(default)]
    pub models: BTreeMap<String, InstalledModel>,
}

impl Default for InstalledManifest {
    fn default() -> Self {
        InstalledManifest {
            schema: default_schema(),
            active: None,
            models: BTreeMap::new(),
        }
    }
}

impl InstalledManifest {
    /// Load `<dir>/installed.json`. A missing file is an empty manifest; corrupt JSON or an
    /// unknown schema is a typed error (never silently discarded).
    ///
    /// A single leading UTF-8 byte-order mark (`U+FEFF`, bytes `EF BB BF` — e.g. written by
    /// Windows Notepad or a PowerShell `Out-File`/`Set-Content -Encoding UTF8` editor) is
    /// tolerated and ignored before parsing. Nothing else is relaxed: a BOM elsewhere,
    /// duplicate BOMs, trailing garbage, non-UTF-8 bytes, wrong schema or any other JSON
    /// error stay typed errors. Files written by [`save`](Self::save) never contain a BOM.
    pub fn load(dir: &Path) -> Result<Self, SpeechError> {
        let path = dir.join(INSTALLED_FILE);
        match fs::read_to_string(&path) {
            Ok(text) => {
                let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
                let manifest: InstalledManifest = serde_json::from_str(text).map_err(|e| {
                    SpeechError::model(&path, format!("installed manifest is corrupt: {e}"))
                })?;
                if manifest.schema != MANIFEST_SCHEMA {
                    return Err(SpeechError::model(
                        &path,
                        format!(
                            "unsupported manifest schema {:?} (expected {MANIFEST_SCHEMA:?})",
                            manifest.schema
                        ),
                    ));
                }
                Ok(manifest)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(InstalledManifest::default()),
            Err(e) => Err(SpeechError::io(&path, &e)),
        }
    }

    /// Atomically write `<dir>/installed.json`: write a uniquely named temp sibling in the
    /// same directory, then rename it over the destination (`rename(2)` on Unix,
    /// `MoveFileExW(MOVEFILE_REPLACE_EXISTING)` on Windows via `std::fs::rename`). The old
    /// manifest stays intact if writing or renaming fails; the temp sibling is removed on
    /// failure. Single-writer assumption: callers must not save concurrently from two
    /// processes (no cross-process lock).
    pub fn save(&self, dir: &Path) -> Result<(), SpeechError> {
        fs::create_dir_all(dir).map_err(|e| SpeechError::io(dir, &e))?;
        let path = dir.join(INSTALLED_FILE);
        let tmp = dir.join(format!(
            "{INSTALLED_FILE}.{}.tmp",
            crate::util::random_suffix()
        ));
        let mut doc = self.clone();
        doc.schema = MANIFEST_SCHEMA.to_string();
        let json = serde_json::to_string_pretty(&doc)
            .map_err(|e| SpeechError::Config(format!("cannot serialize installed manifest: {e}")))?;
        if let Err(e) = fs::write(&tmp, json.as_bytes()) {
            let _ = fs::remove_file(&tmp);
            return Err(SpeechError::io(&tmp, &e));
        }
        if let Err(e) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(SpeechError::io(&path, &e));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelsPlatform {
    Windows,
    MacOs,
    Other,
}

fn current_models_platform() -> ModelsPlatform {
    if cfg!(windows) {
        ModelsPlatform::Windows
    } else if cfg!(target_os = "macos") {
        ModelsPlatform::MacOs
    } else {
        ModelsPlatform::Other
    }
}

fn default_models_dir_for(
    platform: ModelsPlatform,
    get_env: &dyn Fn(&str) -> Option<String>,
    temp_dir: &Path,
) -> PathBuf {
    match platform {
        ModelsPlatform::Windows => {
            if let Some(local) = get_env("LOCALAPPDATA") {
                return PathBuf::from(local).join("Scarpa").join("models");
            }
            if let Some(profile) = get_env("USERPROFILE") {
                return PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("Scarpa")
                    .join("models");
            }
            return temp_dir.join("Scarpa").join("models");
        }
        ModelsPlatform::MacOs => {
            if let Some(home) = get_env("HOME") {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("Scarpa")
                    .join("models");
            }
        }
        ModelsPlatform::Other => {}
    }
    if let Some(data) = get_env("XDG_DATA_HOME") {
        return PathBuf::from(data).join("scarpa").join("models");
    }
    if let Some(home) = get_env("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("scarpa")
            .join("models");
    }
    temp_dir.join("scarpa").join("models")
}

/// Default models directory without environment override:
/// - Windows: `%LOCALAPPDATA%\Scarpa\models` (fallback `%USERPROFILE%\AppData\Local\Scarpa\models`,
///   then `<temp>/Scarpa/models`);
/// - macOS: `~/Library/Application Support/Scarpa/models`;
/// - Linux/other: `$XDG_DATA_HOME/scarpa/models` or `$HOME/.local/share/scarpa/models`.
///
/// Falls back to `<temp>/scarpa/models` when the environment variables are missing
/// (documented, deterministic). `SCARPA_MODEL_DIR` always overrides via
/// [`models_dir_from_env`].
pub fn default_models_dir() -> PathBuf {
    let temp = std::env::temp_dir();
    default_models_dir_for(current_models_platform(), &non_empty_env, &temp)
}

/// Models directory honouring `SCARPA_MODEL_DIR`, else [`default_models_dir`].
pub fn models_dir_from_env() -> PathBuf {
    match non_empty_env("SCARPA_MODEL_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => default_models_dir(),
    }
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Format a UNIX timestamp (seconds) as `YYYY-MM-DDTHH:MM:SSZ` (UTC, proleptic Gregorian).
pub fn format_unix_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = y + if m <= 2 { 1 } else { 0 };
    format!(
        "{year:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn utc_now_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_utc(secs)
}

/// Streaming SHA-256 of a file; returns `(lowercase hex, bytes read)`.
pub fn sha256_file(path: &Path) -> Result<(String, u64), SpeechError> {
    let mut file = fs::File::open(path).map_err(|e| SpeechError::io(path, &e))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf).map_err(|e| SpeechError::io(path, &e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    Ok((hex, total))
}

/// Sum of regular file sizes directly inside `dir` (0 when the directory does not exist).
pub fn disk_usage(dir: &Path) -> Result<u64, SpeechError> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(SpeechError::io(dir, &e)),
    };
    let mut total = 0u64;
    for entry in entries {
        let entry = entry.map_err(|e| SpeechError::io(dir, &e))?;
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(SpeechError::io(entry.path(), &e)),
        };
        if meta.is_file() {
            total += meta.len();
        }
    }
    Ok(total)
}

/// Installed models, ordered by id.
pub fn list_installed(dir: &Path) -> Result<Vec<InstalledModel>, SpeechError> {
    let manifest = InstalledManifest::load(dir)?;
    Ok(manifest.models.into_values().collect())
}

fn installed_path(dir: &Path, entry: &InstalledModel) -> Result<PathBuf, SpeechError> {
    confine_join(dir, &entry.file)
}

/// Resolve an installed model id to its file path on disk. Checks the manifest entry, path
/// confinement, that the file exists and that its size matches the manifest (a full SHA-256
/// check is available through [`verify_installed`]).
pub fn resolve_model(id: &str, dir: &Path) -> Result<PathBuf, SpeechError> {
    let manifest = InstalledManifest::load(dir)?;
    let entry = manifest.models.get(id).ok_or_else(|| {
        SpeechError::Config(format!(
            "model {id:?} is not installed in {}; download it with `scarpa-speech models download {id}`",
            dir.display()
        ))
    })?;
    let path = installed_path(dir, entry)?;
    let meta = match fs::metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(SpeechError::model(
                &path,
                "installed model file is missing; re-download it from Preferences or with `scarpa-speech models download`",
            ))
        }
        Err(e) => return Err(SpeechError::io(&path, &e)),
    };
    if !meta.is_file() {
        return Err(SpeechError::model(&path, "installed model path is not a file"));
    }
    if meta.len() != entry.size_bytes {
        return Err(SpeechError::model(
            &path,
            format!(
                "installed model size is {} bytes, manifest records {} bytes; verify or re-download",
                meta.len(),
                entry.size_bytes
            ),
        ));
    }
    Ok(path)
}

/// Resolve the active model (`installed.json` `active` field) to `(id, path)`.
/// Returns `Ok(None)` when no model is active; an active id that is not installed or whose
/// file is missing is a typed error (never a silent fallback to another model).
pub fn resolve_active_model(dir: &Path) -> Result<Option<(String, PathBuf)>, SpeechError> {
    let manifest = InstalledManifest::load(dir)?;
    match manifest.active {
        None => Ok(None),
        Some(id) => {
            let path = resolve_model(&id, dir)?;
            Ok(Some((id, path)))
        }
    }
}

/// Fully verify an installed model: manifest entry exists, file exists, size matches and
/// the file's SHA-256 equals the manifest's recorded hash.
pub fn verify_installed(dir: &Path, id: &str) -> Result<InstalledModel, SpeechError> {
    let manifest = InstalledManifest::load(dir)?;
    let entry = manifest.models.get(id).ok_or_else(|| {
        SpeechError::Config(format!("model {id:?} is not installed in {}", dir.display()))
    })?;
    let path = installed_path(dir, entry)?;
    let meta = fs::metadata(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            SpeechError::model(&path, "installed model file is missing")
        } else {
            SpeechError::io(&path, &e)
        }
    })?;
    if meta.len() != entry.size_bytes {
        return Err(SpeechError::model(
            &path,
            format!(
                "size mismatch: file is {} bytes, manifest records {}",
                meta.len(),
                entry.size_bytes
            ),
        ));
    }
    let (actual, _) = sha256_file(&path)?;
    if actual != entry.sha256 {
        return Err(SpeechError::model(
            &path,
            format!(
                "sha256 mismatch: file is {actual}, manifest records {}",
                entry.sha256
            ),
        ));
    }
    Ok(entry.clone())
}

/// Mark an installed model as the active model (requires the file to exist with the
/// recorded size). Does not verify the SHA-256 (use [`verify_installed`] for that).
pub fn set_active(dir: &Path, id: &str) -> Result<InstalledModel, SpeechError> {
    let mut manifest = InstalledManifest::load(dir)?;
    let entry = manifest.models.get(id).cloned().ok_or_else(|| {
        SpeechError::Config(format!(
            "model {id:?} is not installed in {}; download it before selecting it",
            dir.display()
        ))
    })?;
    let path = installed_path(dir, &entry)?;
    let meta = fs::metadata(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            SpeechError::model(
                &path,
                "installed model file is missing; re-download it before selecting it",
            )
        } else {
            SpeechError::io(&path, &e)
        }
    })?;
    if !meta.is_file() || meta.len() != entry.size_bytes {
        return Err(SpeechError::model(
            &path,
            format!(
                "installed model file is not the recorded {} bytes; verify or re-download",
                entry.size_bytes
            ),
        ));
    }
    manifest.active = Some(id.to_string());
    manifest.save(dir)?;
    Ok(entry)
}

/// Remove an installed model and its manifest entry (also removes any `.part`/`.cancel`
/// siblings). Clears `active` when the removed model was active.
///
/// Order: the manifest is saved atomically first (entry removed, active cleared), then the
/// model file is deleted. If deleting the file fails, the manifest no longer references it
/// and the leftover file is reported as an orphan by `models status` (the error names the
/// path); the manifest is never left pointing at a file this function already deleted.
pub fn remove_installed(dir: &Path, id: &str) -> Result<InstalledModel, SpeechError> {
    let mut manifest = InstalledManifest::load(dir)?;
    let entry = manifest.models.remove(id).ok_or_else(|| {
        SpeechError::Config(format!("model {id:?} is not installed in {}", dir.display()))
    })?;
    let path = installed_path(dir, &entry)?;
    if manifest.active.as_deref() == Some(id) {
        manifest.active = None;
    }
    if let Err(e) = manifest.save(dir) {
        // Nothing on disk changed yet; restore the in-memory entry for the error path.
        manifest.models.insert(id.to_string(), entry);
        return Err(e);
    }
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(SpeechError::io_reason(
                &path,
                format!(
                    "manifest entry removed, but the model file could not be deleted (left as an orphan): {e}"
                ),
            ));
        }
    }
    for suffix in ["part", "cancel"] {
        let sibling = dir.join(format!("{}.{suffix}", entry.file));
        let _ = fs::remove_file(sibling);
    }
    Ok(entry)
}

/// Catalog + installed state for one model id (used by CLI `models list`/`status`).
pub fn catalog_entry_or_error<'a>(
    catalog: &'a ModelCatalog,
    id: &str,
) -> Result<&'a crate::models::ModelEntry, SpeechError> {
    catalog.get(id).ok_or_else(|| {
        SpeechError::Config(format!(
            "unknown model id {id:?}; run `scarpa-speech models list` to see the catalog"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (*v).to_string())
        }
    }

    #[test]
    fn models_dir_windows_uses_localappdata_then_userprofile_then_temp() {
        let temp = Path::new("T:/tmp");
        let local = default_models_dir_for(
            ModelsPlatform::Windows,
            &env_of(&[("LOCALAPPDATA", "C:/Users/a/AppData/Local"), ("USERPROFILE", "C:/Users/a")]),
            temp,
        );
        assert_eq!(
            local,
            PathBuf::from("C:/Users/a/AppData/Local").join("Scarpa").join("models")
        );
        let profile = default_models_dir_for(
            ModelsPlatform::Windows,
            &env_of(&[("USERPROFILE", "C:/Users/a")]),
            temp,
        );
        assert_eq!(
            profile,
            PathBuf::from("C:/Users/a").join("AppData").join("Local").join("Scarpa").join("models")
        );
        let fallback = default_models_dir_for(ModelsPlatform::Windows, &env_of(&[]), temp);
        assert_eq!(fallback, temp.join("Scarpa").join("models"));
    }

    #[test]
    fn models_dir_macos_uses_application_support_before_xdg() {
        let temp = Path::new("/tmp");
        let mac = default_models_dir_for(
            ModelsPlatform::MacOs,
            &env_of(&[
                ("HOME", "/Users/a"),
                ("XDG_DATA_HOME", "/Users/a/xdg"),
            ]),
            temp,
        );
        assert_eq!(
            mac,
            PathBuf::from("/Users/a")
                .join("Library")
                .join("Application Support")
                .join("Scarpa")
                .join("models")
        );
        // Without HOME the deterministic XDG/temp fallback still applies.
        let xdg = default_models_dir_for(
            ModelsPlatform::MacOs,
            &env_of(&[("XDG_DATA_HOME", "/x")]),
            temp,
        );
        assert_eq!(xdg, PathBuf::from("/x").join("scarpa").join("models"));
        let fallback = default_models_dir_for(ModelsPlatform::MacOs, &env_of(&[]), temp);
        assert_eq!(fallback, temp.join("scarpa").join("models"));
    }

    #[test]
    fn models_dir_linux_uses_xdg_data_home_then_home_then_temp() {
        let temp = Path::new("/tmp");
        let xdg = default_models_dir_for(
            ModelsPlatform::Other,
            &env_of(&[("XDG_DATA_HOME", "/x"), ("HOME", "/home/a")]),
            temp,
        );
        assert_eq!(xdg, PathBuf::from("/x").join("scarpa").join("models"));
        let home = default_models_dir_for(
            ModelsPlatform::Other,
            &env_of(&[("HOME", "/home/a")]),
            temp,
        );
        assert_eq!(
            home,
            PathBuf::from("/home/a")
                .join(".local")
                .join("share")
                .join("scarpa")
                .join("models")
        );
        let fallback = default_models_dir_for(ModelsPlatform::Other, &env_of(&[]), temp);
        assert_eq!(fallback, temp.join("scarpa").join("models"));
    }
}
