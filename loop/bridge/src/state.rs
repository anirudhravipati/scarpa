//! `scarpa.phone/1` state snapshot types (mirroring the relay contract) plus bounded
//! builders for plan/register/proposal/transcript fields.
//!
//! The relay validates every field; this module clamps values at the same bounds and
//! exposes [`PhoneState::validate`] for a local self-check before publishing.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use scarpa_agent::loop_cli::LoopCli;
use scarpa_agent::proposals::{Proposal, ProposalState as StoreProposalState};

use crate::error::codes;
use crate::error::{BridgeError, BridgeResult};

pub const PHONE_SCHEMA: &str = "scarpa.phone/1";
pub const PHONE_AUDIO_SCHEMA: &str = "scarpa.phone.audio/1";

// Bounds copied from the relay contract (`loop/relay/src/interface.rs`).
pub const MAX_PROMPT_TEXT_CHARS: usize = 4000;
pub const MAX_INTENT_ID_CHARS: usize = 128;
pub const MAX_TRANSCRIPT_ENTRIES: usize = 100;
pub const MAX_TRANSCRIPT_CHARS: usize = 2000;
pub const MAX_PROPOSALS: usize = 40;
pub const MAX_PROPOSAL_SUMMARY_CHARS: usize = 500;
pub const MAX_AFFECTED_IDS: usize = 32;
pub const MAX_AFFECTED_ID_CHARS: usize = 64;
pub const MAX_REGISTER_ITEMS: usize = 32;
pub const MAX_REGISTER_ITEM_CHARS: usize = 200;
pub const MAX_REGISTER_DELTA_CHARS: usize = 300;
pub const MAX_PLAN_SHEETS: usize = 32;
pub const MAX_PLAN_NAME_CHARS: usize = 120;
pub const MAX_AGENT_FIELD_CHARS: usize = 80;
pub const MAX_ERROR_COUNT: u32 = 1_000_000;

/// Bound is applied to the *relay* transcript/proposal truncation too, so trim or pad.
pub const BRIDGE_MAX_TRANSCRIPT_TURNS: usize = 60;

pub fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlanState {
    pub name: String,
    pub sheets: Vec<String>,
    pub active_space: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    #[default]
    Idle,
    Listening,
    Thinking,
    Proposing,
    Speaking,
}

