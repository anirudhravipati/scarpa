//! Transport to the Blood core through `build/scarpa-loop.exe`.
//!
//! UI-0 uses process-per-action (catalog → exec → export-json → report) behind this
//! small client; the long-lived CoreClient trait from the gpui research can replace its
//! internals without touching the shell. Every edit is an envelope `scarpa.command/1`
//! with actor `{kind:"human", id:"scarpa-ui"}`, commit mode, staged in a temp file and
//! swapped in atomically. Missing commands (a backend build older than the UI) are
//! refused with a typed "not available in this scarpa-loop build" message, never a
//! fake success.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

pub const ACTOR_KIND: &str = "human";
pub const ACTOR_ID: &str = "scarpa-ui";
pub const UI_COMMAND_VERSION: i64 = 1;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegisterCounts {
    pub facts: u64,
    pub derived: u64,
    pub estimates: u64,
    pub proposed: u64,
    pub not_claimed: String,
}

impl RegisterCounts {
    pub fn chip(&self) -> String {
        format!("FACTS {} · DERIVED {} · EST {} · PROP {}", self.facts, self.derived, self.estimates, self.proposed)
    }

    /// Binding register wording with every term spelled out; `not claimed` shows the
    /// number of clauses (full text in `full_line()` and the register popover).
    pub fn chip_full(&self) -> String {
        let clauses = self.not_claimed.split(',').filter(|s| !s.trim().is_empty()).count();
        format!(
            "FACTS {} · DERIVED {} · ESTIMATES {} · PROPOSED {} · not claimed: {}",
            self.facts, self.derived, self.estimates, self.proposed, clauses
        )
    }

