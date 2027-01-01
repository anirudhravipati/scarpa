//! Built-in examples gallery (`scarpa.gallery/1`), discovery and fallback listing.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::platform::Platform;

pub const GALLERY_SCHEMA: &str = "scarpa.gallery/1";
pub const HONESTY_NOTE: &str =
    "Architect studies are original authored geometry — not copies, surveys or architects' drawings; names indicate nominal manner. UI-0 examples are synthetic test plans.";

#[derive(Clone, Debug, PartialEq)]
pub struct GalleryEntry {
    pub file: String,
    pub source_path: Option<String>,
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub badge: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GalleryManifest {
    pub entries: Vec<GalleryEntry>,
    pub honesty: Option<String>,
}

fn nonempty_str(o: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    o.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn file_stem_title(file: &str) -> String {
    Path::new(file)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(file)
        .to_string()
}

pub fn parse_gallery(text: &str) -> Result<GalleryManifest, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let v: Value = serde_json::from_str(text).map_err(|e| format!("gallery JSON parse failed: {e}"))?;
    let obj = v.as_object().ok_or_else(|| "gallery JSON must be an object".to_string())?;
    let schema = obj
        .get("schema")
        .and_then(Value::as_str)
        .ok_or_else(|| "gallery is missing string field 'schema'".to_string())?;
    if schema != GALLERY_SCHEMA {
        return Err(format!("unsupported gallery schema '{schema}' (expected '{GALLERY_SCHEMA}')"));
    }
    let arr = obj
        .get("examples")
        .and_then(Value::as_array)
        .ok_or_else(|| "gallery is missing array field 'examples'".to_string())?;
    let mut entries = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        let o = item.as_object().ok_or_else(|| format!("gallery entry #{i} must be an object"))?;
        let file = nonempty_str(o, "file").ok_or_else(|| format!("gallery entry #{i} is missing nonempty string 'file'"))?;
        let source_path = nonempty_str(o, "source_path");
        let title = nonempty_str(o, "title").unwrap_or_else(|| file_stem_title(&file));
        entries.push(GalleryEntry {
            file,
            source_path,
            title,
            subtitle: nonempty_str(o, "subtitle").unwrap_or_default(),
            description: nonempty_str(o, "description").unwrap_or_default(),
            badge: nonempty_str(o, "badge").unwrap_or_else(|| "Example".to_string()),
        });
    }
    Ok(GalleryManifest {
        entries,
        honesty: nonempty_str(obj, "honesty"),
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GalleryDiscovery {
    pub entries: Vec<GalleryEntry>,
    pub base_dir: PathBuf,
    pub repo_root: Option<PathBuf>,
    pub manifest_path: Option<PathBuf>,
    pub installed: bool,
    pub honesty: String,
    pub warnings: Vec<String>,
}

impl GalleryDiscovery {
    pub fn resolved_path(&self, entry: &GalleryEntry) -> PathBuf {
        if self.installed {
            return self.base_dir.join(&entry.file);
        }
        if let Some(root) = &self.repo_root {
            if let Some(sp) = &entry.source_path {
                let p = Path::new(sp);
                return if p.is_absolute() { p.to_path_buf() } else { root.join(p) };
            }
        }
        self.base_dir.join(&entry.file)
    }

    pub fn resolve_index(&self, index: usize) -> Option<(&GalleryEntry, PathBuf)> {
        let e = self.entries.get(index)?;
        Some((e, self.resolved_path(e)))
    }
}

fn fallback_entry_for(path: &Path, root_prefix: Option<&Path>) -> GalleryEntry {
    let file = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("example.scarpa")
        .to_string();
    let title = file_stem_title(&file);
    let source_path = root_prefix.map(|root| {
        let rel = path.strip_prefix(root).unwrap_or(path);
        rel.to_string_lossy().replace('\\', "/")
    });
    GalleryEntry {
        file: file.clone(),
        source_path: source_path.clone(),
        title: title.clone(),
        subtitle: source_path.clone().unwrap_or_else(|| "Example plan".to_string()),
        description: format!("Raw example plan found at {}.", source_path.unwrap_or(file)),
        badge: "Example".to_string(),
    }
}

fn collect_scarpa(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("scarpa")).unwrap_or(false))
        .collect();
    paths.sort();
    out.extend(paths);
}

fn fallback_entries(base_dir: &Path, installed: bool, repo_root: Option<&Path>, dev_ui_examples: Option<&Path>, manifest_attempt: &Path, reason: &str, out_warnings: &mut Vec<String>) -> GalleryDiscovery {
    out_warnings.push(format!(
        "examples gallery warning: manifest unavailable at {} ({reason}) — listed raw .scarpa examples instead",
        manifest_attempt.display()
    ));
    let mut paths = Vec::new();
    collect_scarpa(base_dir, &mut paths);
    if !installed {
        let architects = base_dir.join("architects");
        if architects.is_dir() {
            collect_scarpa(&architects, &mut paths);
        }
        if let Some(ui_dir) = dev_ui_examples {
            if ui_dir.is_dir() {
                collect_scarpa(ui_dir, &mut paths);
            }
        }
    }
    let entries: Vec<GalleryEntry> = if installed {
        paths.iter().map(|p| fallback_entry_for(p, None)).collect()
    } else {
        paths
            .iter()
            .map(|p| fallback_entry_for(p, repo_root))
            .collect()
    };
    GalleryDiscovery {
        entries,
        base_dir: base_dir.to_path_buf(),
        repo_root: repo_root.map(Path::to_path_buf),
        manifest_path: None,
        installed,
        honesty: HONESTY_NOTE.to_string(),
        warnings: std::mem::take(out_warnings),
    }
}

fn has_gallery_or_scarpa(dir: &Path) -> bool {
    if dir.join("gallery.json").is_file() {
        return true;
    }
    let mut found = Vec::new();
    collect_scarpa(dir, &mut found);
    !found.is_empty()
}

fn discover_in_dir(base_dir: &Path, installed: bool, repo_root: Option<PathBuf>, dev_ui_examples: Option<&Path>) -> GalleryDiscovery {
    let manifest_path = base_dir.join("gallery.json");
    let mut warnings = Vec::new();
    match std::fs::read_to_string(&manifest_path) {
        Ok(text) => match parse_gallery(&text) {
            Ok(manifest) => GalleryDiscovery {
                entries: manifest.entries,
                base_dir: base_dir.to_path_buf(),
                repo_root,
                manifest_path: Some(manifest_path),
                installed,
                honesty: manifest.honesty.unwrap_or_else(|| HONESTY_NOTE.to_string()),
                warnings,
            },
            Err(e) => fallback_entries(
                base_dir,
                installed,
                repo_root.as_deref(),
                dev_ui_examples,
                &manifest_path,
                &format!("invalid: {e}"),
                &mut warnings,
            ),
        },
        Err(e) => fallback_entries(
            base_dir,
            installed,
            repo_root.as_deref(),
            dev_ui_examples,
            &manifest_path,
            &format!("cannot read: {e}"),
            &mut warnings,
        ),
    }
}

/// Discover examples in an explicit directory (test/capture override or installed bundle).
pub fn discover_examples_in(dir: &Path) -> GalleryDiscovery {
    discover_in_dir(dir, true, None, None)
}

/// Discover examples: installed bundle first (beside exe + macOS `../Resources/examples`),
/// then repo checkout roots, else an honest empty gallery with warning.
pub fn discover_examples(
    platform: Platform,
    env: impl Fn(&str) -> Option<String>,
    exe_path: Option<&Path>,
    roots: &[PathBuf],
) -> GalleryDiscovery {
    if let Some(env_dir) = env("SCARPA_EXAMPLES_DIR").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        let dir = PathBuf::from(env_dir);
        if dir.is_dir() {
            return discover_in_dir(&dir, true, None, None);
        }
    }
    if let Some(exe) = exe_path {
        if let Some(exe_dir) = exe.parent() {
            let bundle = exe_dir.join("examples");
            // Cargo creates an empty target/release/examples dir; only treat a bundle directory
            // as installed examples when it actually has gallery.json or raw .scarpa files.
            if bundle.is_dir() && has_gallery_or_scarpa(&bundle) {
                return discover_in_dir(&bundle, true, None, None);
            }
            if platform == Platform::MacOs {
                if let Some(contents) = exe_dir.parent() {
                    let resources = contents.join("Resources").join("examples");
                    if resources.is_dir() && has_gallery_or_scarpa(&resources) {
                        return discover_in_dir(&resources, true, None, None);
                    }
                }
            }
        }
    }
    // Dev checkout fallback: prefer an ancestor with examples/gallery.json; otherwise an
    // ancestor whose examples tree actually contains .scarpa files (never the generator's
    // `loop/examples/architects` source directory).
    let mut ancestors: Vec<PathBuf> = Vec::new();
    for root in roots {
        for anc in root.ancestors() {
            let p = anc.to_path_buf();
            if !ancestors.contains(&p) {
                ancestors.push(p);
            }
        }
    }
    for anc in &ancestors {
        let examples = anc.join("examples");
        if examples.join("gallery.json").is_file() {
            let ui_examples = anc.join("loop").join("ui").join("examples");
            return discover_in_dir(&examples, false, Some(anc.clone()), Some(&ui_examples));
        }
    }
    for anc in &ancestors {
        let examples = anc.join("examples");
        if !examples.is_dir() {
            continue;
        }
        let ui_examples = anc.join("loop").join("ui").join("examples");
        let mut found = Vec::new();
        collect_scarpa(&examples, &mut found);
        collect_scarpa(&examples.join("architects"), &mut found);
        collect_scarpa(&ui_examples, &mut found);
        if !found.is_empty() {
            return discover_in_dir(&examples, false, Some(anc.clone()), Some(&ui_examples));
        }
    }
    GalleryDiscovery {
        entries: Vec::new(),
        base_dir: PathBuf::new(),
        repo_root: None,
        manifest_path: None,
        installed: false,
        honesty: HONESTY_NOTE.to_string(),
        warnings: vec!["examples gallery warning: not found — no examples directory or gallery.json was found beside the app or in the repository checkout".to_string()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "scarpa-gallery-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn gallery_parse_requires_schema_file_and_accepts_manifest_fields() {
        let text = r#"{
          "schema":"scarpa.gallery/1",
          "honesty":"original geometry",
          "examples":[
            {"file":"a.scarpa","source_path":"examples/architects/a.scarpa","title":"A","subtitle":"Sub","description":"Desc","badge":"Architect study"},
            {"file":"b.scarpa","source_path":"examples/architects/b.scarpa","title":"B"}
          ]
        }"#;
        let m = parse_gallery(text).unwrap();
        assert_eq!(m.honesty.as_deref(), Some("original geometry"));
        assert_eq!(m.entries.len(), 2);
        assert_eq!(m.entries[0].file, "a.scarpa");
        assert_eq!(m.entries[0].source_path.as_deref(), Some("examples/architects/a.scarpa"));
        assert_eq!(m.entries[0].title, "A");
        assert_eq!(m.entries[0].subtitle, "Sub");
        assert_eq!(m.entries[0].description, "Desc");
        assert_eq!(m.entries[0].badge, "Architect study");
        assert_eq!(m.entries[1].subtitle, "");
        assert_eq!(m.entries[1].badge, "Example");
        assert!(parse_gallery("{bad").unwrap_err().contains("parse"));
        assert!(parse_gallery(r#"{"schema":"scarpa.gallery/1","examples":{}}"#).unwrap_err().contains("examples"));
        assert!(parse_gallery(r#"{"schema":"other/1","examples":[]}"#).unwrap_err().contains("schema"));
        assert!(parse_gallery(r#"{"schema":"scarpa.gallery/1","examples":[{"title":"x"}]}"#).unwrap_err().contains("file"));
        let bom = format!("\u{feff}{text}");
        assert_eq!(parse_gallery(&bom).unwrap(), m);
    }

    #[test]
    fn repository_gallery_manifest_lists_nine_examples_with_existing_files_and_honesty() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let text = std::fs::read_to_string(root.join("examples").join("gallery.json")).unwrap();
        let m = parse_gallery(&text).unwrap();
        assert_eq!(m.entries.len(), 9, "six architect studies + three UI-0 examples");
        assert_eq!(m.entries.iter().filter(|e| e.badge == "Architect study").count(), 6);
        assert_eq!(m.entries.iter().filter(|e| e.badge == "UI-0 example").count(), 3);
        assert!(m.honesty.as_deref().unwrap_or("").contains("original authored geometry"));
        assert!(m.honesty.as_deref().unwrap_or("").contains("not copies") || m.honesty.as_deref().unwrap_or("").contains("not surveys"));
        for e in &m.entries {
            let sp = e.source_path.as_deref().expect("source_path present in repo manifest");
            assert!(root.join(sp).is_file(), "example {} source path {} must exist", e.file, sp);
            assert!(!e.title.trim().is_empty() && !e.description.trim().is_empty(), "{} needs title/description", e.file);
        }
        // Discovered from the repo checkout with the manifest (no fallback warning).
        let disc = discover_examples(crate::platform::CURRENT, |_| None, None, &[root]);
        assert_eq!(disc.entries.len(), 9);
        assert!(disc.warnings.is_empty(), "{:?}", disc.warnings);
        assert!(!disc.installed);
        let kahn = disc.entries.iter().find(|e| e.file == "kahn-served-servant-square.scarpa").unwrap();
        assert_eq!(kahn.title, "Kahn — Served / Servant Square");
        assert!(disc.resolved_path(kahn).is_file());
    }

    #[test]
    fn discovery_prefers_bundle_then_macos_resources_then_dev_and_falls_back_honestly() {
        let dir = temp_dir("discovery");
        let exe_dir = dir.join("install");
        let bundle_examples = exe_dir.join("examples");
        std::fs::create_dir_all(&bundle_examples).unwrap();
        std::fs::write(bundle_examples.join("one.scarpa"), b"x").unwrap();
        std::fs::write(
            bundle_examples.join("gallery.json"),
            r#"{"schema":"scarpa.gallery/1","examples":[{"file":"one.scarpa","title":"Bundle One","subtitle":"s","description":"d","badge":"Installed"}]}"#,
        )
        .unwrap();
        let exe = exe_dir.join(crate::platform::CURRENT.exe_file_name("scarpa-ui"));
        let disc = discover_examples(crate::platform::CURRENT, |_| None, Some(&exe), &[dir.clone()]);
        assert!(disc.installed);
        assert_eq!(disc.entries.len(), 1);
        assert_eq!(disc.entries[0].title, "Bundle One");
        assert_eq!(disc.resolve_index(0).unwrap().1, bundle_examples.join("one.scarpa"));

        // macOS bundle Resources/examples.
        let app = dir.join("Scarpa.app");
        let macos = app.join("Contents").join("MacOS");
        let resources = app.join("Contents").join("Resources").join("examples");
        std::fs::create_dir_all(&macos).unwrap();
        std::fs::create_dir_all(&resources).unwrap();
        std::fs::write(resources.join("r.scarpa"), b"x").unwrap();
        std::fs::write(
            resources.join("gallery.json"),
            r#"{"schema":"scarpa.gallery/1","examples":[{"file":"r.scarpa","title":"Resources Example"}]}"#,
        )
        .unwrap();
        let mac_exe = macos.join("scarpa-ui");
        let disc = discover_examples(Platform::MacOs, |_| None, Some(&mac_exe), &[]);
        assert!(disc.installed);
        assert_eq!(disc.entries[0].title, "Resources Example");
        assert_eq!(disc.resolve_index(0).unwrap().1, resources.join("r.scarpa"));

        // Dev checkout fallback resolves source_path against repo root and includes loop/ui examples in fallback.
        let repo = dir.join("repo");
        let examples = repo.join("examples");
        std::fs::create_dir_all(examples.join("architects")).unwrap();
        let ui_examples = repo.join("loop").join("ui").join("examples");
        std::fs::create_dir_all(&ui_examples).unwrap();
        std::fs::write(examples.join("architects").join("dev.scarpa"), b"x").unwrap();
        std::fs::write(ui_examples.join("ui.scarpa"), b"x").unwrap();
        // Missing manifest -> fallback raw listing with typed warning.
        let disc = discover_examples(Platform::Linux, |_| None, None, &[repo.clone()]);
        assert!(!disc.installed);
        assert_eq!(disc.repo_root.as_deref(), Some(repo.as_path()));
        assert_eq!(disc.entries.len(), 2, "{:?}", disc.entries);
        assert!(disc.warnings.iter().any(|w| w.contains("manifest unavailable") && w.contains("raw .scarpa")));
        let paths: Vec<PathBuf> = (0..disc.entries.len()).map(|i| disc.resolve_index(i).unwrap().1).collect();
        assert!(paths.contains(&examples.join("architects").join("dev.scarpa")));
        assert!(paths.contains(&ui_examples.join("ui.scarpa")));

        // Corrupt manifest -> fallback listing, never hides raw examples.
        std::fs::write(examples.join("gallery.json"), b"{not json").unwrap();
        let disc = discover_examples(Platform::Linux, |_| None, None, &[repo.clone()]);
        assert_eq!(disc.entries.len(), 2);
        assert!(disc.warnings.iter().any(|w| w.contains("invalid") && w.contains("raw .scarpa")));
        // Valid manifest resolves source_path relative to repo root.
        std::fs::write(
            examples.join("gallery.json"),
            r#"{"schema":"scarpa.gallery/1","honesty":"keep honesty","examples":[{"file":"dev.scarpa","source_path":"examples/architects/dev.scarpa","title":"Dev Study"}]}"#,
        )
        .unwrap();
        let disc = discover_examples(Platform::Linux, |_| None, None, &[repo.clone()]);
        assert!(disc.warnings.is_empty());
        assert_eq!(disc.honesty, "keep honesty");
        assert_eq!(disc.entries[0].title, "Dev Study");
        assert_eq!(disc.resolve_index(0).unwrap().1, examples.join("architects").join("dev.scarpa"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