impl AgentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            AgentStatus::Idle => "idle",
            AgentStatus::Listening => "listening",
            AgentStatus::Thinking => "thinking",
            AgentStatus::Proposing => "proposing",
            AgentStatus::Speaking => "speaking",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AgentState {
    pub id: String,
    pub name: String,
    pub status: AgentStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptRole {
    User,
    Agent,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptEntry {
    pub id: String,
    pub role: TranscriptRole,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub at_seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    Pending,
    Accepted,
    Rejected,
}

impl ProposalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ProposalStatus::Pending => "pending",
            ProposalStatus::Accepted => "accepted",
            ProposalStatus::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalCard {
    pub id: String,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub affected_ids: Vec<String>,
    #[serde(default)]
    pub register_delta: String,
    pub state: ProposalStatus,
    #[serde(default)]
    pub created_seq: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RegisterState {
    pub facts: Vec<String>,
    pub derived: Vec<String>,
    pub estimates: Vec<String>,
    pub proposed: Vec<String>,
    pub not_claimed: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ErrorCounts {
    pub error: u32,
    pub warn: u32,
    pub info: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Calibration {
    Known,
    #[default]
    Unclaimed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CameraState {
    pub sensing: bool,
    pub calibration: Calibration,
    pub device: String,
    pub last_frame_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TtsState {
    pub speaking: bool,
    pub seq: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneState {
    pub schema: String,
    pub seq: u64,
    #[serde(default)]
    pub plan: PlanState,
    #[serde(default)]
    pub agent: AgentState,
    #[serde(default)]
    pub transcript: Vec<TranscriptEntry>,
    #[serde(default)]
    pub proposals: Vec<ProposalCard>,
    #[serde(default)]
    pub register: RegisterState,
    #[serde(default)]
    pub errors: ErrorCounts,
    #[serde(default)]
    pub camera: CameraState,
    #[serde(default)]
    pub tts: TtsState,
}

impl PhoneState {
    /// Local mirror of the relay's `InterfaceState::validate` bounds. Returns a message on
    /// the first violation.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != PHONE_SCHEMA {
            return Err(format!(
                "schema must be {PHONE_SCHEMA:?}, got {:?}",
                self.schema
            ));
        }
        let chars_ok = |s: &str, max: usize, what: &str| -> Result<(), String> {
            if s.chars().count() > max {
                Err(format!("{what} exceeds {max} characters"))
            } else {
                Ok(())
            }
        };
        chars_ok(&self.plan.name, MAX_PLAN_NAME_CHARS, "plan.name")?;
        chars_ok(
            &self.plan.active_space,
            MAX_PLAN_NAME_CHARS,
            "plan.active_space",
        )?;
        if self.plan.sheets.len() > MAX_PLAN_SHEETS {
            return Err(format!(
                "plan.sheets has {} items (max {MAX_PLAN_SHEETS})",
                self.plan.sheets.len()
            ));
        }
        for sheet in &self.plan.sheets {
            chars_ok(sheet, MAX_PLAN_NAME_CHARS, "plan.sheets item")?;
        }
        chars_ok(&self.agent.id, MAX_AGENT_FIELD_CHARS, "agent.id")?;
        chars_ok(&self.agent.name, MAX_AGENT_FIELD_CHARS, "agent.name")?;
        if self.transcript.len() > MAX_TRANSCRIPT_ENTRIES {
            return Err(format!(
                "transcript has {} entries (max {MAX_TRANSCRIPT_ENTRIES})",
                self.transcript.len()
            ));
        }
        for entry in &self.transcript {
            if entry.id.is_empty() || entry.id.chars().count() > 96 {
                return Err("transcript entry id must be 1..=96 characters".to_string());
            }
            chars_ok(&entry.text, MAX_TRANSCRIPT_CHARS, "transcript text")?;
        }
        if self.proposals.len() > MAX_PROPOSALS {
            return Err(format!(
                "proposals has {} entries (max {MAX_PROPOSALS})",
                self.proposals.len()
            ));
        }
        let mut seen: HashSet<&str> = HashSet::new();
        for p in &self.proposals {
            if p.id.is_empty() || p.id.chars().count() > MAX_INTENT_ID_CHARS {
                return Err(format!(
                    "proposal id must be 1..={MAX_INTENT_ID_CHARS} characters"
                ));
            }
            if p.id.chars().any(|c| c.is_control()) {
                return Err("proposal id contains a control character".to_string());
            }
            if !seen.insert(p.id.as_str()) {
                return Err(format!("duplicate proposal id {:?}", p.id));
            }
            chars_ok(&p.agent, MAX_AGENT_FIELD_CHARS, "proposal.agent")?;
            chars_ok(
                &p.summary,
                MAX_PROPOSAL_SUMMARY_CHARS,
                "proposal.summary",
            )?;
            chars_ok(
                &p.register_delta,
                MAX_REGISTER_DELTA_CHARS,
                "proposal.register_delta",
            )?;
            if p.affected_ids.len() > MAX_AFFECTED_IDS {
                return Err(format!(
                    "proposal.affected_ids has {} items (max {MAX_AFFECTED_IDS})",
                    p.affected_ids.len()
                ));
            }
            for id in &p.affected_ids {
                if id.is_empty() || id.chars().count() > MAX_AFFECTED_ID_CHARS {
                    return Err("affected id must be 1..=64 characters".to_string());
                }
            }
        }
        for (name, items) in [
            ("facts", &self.register.facts),
            ("derived", &self.register.derived),
            ("estimates", &self.register.estimates),
            ("proposed", &self.register.proposed),
            ("not_claimed", &self.register.not_claimed),
        ] {
            if items.len() > MAX_REGISTER_ITEMS {
                return Err(format!(
                    "register.{name} has {} items (max {MAX_REGISTER_ITEMS})",
                    items.len()
                ));
            }
            for item in items {
                chars_ok(item, MAX_REGISTER_ITEM_CHARS, &format!("register.{name} item"))?;
            }
        }
        for (name, count) in [
            ("error", self.errors.error),
            ("warn", self.errors.warn),
            ("info", self.errors.info),
        ] {
            if count > MAX_ERROR_COUNT {
                return Err(format!("errors.{name} = {count} exceeds {MAX_ERROR_COUNT}"));
            }
        }
        chars_ok(&self.camera.device, MAX_AGENT_FIELD_CHARS, "camera.device")?;
        Ok(())
    }
}

/// Counts and parsed detail from `scarpa-loop report`'s `register` line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReportRegister {
    pub facts_count: usize,
    pub derived_count: usize,
    pub estimates_count: usize,
    pub proposed_count: usize,
    pub derived_items: Vec<String>,
    pub not_claimed: Vec<String>,
}

/// What the bridge knows about the plan for state publishing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanSnapshot {
    pub name: String,
    pub sheets: Vec<String>,
    pub active_space: String,
    pub report_register: ReportRegister,
}

fn pad_to(items: &mut Vec<String>, target: usize, filler: &str) {
    let bounded_target = target.min(MAX_REGISTER_ITEMS);
    while items.len() < bounded_target {
        items.push(filler.to_string());
    }
    items.truncate(MAX_REGISTER_ITEMS);
    for item in items.iter_mut() {
        *item = truncate_chars(item, MAX_REGISTER_ITEM_CHARS);
    }
}

fn parse_register_counts(line: &str) -> Option<ReportRegister> {
    // FACTS n / DERIVED n / ESTIMATES n / PROPOSED n / not claimed: ...
    let rest = line.trim().strip_prefix("register ")?;
    let mut reg = ReportRegister::default();
    let mut parts = rest.split(" / ");
    for part in parts.by_ref() {
        let p = part.trim();
        if let Some(n) = p.strip_prefix("FACTS ") {
            reg.facts_count = n.trim().parse().ok()?;
        } else if let Some(v) = p.strip_prefix("DERIVED ") {
            reg.derived_count = v.trim().parse().ok()?;
        } else if let Some(v) = p.strip_prefix("ESTIMATES ") {
            reg.estimates_count = v.trim().parse().ok()?;
        } else if let Some(v) = p.strip_prefix("PROPOSED ") {
            reg.proposed_count = v.trim().parse().ok()?;
        } else if let Some(v) = p.strip_prefix("not claimed:") {
            for item in v.split(',') {
                let t = item.trim();
                if !t.is_empty() && reg.not_claimed.len() < MAX_REGISTER_ITEMS {
                    reg.not_claimed.push(truncate_chars(t, MAX_REGISTER_ITEM_CHARS));
                }
            }
        }
    }
    Some(reg)
}

/// Parse `register ...` and the scalar `DERIVED` metric lines from `scarpa-loop report`.
pub fn parse_report(report: &str) -> ReportRegister {
    let mut reg = ReportRegister::default();
    for line in report.lines() {
        let t = line.trim();
        if t.starts_with("register ") {
            if let Some(parsed) = parse_register_counts(t) {
                reg = parsed;
            }
        }
    }
    let mut derived_lines: Vec<String> = Vec::new();
    let mut intersection_lines: Vec<String> = Vec::new();
    for line in report.lines() {
        let t = line.trim();
        if t.starts_with("length_um ")
            || t.starts_with("area_um2 ")
            || t.starts_with("volume_um3 ")
            || t.starts_with("perimeter_um ")
            || t.starts_with("intersections ")
        {
            derived_lines.push(truncate_chars(t, MAX_REGISTER_ITEM_CHARS));
        } else if t.starts_with("intersection ") {
            intersection_lines.push(truncate_chars(t, MAX_REGISTER_ITEM_CHARS));
        }
    }
    // Prefer scalar lines; fill any remaining reported derived count with intersection rows.
    let mut items = derived_lines;
    for l in intersection_lines {
        if items.len() >= reg.derived_count {
            break;
        }
        items.push(l);
    }
    reg.derived_items = items;
    reg
}

/// Read plan name/sheets from `export-json` and register from `report`.
pub fn read_plan_snapshot(
    loop_cli: &LoopCli,
    workspace: &Path,
    plan: &Path,
) -> BridgeResult<PlanSnapshot> {
    let plan_str = plan.display().to_string();
    let export = loop_cli
        .export_json(workspace, plan)
        .map_err(|e| BridgeError::new(codes::PLAN_INVALID, e.message).with_subject(&plan_str))?;
    let report = loop_cli
        .report(plan)
        .map_err(|e| BridgeError::new(codes::PLAN_INVALID, e.message).with_subject(&plan_str))?;
    let name = export
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            plan.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "plan".to_string())
        });
    let mut sheets: Vec<String> = Vec::new();
    if let Some(arr) = export.get("sheets").and_then(|v| v.as_array()) {
        for s in arr {
            let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
            let label = s.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
            let text = if !id.is_empty() && !label.is_empty() && label != id {
                format!("{id} {label}")
            } else if !id.is_empty() {
                id.to_string()
            } else if !label.is_empty() {
                label.to_string()
            } else {
                continue;
            };
            if sheets.len() < MAX_PLAN_SHEETS {
                sheets.push(truncate_chars(&text, MAX_PLAN_NAME_CHARS));
            }
        }
    }
    if sheets.is_empty() {
        // Fallback: `sheet <id> ...` lines from the report.
        for line in report.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("sheet ") {
                if let Some(id) = rest.split_whitespace().next() {
                    if sheets.len() < MAX_PLAN_SHEETS {
                        sheets.push(truncate_chars(id, MAX_PLAN_NAME_CHARS));
                    }
                }
            }
        }
    }
    let report_register = parse_report(&report);
    Ok(PlanSnapshot {
        name: truncate_chars(&name, MAX_PLAN_NAME_CHARS),
        sheets,
        active_space: "model".to_string(),
        report_register,
    })
}