    pub fn full_line(&self) -> String {
        format!(
            "FACTS {} / DERIVED {} / ESTIMATES {} / PROPOSED {} / not claimed: {}",
            self.facts, self.derived, self.estimates, self.proposed, self.not_claimed
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReportLayer {
    pub name: String,
    pub entities: usize,
    pub visible: bool,
    pub locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub plan_name: String,
    pub paper_w_um: i64,
    pub paper_h_um: i64,
    pub total: usize,
    pub confirmed: usize,
    pub proposed: usize,
    pub kinds: BTreeMap<String, usize>,
    pub layers: Vec<ReportLayer>,
    pub intersections: usize,
    pub register: RegisterCounts,
    pub raw: String,
}

#[derive(Clone, Debug, Default)]
pub struct ChainOutcome {
    pub bytes: Vec<u8>,
    pub affected_ids: Vec<String>,
    pub entity_id: Option<String>,
    pub register: Option<String>,
    pub warnings: Vec<String>,
}

pub struct CoreClient {
    pub exe: PathBuf,
    pub work_dir: PathBuf,
    catalog: BTreeMap<String, i64>,
    seq: u64,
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

/// Locate `scarpa-loop.exe`: `SCARPA_LOOP_EXE`, then `build/` beside the working
/// directory / executable, then the repository path at compile time.
pub fn locate_core() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("SCARPA_LOOP_EXE") {
        let pb = PathBuf::from(&p);
        if pb.is_file() {
            return Ok(pb);
        }
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        roots.push(exe);
    }
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    for root in roots {
        for anc in root.ancestors() {
            let cand = anc.join("build").join("scarpa-loop.exe");
            if cand.is_file() {
                return cand.canonicalize().or(Ok(cand));
            }
            let cand2 = anc.join("scarpa-loop.exe");
            if cand2.is_file() {
                return Ok(cand2);
            }
        }
    }
    Err("scarpa-loop.exe not found — build the Blood core or set SCARPA_LOOP_EXE".into())
}

fn write_text(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text.as_bytes()).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

pub fn strip_error_prefix(raw: &str) -> String {
    for line in raw.lines().rev() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if let Some(rest) = l.strip_prefix("scarpa-loop: ") {
            return rest.trim().to_string();
        }
        if l.starts_with("scarpa-loop for ") {
            if let Some(i) = l.find(": ") {
                return l[i + 2..].trim().to_string();
            }
        }
        return l.to_string();
    }
    "command failed without an error message".into()
}

/// Status word shown in the Error Inbox. Never hides an unsupported or skipped item behind "error".
pub fn status_word(message: &str) -> &'static str {
    let m = message.to_ascii_lowercase();
    if m.contains("not available in this") || m.contains("unsupported") {
        "unsupported"
    } else if m.contains("warning") || m.contains("render stderr") {
        "warning"
    } else if m.contains("skipped") {
        "skipped"
    } else if m.contains("not claimed") {
        "not claimed"
    } else {
        "failed"
    }
}

/// Entity ids mentioned in an error message (`e12`, `entity 'e9'`, ...).
pub fn affected_ids_from_message(message: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = message.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'e' && (i == 0 || !(bytes[i - 1] as char).is_ascii_alphanumeric()) && bytes[i + 1].is_ascii_digit() {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            let id = message[i..j].to_string();
            if !out.contains(&id) {
                out.push(id);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out.truncate(6);
    out
}

pub fn parse_register(line: &str) -> RegisterCounts {
    let mut r = RegisterCounts::default();
    let mut not_claimed = String::new();
    for part in line.trim().split(" / ") {
        let p = part.trim().trim_start_matches("register ").trim();
        if let Some(nc) = p.strip_prefix("not claimed:") {
            not_claimed = nc.trim().to_string();
            continue;
        }
        let mut it = p.split_whitespace();
        let key = it.next().unwrap_or("");
        let val: u64 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        match key {
            "FACTS" => r.facts = val,
            "DERIVED" => r.derived = val,
            "ESTIMATES" => r.estimates = val,
            "PROPOSED" => r.proposed = val,
            _ => {}
        }
    }
    r.not_claimed = not_claimed;
    r
}

/// Parse `scarpa-loop report` text. Only the header, layer, intersection and register
/// lines are interpreted; the rest is kept verbatim in `raw`.
pub fn parse_report(text: &str) -> Report {
    let mut r = Report { raw: text.to_string(), ..Default::default() };
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("plan ") {
            r.plan_name = rest.trim().to_string();
        } else if let Some(rest) = l.strip_prefix("paper ") {
            let mut it = rest.split_whitespace();
            r.paper_w_um = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            r.paper_h_um = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        } else if let Some(rest) = l.strip_prefix("entities ") {
            for tok in rest.split_whitespace() {
                if let Some((k, v)) = tok.split_once('=') {
                    let n: usize = v.parse().unwrap_or(0);
                    match k {
                        "total" => r.total = n,
                        "confirmed" => r.confirmed = n,
                        "proposed" => r.proposed = n,
                        "lines" => { r.kinds.insert("line".into(), n); }
                        "polylines" => { r.kinds.insert("polyline".into(), n); }
                        "arcs" => { r.kinds.insert("arc".into(), n); }
                        "circles" => { r.kinds.insert("circle".into(), n); }
                        "ellipses" => { r.kinds.insert("ellipse".into(), n); }
                        "splines" => { r.kinds.insert("spline".into(), n); }
                        "texts" => { r.kinds.insert("text".into(), n); }
                        _ => {}
                    }
                }
            }
        } else if let Some(rest) = l.strip_prefix("layer ") {
            let mut it = rest.split_whitespace();
            let name = it.next().unwrap_or("").to_string();
            let mut rl = ReportLayer { name, ..Default::default() };
            for tok in it {
                if let Some((k, v)) = tok.split_once('=') {
                    match k {
                        "entities" => rl.entities = v.parse().unwrap_or(0),
                        "visible" => rl.visible = v == "true",
                        "locked" => rl.locked = v == "true",
                        _ => {}
                    }
                }
            }
            r.layers.push(rl);
        } else if let Some(rest) = l.strip_prefix("intersections ") {
            r.intersections = rest.trim().parse().unwrap_or(0);
        } else if l.starts_with("register ") {
            r.register = parse_register(l);
        }
    }
    r
}

impl CoreClient {
    pub fn new(exe: PathBuf) -> Self {
        // Unique per client so parallel headless tests (and multiple shells) never share a working copy.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let work_dir = std::env::temp_dir().join(format!("scarpa-ui-{}-{}", std::process::id(), n));
        Self { exe, work_dir, catalog: BTreeMap::new(), seq: 0 }
    }

    pub fn ensure_work_dir(&self) -> Result<(), String> {
        fs::create_dir_all(&self.work_dir).map_err(|e| format!("cannot create {}: {e}", self.work_dir.display()))
    }

    pub fn work_plan(&self) -> PathBuf {
        self.work_dir.join("working.scarpa")
    }

    fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    pub fn run(&self, args: &[String]) -> Result<(bool, String, String), String> {
        let mut cmd = Command::new(&self.exe);
        cmd.args(args);
        no_window(&mut cmd);
        let out = cmd.output().map_err(|e| format!("cannot run {}: {e}", self.exe.display()))?;
        Ok((
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        ))
    }

    /// Load `scarpa-loop commands --json`; stores name → version for envelopes.
    pub fn load_catalog(&mut self) -> Result<usize, String> {
        let (ok, stdout, stderr) = self.run(&["commands".into(), "--json".into()])?;
        if !ok {
            return Err(strip_error_prefix(&stderr));
        }
        let v: Value = serde_json::from_str(&stdout).map_err(|e| format!("commands catalog JSON: {e}"))?;
        let arr = v.as_array().ok_or_else(|| "commands catalog is not a JSON array".to_string())?;
        self.catalog.clear();
        for item in arr {
            if let Some(name) = item.get("name").and_then(|n| n.as_str()) {
                let version = item.get("version").and_then(|x| x.as_i64()).unwrap_or(UI_COMMAND_VERSION);
                self.catalog.insert(name.to_string(), version);
            }
        }
        Ok(self.catalog.len())
    }

    pub fn catalog_len(&self) -> usize {
        self.catalog.len()
    }

    pub fn supports(&self, name: &str) -> bool {
        self.catalog.contains_key(name)
    }

    pub fn missing_message(&self, name: &str) -> String {
        format!(
            "{name} is not available in this scarpa-loop build (command catalog has {} entries). Nothing was changed — rebuild build/scarpa-loop.exe from loop/src.",
            self.catalog.len()
        )
    }

    pub fn import_blank(&mut self, out: &Path) -> Result<(), String> {
        self.ensure_work_dir()?;
        let seq = self.next_seq();
        let sensed_path = self.work_dir.join(format!("blank-{seq}.sensed.json"));
        let sensed = json!({
            "schema": "scarpa.sensed/1",
            "source": {"kind": "synthetic", "name": "blank", "sha256": "0000000000000000000000000000000000000000000000000000000000000000"},
            "paper": {"width_um": 420000, "height_um": 297000, "calibration": "unclaimed", "note": "blank A3 plan created by scarpa-ui"},
            "entities": []
        });
        write_text(&sensed_path, &sensed.to_string())?;
        let (ok, _stdout, stderr) = self.run(&[
            "import-sensed".into(),
            sensed_path.to_string_lossy().to_string(),
            out.to_string_lossy().to_string(),
        ])?;
        let _ = fs::remove_file(&sensed_path);
        if !ok {
            return Err(strip_error_prefix(&stderr));
        }
        Ok(())
    }

    pub fn export_plan_text(&mut self, plan: &Path) -> Result<String, String> {
        self.ensure_work_dir()?;
        let seq = self.next_seq();
        let out = self.work_dir.join(format!("export-{seq}.json"));
        let _ = fs::remove_file(&out);
        let (ok, _stdout, stderr) = self.run(&[
            "export-json".into(),
            plan.to_string_lossy().to_string(),
            out.to_string_lossy().to_string(),
        ])?;
        if !ok {
            let _ = fs::remove_file(&out);
            return Err(strip_error_prefix(&stderr));
        }
        let text = fs::read_to_string(&out).map_err(|e| format!("cannot read export: {e}"))?;
        let _ = fs::remove_file(&out);
        Ok(text)
    }

    pub fn report(&mut self, plan: &Path) -> Result<Report, String> {
        let (ok, stdout, stderr) = self.run(&["report".into(), plan.to_string_lossy().to_string()])?;
        if !ok {
            return Err(strip_error_prefix(&stderr));
        }
        Ok(parse_report(&stdout))
    }

    pub fn render_svg(&mut self, plan: &Path, out_svg: &Path) -> Result<(), String> {
        let (ok, _stdout, stderr) = self.run(&[
            "render".into(),
            plan.to_string_lossy().to_string(),
            out_svg.to_string_lossy().to_string(),
        ])?;
        if !ok {
            return Err(strip_error_prefix(&stderr));
        }
        Ok(())
    }

    /// Execute one or more envelope commands atomically by chaining staged files.
    /// Nothing replaces the working plan until every command succeeds.
    pub fn exec_chain(&mut self, start_plan: &Path, cmds: &[(String, Value)]) -> Result<ChainOutcome, String> {
        if cmds.is_empty() {
            return Err("no command to execute".into());
        }
        for (name, _) in cmds {
            if !self.supports(name) {
                return Err(self.missing_message(name));
            }
        }
        self.ensure_work_dir()?;
        let mut current = start_plan.to_path_buf();
        let mut temp_files: Vec<PathBuf> = Vec::new();
        let mut affected: Vec<String> = Vec::new();
        let mut entity_id: Option<String> = None;
        let mut register: Option<String> = None;
        let mut warnings: Vec<String> = Vec::new();
        let mut final_step: Option<PathBuf> = None;

        let result = (|| -> Result<Vec<u8>, String> {
            for (name, args) in cmds {
                let seq = self.next_seq();
                let version = *self.catalog.get(name).unwrap_or(&UI_COMMAND_VERSION);
                let cmd_path = self.work_dir.join(format!("cmd-{seq}.json"));
                let out_path = self.work_dir.join(format!("step-{seq}.scarpa"));
                temp_files.push(cmd_path.clone());
                temp_files.push(out_path.clone());
                let envelope = json!({
                    "schema": "scarpa.command/1",
                    "actor": {"kind": ACTOR_KIND, "id": ACTOR_ID},
                    "mode": "commit",
                    "name": name,
                    "version": version,
                    "args": args,
                });
                write_text(&cmd_path, &envelope.to_string())?;
                let (ok, stdout, stderr) = self.run(&[
                    "exec".into(),
                    current.to_string_lossy().to_string(),
                    cmd_path.to_string_lossy().to_string(),
                    "--out".into(),
                    out_path.to_string_lossy().to_string(),
                ])?;
                if !ok {
                    let _ = fs::remove_file(&out_path);
                    return Err(strip_error_prefix(&stderr));
                }
                if !stderr.trim().is_empty() {
                    warnings.push(strip_error_prefix(&stderr));
                }
                let res: Value = serde_json::from_str(&stdout).map_err(|e| format!("exec result JSON: {e}"))?;
                if let Some(ids) = res.pointer("/change/affected_ids").and_then(|v| v.as_array()) {
                    for id in ids {
                        if let Some(s) = id.as_str() {
                            if !affected.contains(&s.to_string()) {
                                affected.push(s.to_string());
                            }
                        }
                    }
                }
                if let Some(eid) = res.pointer("/result/entity_id").and_then(|v| v.as_str()) {
                    if !affected.iter().any(|x| x == eid) {
                        affected.push(eid.to_string());
                    }
                    entity_id = Some(eid.to_string());
                }
                if let Some(reg) = res.get("register").and_then(|v| v.as_str()) {
                    register = Some(reg.to_string());
                }
                current = out_path.clone();
                final_step = Some(out_path);
            }
            let final_path = final_step.ok_or_else(|| "no output produced".to_string())?;
            fs::read(&final_path).map_err(|e| format!("cannot read staged plan: {e}"))
        })();

        for p in &temp_files {
            let _ = fs::remove_file(p);
        }
        let bytes = result?;
        Ok(ChainOutcome { bytes, affected_ids: affected, entity_id, register, warnings })
    }

    pub fn cleanup(&self) {
        let _ = fs::remove_dir_all(&self.work_dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "plan scarpa-jointed-threshold\n\
paper 420000 297000\n\
entities total=271 confirmed=271 proposed=0 lines=137 polylines=30 arcs=4 circles=25 ellipses=0 splines=0 texts=75\n\
layer 0 entities=0 visible=true locked=false\n\
layer walls entities=29 visible=true locked=false\n\
layer notes entities=97 visible=true locked=false\n\
intersections 148\n\
register FACTS 0 / DERIVED 399 / ESTIMATES 0 / PROPOSED 0 / not claimed: semantic labels, material properties, code compliance\n";

    #[test]
    fn parses_report_counts_layers_and_register() {
        let r = parse_report(REPORT);
        assert_eq!(r.plan_name, "scarpa-jointed-threshold");
        assert_eq!(r.paper_w_um, 420000);
        assert_eq!(r.paper_h_um, 297000);
        assert_eq!(r.total, 271);
        assert_eq!(r.confirmed, 271);
        assert_eq!(r.proposed, 0);
        assert_eq!(r.kinds.get("lines"), None); // keys are singular
        assert_eq!(r.kinds.get("line"), Some(&137));
        assert_eq!(r.kinds.get("polyline"), Some(&30));
        assert_eq!(r.kinds.get("arc"), Some(&4));
        assert_eq!(r.kinds.get("circle"), Some(&25));
        assert_eq!(r.kinds.get("ellipse"), Some(&0));
        assert_eq!(r.kinds.get("spline"), Some(&0));
        assert_eq!(r.kinds.get("text"), Some(&75));
        assert_eq!(r.layers.len(), 3);
        assert_eq!(r.layers[1].name, "walls");
        assert_eq!(r.layers[1].entities, 29);
        assert_eq!(r.intersections, 148);
        assert_eq!(r.register.facts, 0);
        assert_eq!(r.register.derived, 399);
        assert_eq!(r.register.estimates, 0);
        assert_eq!(r.register.proposed, 0);
        assert_eq!(r.register.not_claimed, "semantic labels, material properties, code compliance");
        assert_eq!(r.register.chip(), "FACTS 0 · DERIVED 399 · EST 0 · PROP 0");
        assert_eq!(r.register.chip_full(), "FACTS 0 · DERIVED 399 · ESTIMATES 0 · PROPOSED 0 · not claimed: 3");
    }

    #[test]
    fn parses_proposed_report_and_empty_not_claimed() {
        let r = parse_report("plan blank\nentities total=1 confirmed=0 proposed=1 lines=1 polylines=0 arcs=0 circles=0 ellipses=0 splines=0 texts=0\nregister FACTS 1 / DERIVED 2 / ESTIMATES 3 / PROPOSED 4 / not claimed: \n");
        assert_eq!(r.proposed, 1);
        assert_eq!(r.confirmed, 0);
        assert_eq!(r.register.proposed, 4);
        assert_eq!(r.register.full_line(), "FACTS 1 / DERIVED 2 / ESTIMATES 3 / PROPOSED 4 / not claimed: ");
        assert_eq!(r.register.chip_full(), "FACTS 1 · DERIVED 2 · ESTIMATES 3 · PROPOSED 4 · not claimed: 0");
    }

    #[test]
    fn error_prefix_and_status_words_are_plain() {
        let raw = "scarpa-loop for C:\\work\\plan.scarpa: drawing.line.create: line e1 has zero length\n";
        assert_eq!(strip_error_prefix(raw), "drawing.line.create: line e1 has zero length");
        assert_eq!(strip_error_prefix("scarpa-loop: unknown command 'foo'\n"), "unknown command 'foo'");
        assert_eq!(status_word("drawing.copy is not available in this scarpa-loop build"), "unsupported");
        assert_eq!(status_word("Unsupported curve offset"), "unsupported");
        assert_eq!(status_word("3 primitives skipped"), "skipped");
        assert_eq!(status_word("layer 'x' not claimed"), "not claimed");
        assert_eq!(status_word("line e1 has zero length"), "failed");
        assert_eq!(status_word("unknown command 'BADCOMMAND' — type HELP for the list"), "failed");
    }

    #[test]
    fn extracts_affected_entity_ids() {
        assert_eq!(affected_ids_from_message("drawing.move: unknown entity e12 on layer walls"), vec!["e12"]);
        assert_eq!(affected_ids_from_message("entity 'e9' is locked; see e9 and e10"), vec!["e9", "e10"]);
        assert!(affected_ids_from_message("no ids here, just 'line' and 'spot 3'").is_empty());
    }

    #[test]
    fn locate_core_finds_the_repo_binary() {
        // Run from the crate dir: ancestors include the repository root with build/scarpa-loop.exe.
        let exe = locate_core().expect("scarpa-loop.exe should be found");
        assert!(exe.is_file(), "{}", exe.display());
        assert!(exe.file_name().unwrap().to_string_lossy().contains("scarpa-loop"));
    }
}