/// Build the phone register from the latest plan report plus pending proposal cards
/// (`PROPOSED` lists the pending proposals awaiting the architect's decision).
pub fn build_register(snapshot: &PlanSnapshot, pending_cards: &[ProposalCard]) -> RegisterState {
    let rr = &snapshot.report_register;
    let mut facts = Vec::new();
    pad_to(
        &mut facts,
        rr.facts_count,
        "fact (counted by scarpa-loop report; item detail not listed)",
    );
    let mut derived: Vec<String> = rr
        .derived_items
        .iter()
        .take(MAX_REGISTER_ITEMS)
        .map(|s| truncate_chars(s, MAX_REGISTER_ITEM_CHARS))
        .collect();
    pad_to(
        &mut derived,
        rr.derived_count,
        "derived (counted by scarpa-loop report; item detail not listed)",
    );
    let mut estimates = Vec::new();
    pad_to(
        &mut estimates,
        rr.estimates_count,
        "estimate (counted by scarpa-loop report; item detail not listed)",
    );
    let mut proposed: Vec<String> = pending_cards
        .iter()
        .take(MAX_REGISTER_ITEMS)
        .map(|p| {
            truncate_chars(
                &format!("{}: {}", p.id, p.summary),
                MAX_REGISTER_ITEM_CHARS,
            )
        })
        .collect();
    if proposed.len() < rr.proposed_count {
        pad_to(
            &mut proposed,
            rr.proposed_count,
            "proposed entity in plan (counted by scarpa-loop report)",
        );
    }
    let mut not_claimed: Vec<String> = rr
        .not_claimed
        .iter()
        .take(MAX_REGISTER_ITEMS)
        .map(|s| truncate_chars(s, MAX_REGISTER_ITEM_CHARS))
        .collect();
    if not_claimed.len() < rr.not_claimed.len() {
        not_claimed.truncate(MAX_REGISTER_ITEMS);
    }
    RegisterState {
        facts,
        derived,
        estimates,
        proposed,
        not_claimed,
    }
}

/// Human-readable proposal summary used for phone cards and edit prompts.
pub fn proposal_summary_text(p: &Proposal) -> String {
    command_group_summary(p)
}

fn command_group_summary(p: &Proposal) -> String {
    let mut groups: Vec<(String, usize)> = Vec::new();
    for c in &p.commands {
        if let Some(entry) = groups.iter_mut().find(|(n, _)| n == &c.name) {
            entry.1 += 1;
        } else {
            groups.push((c.name.clone(), 1));
        }
    }
    let names: Vec<String> = groups
        .into_iter()
        .map(|(n, count)| {
            if count > 1 {
                format!("{n} ×{count}")
            } else {
                n
            }
        })
        .collect();
    let n = p.commands.len();
    if names.is_empty() {
        "No commands".to_string()
    } else {
        format!(
            "Propose {} ({} command{})",
            names.join(", "),
            n,
            if n == 1 { "" } else { "s" }
        )
    }
}

fn register_delta(preview_register: &str, base: &ReportRegister) -> String {
    let Some(preview) = parse_register_counts(&format!("register {preview_register}")) else {
        return truncate_chars(preview_register, MAX_REGISTER_DELTA_CHARS);
    };
    let mut parts: Vec<String> = Vec::new();
    let mut push = |name: &str, before: usize, after: usize| {
        if after != before {
            let diff = after as i64 - before as i64;
            parts.push(format!(
                "{name} {}{}",
                if diff >= 0 { "+" } else { "" },
                diff
            ));
        }
    };
    push("FACTS", base.facts_count, preview.facts_count);
    push("DERIVED", base.derived_count, preview.derived_count);
    push("ESTIMATES", base.estimates_count, preview.estimates_count);
    push("PROPOSED", base.proposed_count, preview.proposed_count);
    truncate_chars(&parts.join(" · "), MAX_REGISTER_DELTA_CHARS)
}

/// Convert stored agent proposals into phone proposal cards: pending first (store order),
/// then recently decided (newest first), bounded to [`MAX_PROPOSALS`].
pub fn build_proposal_cards(
    proposals: &[Proposal],
    base_register: &ReportRegister,
) -> Vec<ProposalCard> {
    let mut pending: Vec<&Proposal> = proposals
        .iter()
        .filter(|p| p.state == StoreProposalState::Pending)
        .collect();
    let mut decided: Vec<&Proposal> = proposals
        .iter()
        .filter(|p| p.state != StoreProposalState::Pending)
        .collect();
    decided.reverse();
    let mut cards: Vec<ProposalCard> =
        Vec::with_capacity(pending.len().saturating_add(decided.len()).min(MAX_PROPOSALS));
    for p in pending.drain(..).chain(decided.drain(..)) {
        if cards.len() >= MAX_PROPOSALS {
            break;
        }
        let summary = command_group_summary(p);
        let affected_ids: Vec<String> = p
            .preview
            .get("affected_ids")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .take(MAX_AFFECTED_IDS)
                    .map(|s| truncate_chars(s, MAX_AFFECTED_ID_CHARS))
                    .collect()
            })
            .unwrap_or_default();
        let preview_register = p
            .preview
            .get("register")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let delta = if preview_register.is_empty() {
            String::new()
        } else {
            register_delta(preview_register, base_register)
        };
        cards.push(ProposalCard {
            id: truncate_chars(&p.id, MAX_INTENT_ID_CHARS),
            agent: truncate_chars(&p.agent_id, MAX_AGENT_FIELD_CHARS),
            summary: truncate_chars(&summary, MAX_PROPOSAL_SUMMARY_CHARS),
            affected_ids,
            register_delta: delta,
            state: match p.state {
                StoreProposalState::Pending => ProposalStatus::Pending,
                StoreProposalState::Accepted => ProposalStatus::Accepted,
                StoreProposalState::Rejected => ProposalStatus::Rejected,
            },
            created_seq: p.seq,
        });
    }
    cards
}

/// Build the loop CLI used for bridge-side plan reports/exports and proposal accepts.
pub fn bridge_loop_cli(loop_exe: &Path) -> LoopCli {
    LoopCli::new(
        loop_exe.to_path_buf(),
        Duration::from_secs(60),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "plan ui0-curves-demo\n\
paper 420000 297000\n\
sheets 1\n\
sheet layout1 entities=0 viewports=1 paper=420000 297000\n\
entities total=12 confirmed=12 proposed=0 lines=0 polylines=2 arcs=0 circles=0 ellipses=2 splines=2 texts=6\n\
length_um e1 299885.347\n\
area_um2 e1 5615137450.129\n\
length_um e2 77373.866\n\
intersections 2\n\
register FACTS 0 / DERIVED 11 / ESTIMATES 0 / PROPOSED 0 / not claimed: semantic labels, material properties, code compliance\n";

    #[test]
    fn parses_report_register_and_derived_items() {
        let reg = parse_report(REPORT);
        assert_eq!(reg.derived_count, 11);
        assert_eq!(reg.facts_count, 0);
        assert_eq!(reg.estimates_count, 0);
        assert_eq!(reg.derived_items.len(), 4);
        assert_eq!(reg.not_claimed.len(), 3);
        assert_eq!(reg.not_claimed[0], "semantic labels");
    }

    #[test]
    fn register_proposed_tracks_pending_cards_and_derived_pads_to_count() {
        let reg = parse_report(REPORT);
        let snapshot = PlanSnapshot {
            name: "p".into(),
            sheets: vec![],
            active_space: "model".into(),
            report_register: reg,
        };
        let card = ProposalCard {
            id: "p-x-1".into(),
            agent: "drafter".into(),
            summary: "Propose drawing.line.create (1 command)".into(),
            affected_ids: vec!["e13".into()],
            register_delta: "DERIVED +1".into(),
            state: ProposalStatus::Pending,
            created_seq: 1,
        };
        let out = build_register(&snapshot, &[card]);
        assert_eq!(out.derived.len(), 11);
        assert_eq!(out.proposed.len(), 1);
        assert!(out.proposed[0].contains("p-x-1"));
        assert_eq!(out.not_claimed.len(), 3);
    }

    #[test]
    fn validation_mirrors_relay_bounds() {
        let mut s = PhoneState {
            schema: PHONE_SCHEMA.into(),
            seq: 1,
            plan: PlanState { name: "x".into(), sheets: vec![], active_space: "model".into() },
            agent: AgentState { id: "drafter".into(), name: "Drafter".into(), status: AgentStatus::Idle },
            transcript: vec![],
            proposals: vec![],
            register: RegisterState::default(),
            errors: ErrorCounts::default(),
            camera: CameraState::default(),
            tts: TtsState::default(),
        };
        assert!(s.validate().is_ok());
        s.proposals.push(ProposalCard {
            id: "bad\u{1}id".into(),
            agent: "a".into(),
            summary: "s".into(),
            affected_ids: vec![],
            register_delta: String::new(),
            state: ProposalStatus::Pending,
            created_seq: 1,
        });
        assert!(s.validate().unwrap_err().contains("control character"));
    }
}
