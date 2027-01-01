//! The desktop bridge engine: relay state publication, intent polling, agent turns,
//! proposal decisions, push-to-talk utterance processing, TTS delivery and audit.

use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use scarpa_agent::audit::AuditLog;
use scarpa_agent::catalog::{resolve_loop_exe, CommandCatalog};
use scarpa_agent::context::SessionContext;
use scarpa_agent::error::{codes as agent_codes, AgentError};
use scarpa_agent::proposals::{ProposalState as StoreProposalState, ProposalStore};
use scarpa_agent::provider::{
    MockProvider, MockScenario, ModelProvider, OpenAiCompatibleProvider,
};
use scarpa_agent::registry::{workspace_registry_options, AgentRegistry};
use scarpa_agent::session::{AgentEvent, AgentSession, SessionConfig};
use scarpa_agent::spec::{AgentSpec, ProviderKind};
use scarpa_speech::{
    chunk_pcm16_16k, CancelToken, DEFAULT_TTS_CHUNK_SAMPLES, TARGET_SAMPLE_RATE,
};
use serde_json::{json, Map, Value};

use crate::audit::BridgeAudit;
use crate::error::{codes, BridgeError, BridgeResult};
use crate::relay::{
    AudioResponse, AudioUtterance, PublishResult, RelayCallError, RelayClient, RelayEvent,
    SayChunk, AUDIO_POLL_LIMIT,
};
use crate::settings::{
    load_settings, resolve_models_dir, resolve_settings_path, Settings, SettingsStatus,
};
use crate::speech::{
    cleanup_transcript, decode_utterance_pcm, effective_tts_enabled, prepare_reply_audio,
    transcribe_pcm, PreparedReplyAudio, SpeechMode, TtsMode,
};
use crate::state::{
    build_proposal_cards, build_register, read_plan_snapshot, truncate_chars, AgentState,
    AgentStatus, ErrorCounts, PhoneState, PlanSnapshot, PlanState, ProposalCard, ProposalStatus,
    TranscriptEntry, TranscriptRole, TtsState, BRIDGE_MAX_TRANSCRIPT_TURNS, MAX_AGENT_FIELD_CHARS,
    MAX_ERROR_COUNT, MAX_PROMPT_TEXT_CHARS, MAX_TRANSCRIPT_CHARS,
    PHONE_SCHEMA,
};

pub const BRIDGE_SESSION_ID: &str = "scarpa-bridge";
pub const MAX_ERROR_ROWS: usize = 200;
pub const MAX_TURN_QUEUE: usize = 16;
pub const MAX_ASR_QUEUE: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderChoice {
    Mock,
    OpenAi,
}

impl ProviderChoice {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mock" => Some(ProviderChoice::Mock),
            "openai" | "openai-compatible" => Some(ProviderChoice::OpenAi),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderChoice::Mock => "mock",
            ProviderChoice::OpenAi => "openai",
        }
    }
}

#[derive(Debug, Clone)]
pub struct BridgeConfig {
    pub plan: PathBuf,
    pub agent_id: String,
    pub relay_url: String,
    pub relay_token: Option<String>,
    pub agents_dirs: Vec<PathBuf>,
    pub provider: Option<ProviderChoice>,
    pub mock_scenario: Option<PathBuf>,
    pub speech_mode: SpeechMode,
    pub tts_mode: TtsMode,
    pub models_dir: Option<PathBuf>,
    pub settings_path: Option<PathBuf>,
    pub workspace: Option<PathBuf>,
    pub approver: String,
    pub max_intents: Option<u64>,
    pub poll_ms: u64,
    pub json_events: bool,
    pub dry_run: bool,
    pub audit_path: Option<PathBuf>,
    pub audit_transcripts: bool,
    pub once: bool,
}

#[derive(Debug, Clone)]
pub struct ErrorRow {
    pub severity: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone)]
struct TurnErr {
    code: String,
    message: String,
    fatal: bool,
}

struct TurnOutcome {
    ok: bool,
    texts: Vec<String>,
    errors: Vec<TurnErr>,
    proposal_ids: Vec<String>,
    stop_reason: String,
    stop_message: Option<String>,
    plan_changed: bool,
}

struct TurnJob {
    spec: AgentSpec,
    prompt: String,
    context: SessionContext,
    plan: PathBuf,
    workspace: PathBuf,
    loop_exe: PathBuf,
    catalog: Arc<CommandCatalog>,
    agent_audit_path: PathBuf,
    proposals_path: PathBuf,
    provider_choice: ProviderChoice,
    mock_scenario: Option<PathBuf>,
}

enum WorkerMsg {
    TurnDone {
        turn_id: u64,
        outcome: Result<TurnOutcome, AgentError>,
    },
    TtsDone {
        generation: u64,
        outcome: BridgeResult<PreparedReplyAudio>,
    },
    AsrDone {
        utterance_id: u64,
        device: String,
        outcome: BridgeResult<scarpa_speech::Transcript>,
    },
}

struct TurnSlot {
    cancel_requested: AtomicBool,
    session_cancel: Mutex<Option<Arc<AtomicBool>>>,
}

impl TurnSlot {
    fn new() -> Self {
        TurnSlot {
            cancel_requested: AtomicBool::new(false),
            session_cancel: Mutex::new(None),
        }
    }
    fn cancel(&self) {
        self.cancel_requested.store(true, Ordering::SeqCst);
        if let Ok(guard) = self.session_cancel.lock() {
            if let Some(flag) = guard.as_ref() {
                flag.store(true, Ordering::SeqCst);
            }
        }
    }
}

struct ActiveTurn {
    turn_id: u64,
    slot: Arc<TurnSlot>,
}

struct ActiveTts {
    generation: u64,
    cancel: CancelToken,
}

struct ActiveAsr {
    #[allow(dead_code)]
    utterance_id: u64,
    cancel: CancelToken,
}

struct AsrJob {
    utterance_id: u64,
    device: String,
    samples: Vec<i16>,
}

pub struct Bridge {
    cfg: BridgeConfig,
    plan: PathBuf,
    workspace: PathBuf,
    loop_exe: PathBuf,
    loop_cli: scarpa_agent::loop_cli::LoopCli,
    catalog: Arc<CommandCatalog>,
    agent_spec: AgentSpec,
    agent_id: String,
    agent_name: String,
    provider_choice: ProviderChoice,
    proposals_path: PathBuf,
    agent_audit_path: PathBuf,
    audit_path: PathBuf,
    settings: Settings,
    settings_status: SettingsStatus,
    settings_path: PathBuf,
    models_dir: PathBuf,
    speech_mode: SpeechMode,
    tts_enabled: bool,
    relay: RelayClient,
    audit: Option<BridgeAudit>,
    audit_error_reported: bool,

    snapshot: PlanSnapshot,
    proposals_cards: Vec<ProposalCard>,
    transcript: VecDeque<TranscriptEntry>,
    next_transcript_id: u64,
    error_rows: VecDeque<ErrorRow>,
    error_counts: ErrorCounts,
    camera: crate::state::CameraState,

    next_state_seq: u64,
    published_seq: Option<u64>,
    dirty: bool,
    initial_published: bool,
    relay_down: bool,
    relay_failures: u32,
    last_relay_protocol_error: Option<String>,
    audio_endpoint_noticed: bool,
    last_success_poll: Instant,
    last_continuity_check: Instant,
    relay_continuity_lost_reported: bool,

    last_event_seq: u64,
    last_audio_id: u64,
    intents_processed: u64,
    stopping: bool,

    listening: bool,
    turn_active: bool,
    turn_counter: u64,
    active_turn: Option<ActiveTurn>,
    turn_queue: VecDeque<String>,

    active_tts: Option<ActiveTts>,
    tts_generation: u64,
    tts_speaking: bool,
    tts_seq: u64,
    tts_until: Option<Instant>,

    active_asr: Option<ActiveAsr>,
    asr_queue: VecDeque<AsrJob>,

    worker_tx: Sender<WorkerMsg>,
    worker_rx: Receiver<WorkerMsg>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

impl Bridge {
    /// Resolve configuration, load settings/plan/agent registry, and prepare initial state.
    /// Does not contact the relay.
    pub fn new(cfg: BridgeConfig) -> BridgeResult<Self> {
        // Plan and workspace paths.
        let plan_raw = cfg.plan.clone();
        if !plan_raw.is_file() {
            return Err(BridgeError::new(
                codes::IO,
                format!("plan file '{}' does not exist", plan_raw.display()),
            )
            .with_subject(plan_raw.display().to_string()));
        }
        let plan = std::fs::canonicalize(&plan_raw).map_err(|e| {
            BridgeError::new(
                codes::IO,
                format!("cannot resolve plan '{}': {e}", plan_raw.display()),
            )
            .with_subject(plan_raw.display().to_string())
        })?;
        let workspace_raw = match &cfg.workspace {
            Some(w) => w.clone(),
            None => plan
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(".")),
        };
        if !workspace_raw.is_dir() {
            return Err(BridgeError::new(
                codes::IO,
                format!(
                    "workspace '{}' is not a directory",
                    workspace_raw.display()
                ),
            )
            .with_subject(workspace_raw.display().to_string()));
        }
        let workspace = std::fs::canonicalize(&workspace_raw).map_err(|e| {
            BridgeError::new(
                codes::IO,
                format!("cannot resolve workspace '{}': {e}", workspace_raw.display()),
            )
            .with_subject(workspace_raw.display().to_string())
        })?;

        // Settings (corrupt/missing -> defaults + typed warning row, never a crash).
        let settings_path = resolve_settings_path(cfg.settings_path.as_deref());
        let loaded = load_settings(&settings_path);
        let settings = loaded.settings;
        let settings_status = loaded.status;
        let models_dir = resolve_models_dir(cfg.models_dir.as_deref(), &settings);
        let tts_enabled = effective_tts_enabled(cfg.tts_mode, cfg.speech_mode, &settings);

        // Relay URL + client.
        let relay = RelayClient::new(&cfg.relay_url, cfg.relay_token.as_deref()).map_err(|e| {
            BridgeError::new(codes::USAGE, e.message()).with_subject("usage")
        })?;
        if cfg.poll_ms == 0 {
            return Err(
                BridgeError::new(codes::USAGE, "--poll-ms must be at least 1")
                    .with_subject("usage"),
            );
        }

        // Agent registry + spec.
        let loop_exe = resolve_loop_exe(None).map_err(|e| {
            BridgeError::new(codes::LOOP_UNAVAILABLE, e.message)
                .with_subject(plan.display().to_string())
        })?;
        let catalog = CommandCatalog::load_from_exe(&loop_exe).map_err(|e| {
            BridgeError::new(codes::LOOP_UNAVAILABLE, e.message)
                .with_subject(loop_exe.display().to_string())
        })?;
        let catalog = Arc::new(catalog);
        let registry_opts = workspace_registry_options(&workspace, &cfg.agents_dirs);
        let registry = AgentRegistry::load(&registry_opts, &catalog).map_err(|e| {
            BridgeError::new(&e.code, e.message).with_subject(workspace.display().to_string())
        })?;
        let spec = registry
            .require(&cfg.agent_id)
            .map_err(|e| {
                BridgeError::new(&e.code, e.message).with_subject(cfg.agent_id.clone())
            })?
            .clone();
        let agent_id = spec.id.clone();
        let agent_name = spec.name.clone();
        let provider_choice = cfg.provider.unwrap_or(match spec.model.provider {
            ProviderKind::Mock => ProviderChoice::Mock,
            ProviderKind::OpenAiCompatible => ProviderChoice::OpenAi,
        });
        if let Some(scenario) = &cfg.mock_scenario {
            if provider_choice != ProviderChoice::Mock {
                return Err(BridgeError::new(
                    codes::USAGE,
                    "--mock-scenario can only be used with the mock provider",
                )
                .with_subject("usage"));
            }
            MockScenario::from_file(scenario).map_err(|e| {
                BridgeError::new(&e.code, e.message).with_subject(scenario.display().to_string())
            })?;
        }

        let loop_cli = crate::state::bridge_loop_cli(&loop_exe);
        let snapshot = read_plan_snapshot(&loop_cli, &workspace, &plan).map_err(|e| {
            e.with_subject(plan.display().to_string())
        })?;
        let proposals_path = workspace.join(".scarpa-agent").join("proposals.json");
        let agent_audit_path = workspace.join(".scarpa-agent").join("audit.jsonl");
        let initial_list = ProposalStore::open(&proposals_path)
            .and_then(|s| s.list())
            .map_err(|e| {
                BridgeError::new(&e.code, e.message)
                    .with_subject(proposals_path.display().to_string())
            })?;
        let proposals_cards = build_proposal_cards(&initial_list, &snapshot.report_register);
        let audit_path = cfg
            .audit_path
            .clone()
            .unwrap_or_else(|| workspace.join(".scarpa-bridge").join("audit.jsonl"));
        let audit = if cfg.dry_run {
            None
        } else {
            Some(BridgeAudit::open(&audit_path, cfg.audit_transcripts)?)
        };
        let (worker_tx, worker_rx) = mpsc::channel();

        let mut bridge = Bridge {
            cfg,
            plan,
            workspace,
            loop_exe,
            loop_cli,
            catalog,
            agent_spec: spec,
            agent_id,
            agent_name,
            provider_choice,
            proposals_path,
            agent_audit_path,
            audit_path,
            settings,
            settings_status,
            settings_path,
            models_dir,
            speech_mode: SpeechMode::Mock,
            tts_enabled,
            relay,
            audit,
            audit_error_reported: false,
            snapshot,
            proposals_cards,
            transcript: VecDeque::new(),
            next_transcript_id: 0,
            error_rows: VecDeque::new(),
            error_counts: ErrorCounts::default(),
            camera: crate::state::CameraState::default(),
            next_state_seq: 1,
            published_seq: None,
            dirty: true,
            initial_published: false,
            relay_down: false,
            relay_failures: 0,
            last_relay_protocol_error: None,
            audio_endpoint_noticed: false,
            last_success_poll: Instant::now(),
            last_continuity_check: Instant::now(),
            relay_continuity_lost_reported: false,
            last_event_seq: 0,
            last_audio_id: 0,
            intents_processed: 0,
            stopping: false,
            listening: false,
            turn_active: false,
            turn_counter: 0,
            active_turn: None,
            turn_queue: VecDeque::new(),
            active_tts: None,
            tts_generation: 0,
            tts_speaking: false,
            tts_seq: 0,
            tts_until: None,
            active_asr: None,
            asr_queue: VecDeque::new(),
            worker_tx,
            worker_rx,
        };
        bridge.speech_mode = bridge.cfg.speech_mode;
        if let Some(warning) = bridge.settings_status.warning() {
            let status_label = match &bridge.settings_status {
                SettingsStatus::Loaded => "loaded",
                SettingsStatus::Missing => "missing",
                SettingsStatus::Corrupt(_) => "corrupt",
            };
            bridge.add_error("warn", "SettingsFallback", &warning);
            bridge.audit(
                "settings_warning",
                json!({
                    "path": bridge.settings_path.display().to_string(),
                    "status": status_label,
                    "message": warning,
                }),
            );
        }
        Ok(bridge)
    }

    pub fn state_snapshot(&self) -> PhoneState {
        self.build_state()
    }

    pub fn config(&self) -> &BridgeConfig {
        &self.cfg
    }

    pub fn audit_path(&self) -> &Path {
        &self.audit_path
    }

    pub fn error_rows(&self) -> Vec<ErrorRow> {
        self.error_rows.iter().cloned().collect()
    }

    pub fn dry_run_summary(&self) -> Value {
        let status = match &self.settings_status {
            SettingsStatus::Loaded => "loaded",
            SettingsStatus::Missing => "missing",
            SettingsStatus::Corrupt(_) => "corrupt",
        };
        json!({
            "schema": "scarpa.bridge.dry-run/1",
            "plan": self.plan.display().to_string(),
            "workspace": self.workspace.display().to_string(),
            "relay_url": self.relay.base(),
            "agent": { "id": self.agent_id, "name": self.agent_name },
            "provider": self.provider_choice.as_str(),
            "speech": self.speech_mode.as_str(),
            "tts_enabled": self.tts_enabled,
            "approver": self.cfg.approver,
            "settings_path": self.settings_path.display().to_string(),
            "settings_status": status,
            "models_dir": self.models_dir.display().to_string(),
            "audit_path": self.audit_path.display().to_string(),
            "proposals_path": self.proposals_path.display().to_string(),
            "error_rows": self.error_rows.iter().map(|r| json!({"severity": r.severity, "code": r.code, "message": r.message})).collect::<Vec<_>>(),
            "state": self.build_state(),
        })
    }

    // ------------------------------------------------------------------
    // Logging / status helpers
    // ------------------------------------------------------------------

    fn emit_event(&mut self, mut value: Value) {
        if !self.cfg.json_events {
            return;
        }
        if let Some(obj) = value.as_object_mut() {
            obj.insert("type".into(), json!("event"));
            obj.entry("at_ms".to_string()).or_insert(json!(now_ms()));
        }
        println!("{}", value);
        let _ = std::io::stdout().flush();
    }

    fn status_line(&self, msg: &str) {
        eprintln!("scarpa-bridge: {msg}");
        let _ = std::io::stderr().flush();
    }

    fn audit(&mut self, event: &str, fields: Value) {
        let res = match self.audit.as_mut() {
            Some(a) => a.log_json(event, fields),
            None => return,
        };
        if let Err(e) = res {
            if !self.audit_error_reported {
                self.audit_error_reported = true;
                self.status_line(&format!("{}: {}", e.code, e.message));
                self.add_error("error", &e.code, &e.message);
            }
        }
    }

    fn include_transcripts(&self) -> bool {
        self.audit
            .as_ref()
            .map(|a| a.include_transcripts())
            .unwrap_or(self.cfg.audit_transcripts)
    }

    /// Add transcript text to an audit field map only when `--audit-transcripts` is on;
    /// otherwise record its character count.
    fn with_text(&self, fields: &mut Map<String, Value>, key: &str, text: &str) {
        if self.include_transcripts() {
            fields.insert(key.to_string(), json!(text));
        } else {
            fields.insert(format!("{key}_chars"), json!(text.chars().count()));
        }
    }

    fn add_error(&mut self, severity: &str, code: &str, message: &str) {
        let row = ErrorRow {
            severity: severity.to_string(),
            code: code.to_string(),
            message: message.to_string(),
        };
        if self.error_rows.len() >= MAX_ERROR_ROWS {
            self.error_rows.pop_front();
        }
        self.error_rows.push_back(row);
        let inc = |v: u32| v.saturating_add(1).min(MAX_ERROR_COUNT);
        match severity {
            "error" => self.error_counts.error = inc(self.error_counts.error),
            "warn" => self.error_counts.warn = inc(self.error_counts.warn),
            _ => self.error_counts.info = inc(self.error_counts.info),
        }
        self.dirty = true;
        self.emit_event(json!({
            "event": "error",
            "severity": severity,
            "code": code,
            "message": message,
        }));
    }

    fn add_transcript(&mut self, role: TranscriptRole, text: &str) {
        let text = truncate_chars(text, MAX_TRANSCRIPT_CHARS);
        if text.is_empty() {
            return;
        }
        self.next_transcript_id = self.next_transcript_id.saturating_add(1);
        let entry = TranscriptEntry {
            id: format!("t-{}", self.next_transcript_id),
            role,
            text,
            at_seq: self.next_state_seq,
        };
        while self.transcript.len() >= BRIDGE_MAX_TRANSCRIPT_TURNS {
            self.transcript.pop_front();
        }
        self.transcript.push_back(entry);
        self.dirty = true;
    }

    fn has_pending_proposals(&self) -> bool {
        self.proposals_cards
            .iter()
            .any(|c| c.state == ProposalStatus::Pending)
    }

    fn compute_status(&self) -> AgentStatus {
        if self.tts_speaking || self.active_tts.is_some() {
            AgentStatus::Speaking
        } else if self.turn_active
            || self.active_turn.is_some()
            || self.active_asr.is_some()
            || !self.turn_queue.is_empty()
            || !self.asr_queue.is_empty()
        {
            AgentStatus::Thinking
        } else if self.listening {
            AgentStatus::Listening
        } else if self.has_pending_proposals() {
            AgentStatus::Proposing
        } else {
            AgentStatus::Idle
        }
    }

    fn build_state(&self) -> PhoneState {
        let pending: Vec<ProposalCard> = self
            .proposals_cards
            .iter()
            .filter(|c| c.state == ProposalStatus::Pending)
            .cloned()
            .collect();
        let register = build_register(&self.snapshot, &pending);
        PhoneState {
            schema: PHONE_SCHEMA.to_string(),
            seq: self.next_state_seq,
            plan: PlanState {
                name: truncate_chars(&self.snapshot.name, crate::state::MAX_PLAN_NAME_CHARS),
                sheets: self
                    .snapshot
                    .sheets
                    .iter()
                    .take(crate::state::MAX_PLAN_SHEETS)
                    .map(|s| truncate_chars(s, crate::state::MAX_PLAN_NAME_CHARS))
                    .collect(),
                active_space: truncate_chars(
                    &self.snapshot.active_space,
                    crate::state::MAX_PLAN_NAME_CHARS,
                ),
            },
            agent: AgentState {
                id: truncate_chars(&self.agent_id, MAX_AGENT_FIELD_CHARS),
                name: truncate_chars(&self.agent_name, MAX_AGENT_FIELD_CHARS),
                status: self.compute_status(),
            },
            transcript: self.transcript.iter().cloned().collect(),
            proposals: self.proposals_cards.clone(),
            register,
            errors: self.error_counts,
            camera: self.camera.clone(),
            tts: TtsState {
                speaking: self.tts_speaking,
                seq: self.tts_seq,
            },
        }
    }

    // ------------------------------------------------------------------
    // Plan / proposal refresh
    // ------------------------------------------------------------------

    fn refresh_snapshot(&mut self) {
        match read_plan_snapshot(&self.loop_cli, &self.workspace, &self.plan) {
            Ok(snap) => {
                self.snapshot = snap;
            }
            Err(e) => {
                let code = e.code.clone();
                let msg = e.message.clone();
                self.add_error("error", &code, &msg);
                self.audit(
                    "plan_refresh_failed",
                    json!({"ok": false, "error": {"code": code, "message": msg}}),
                );
            }
        }
    }

    fn refresh_proposals(&mut self) {
        let list = match ProposalStore::open(&self.proposals_path).and_then(|s| s.list()) {
            Ok(l) => l,
            Err(e) => {
                let code = e.code.clone();
                let msg = e.message.clone();
                self.add_error(
                    "error",
                    codes::PROPOSAL_FAILED,
                    &format!("cannot read proposals: {code}: {msg}"),
                );
                return;
            }
        };
        self.proposals_cards = build_proposal_cards(&list, &self.snapshot.report_register);
        self.dirty = true;
    }

    // ------------------------------------------------------------------
    // Relay failure/recovery + state publishing
    // ------------------------------------------------------------------

    fn mark_relay_down(&mut self, message: &str) {
        self.relay_failures = self.relay_failures.saturating_add(1);
        if !self.relay_down {
            self.relay_down = true;
            let msg = if message.starts_with("relay unreachable") {
                message.to_string()
            } else {
                format!("relay unreachable: {message}")
            };
            self.add_error("error", codes::RELAY_UNAVAILABLE, &msg);
            self.status_line(&format!("{}: {}", codes::RELAY_UNAVAILABLE, msg));
            self.emit_event(json!({
                "event": "relay_down",
                "code": codes::RELAY_UNAVAILABLE,
                "message": msg,
            }));
            self.audit(
                "relay_down",
                json!({"ok": false, "error": message}),
            );
        }
    }

    fn mark_relay_up(&mut self) {
        if !self.relay_down {
            return;
        }
        self.relay_down = false;
        self.relay_failures = 0;
        // Detect a restarted relay: its seq cursors restart from 0, so old local cursors
        // would silently skip new events/utterances. Keep cursors when the relay stayed up.
        let mut restart = false;
        match self.relay.interface_status() {
            Ok((last_intent, last_state)) => {
                if self
                    .published_seq
                    .map(|p| last_state < p)
                    .unwrap_or(false)
                {
                    restart = true;
                }
                if self.last_event_seq > 0 && last_intent < self.last_event_seq {
                    restart = true;
                }
            }
            Err(_) => {
                // Status unavailable: be conservative only about event cursor if we had one.
                if self.last_event_seq > 0 {
                    restart = true;
                }
            }
        }
        if restart {
            self.last_event_seq = 0;
            self.last_audio_id = 0;
        }
        self.relay_continuity_lost_reported = false;
        self.add_error(
            "info",
            "RelayReachable",
            "relay reachable again; resuming polling",
        );
        self.status_line("relay reachable again");
        self.emit_event(json!({"event": "relay_up", "restarted": restart}));
        self.audit("relay_up", json!({"ok": true, "restarted": restart}));
    }

    fn handle_relay_call_error(&mut self, err: &RelayCallError) {
        if err.is_unavailable() {
            self.mark_relay_down(&err.message());
        } else {
            let msg = err.message();
            if self.last_relay_protocol_error.as_deref() != Some(msg.as_str()) {
                let code = match err {
                    RelayCallError::Http { .. } => codes::RELAY_HTTP,
                    _ => codes::RELAY_PROTOCOL,
                };
                self.last_relay_protocol_error = Some(msg.clone());
                self.add_error("error", code, &msg);
                self.status_line(&format!("{code}: {msg}"));
                self.emit_event(json!({"event": "relay_error", "code": code, "message": msg}));
                self.audit("relay_error", json!({"ok": false, "error": msg}));
            }
        }
    }

    /// Detect a relay restart that happened without a visible disconnect (for example the
    /// relay was swapped while a connect attempt was in flight): the relay's
    /// `last_state_seq` drops below our published seq and/or its intent seq drops below our
    /// event cursor. Republish the full state and reset the cursors so new events with
    /// seq 1.. are processed instead of silently skipped.
    fn check_relay_continuity(&mut self) {
        let Ok((last_intent, last_state)) = self.relay.interface_status() else {
            return;
        };
        let mut state_lost = false;
        if let Some(p) = self.published_seq {
            if last_state < p {
                state_lost = true;
            }
        }
        let mut cursor_lost = false;
        if self.last_event_seq > 0 && last_intent < self.last_event_seq {
            cursor_lost = true;
        }
        if !state_lost && !cursor_lost {
            return;
        }
        if cursor_lost {
            self.last_event_seq = 0;
            self.last_audio_id = 0;
        }
        self.dirty = true;
        if !self.relay_continuity_lost_reported {
            self.relay_continuity_lost_reported = true;
            let msg = format!(
                "relay restarted or lost the bridge state (relay last_state_seq={last_state}, published={:?}, last_intent_seq={last_intent}); republishing state and resetting cursors",
                self.published_seq
            );
            self.add_error("error", codes::RELAY_STATE_LOST, &msg);
            self.status_line(&format!("{}: {}", codes::RELAY_STATE_LOST, msg));
            self.emit_event(json!({
                "event": "relay_restarted",
                "code": codes::RELAY_STATE_LOST,
                "message": msg,
                "last_state_seq": last_state,
                "last_intent_seq": last_intent,
            }));
            self.audit(
                "relay_restarted",
                json!({
                    "ok": false,
                    "last_state_seq": last_state,
                    "published_seq": self.published_seq,
                    "last_intent_seq": last_intent,
                    "message": msg,
                }),
            );
        }
    }

    fn backoff_ms(&self) -> u64 {
        let shift = self.relay_failures.min(5);
        self.cfg
            .poll_ms
            .saturating_mul(1u64 << shift)
            .clamp(self.cfg.poll_ms.max(1), 2_000)
    }

    /// Publish the current state; retries typed on 409 stale_seq by adopting the relay's
    /// last seq + 1. Returns a typed relay error on failure.
    fn publish_now(&mut self) -> Result<(), RelayCallError> {
        // Camera status is best-effort (honest default when unavailable).
        if let Ok(cam) = self.relay.camera_status() {
            self.camera = cam;
        }
        for _attempt in 0..3 {
            let state = self.build_state();
            if let Err(msg) = state.validate() {
                return Err(RelayCallError::Protocol(format!("state invalid: {msg}")));
            }
            match self.relay.publish_state(&state)? {
                PublishResult::Accepted(out) => {
                    self.published_seq = Some(state.seq);
                    self.next_state_seq = state.seq.saturating_add(1);
                    self.dirty = false;
                    self.relay_continuity_lost_reported = false;
                    self.emit_event(json!({
                        "event": "state_published",
                        "seq": state.seq,
                        "duplicate": out.duplicate,
                        "broadcast": out.broadcast,
                        "proposal_updates": out.proposal_updates,
                    }));
                    if self.relay_down {
                        self.mark_relay_up();
                    }
                    return Ok(());
                }
                PublishResult::StaleSeq { last, message } => {
                    let adopted = last
                        .saturating_add(1)
                        .max(self.next_state_seq.saturating_add(1));
                    self.emit_event(json!({
                        "event": "state_stale_retry",
                        "got_seq": self.next_state_seq,
                        "last_state_seq": last,
                        "retry_seq": adopted,
                        "message": message,
                    }));
                    self.next_state_seq = adopted;
                    continue;
                }
            }
        }
        Err(RelayCallError::Protocol(
            "state seq stayed stale after retries".to_string(),
        ))
    }

    fn to_bridge_relay_err(&self, e: RelayCallError) -> BridgeError {
        let code = match &e {
            RelayCallError::Unavailable(_) => codes::RELAY_UNAVAILABLE,
            RelayCallError::Http { .. } => codes::RELAY_HTTP,
            RelayCallError::Protocol(_) => codes::RELAY_PROTOCOL,
        };
        BridgeError::new(code, e.message()).with_subject(self.relay.base().to_string())
    }

    // ------------------------------------------------------------------
    // Worker dispatch
    // ------------------------------------------------------------------

    fn queue_turn(&mut self, prompt: String) {
        if self.stopping {
            return;
        }
        if self.turn_active {
            if self.turn_queue.len() < MAX_TURN_QUEUE {
                self.turn_queue.push_back(prompt);
            } else {
                self.add_error(
                    "warn",
                    agent_codes::BUDGET_EXCEEDED,
                    "turn queue is full (16 queued prompts); prompt dropped",
                );
            }
            return;
        }
        self.start_turn(prompt);
    }

    fn start_turn(&mut self, prompt: String) {
        self.turn_counter = self.turn_counter.saturating_add(1);
        let turn_id = self.turn_counter;
        let job = TurnJob {
            spec: self.agent_spec.clone(),
            prompt: prompt.clone(),
            context: SessionContext {
                active_space: Some("model".to_string()),
                ..Default::default()
            },
            plan: self.plan.clone(),
            workspace: self.workspace.clone(),
            loop_exe: self.loop_exe.clone(),
            catalog: self.catalog.clone(),
            agent_audit_path: self.agent_audit_path.clone(),
            proposals_path: self.proposals_path.clone(),
            provider_choice: self.provider_choice,
            mock_scenario: self.cfg.mock_scenario.clone(),
        };
        let slot = Arc::new(TurnSlot::new());
        let mut fields = Map::new();
        fields.insert("turn".into(), json!(turn_id));
        fields.insert("agent".into(), json!(self.agent_id));
        self.with_text(&mut fields, "prompt", &prompt);
        self.audit("agent_turn_started", Value::Object(fields));
        self.emit_event(json!({
            "event": "agent_turn_started",
            "turn": turn_id,
            "agent": self.agent_id,
        }));
        let tx = self.worker_tx.clone();
        let worker_slot = slot.clone();
        match std::thread::Builder::new()
            .name("scarpa-bridge-turn".to_string())
            .spawn(move || run_turn_worker(turn_id, job, worker_slot, tx))
        {
            Ok(_) => {
                self.turn_active = true;
                self.listening = false;
                self.active_turn = Some(ActiveTurn { turn_id, slot });
                self.dirty = true;
            }
            Err(e) => {
                self.add_error(
                    "error",
                    codes::AGENT_FAILED,
                    &format!("cannot start agent worker thread: {e}"),
                );
            }
        }
    }

    fn start_tts(&mut self, reply: String) {
        if !self.tts_enabled || reply.trim().is_empty() || self.stopping {
            return;
        }
        // A new reply supersedes any still-playing speech.
        if self.tts_speaking || self.active_tts.is_some() {
            self.stop_tts("new_reply", true);
        }
        self.tts_generation = self.tts_generation.wrapping_add(1);
        let generation = self.tts_generation;
        let cancel = CancelToken::new();
        self.active_tts = Some(ActiveTts {
            generation,
            cancel: cancel.clone(),
        });
        let mode = self.speech_mode;
        let settings = self.settings.clone();
        let tx = self.worker_tx.clone();
        self.emit_event(json!({
            "event": "tts_synthesizing",
            "generation": generation,
        }));
        let spawned = std::thread::Builder::new()
            .name("scarpa-bridge-tts".to_string())
            .spawn(move || {
                let outcome = prepare_reply_audio(mode, &settings, &reply, cancel);
                let _ = tx.send(WorkerMsg::TtsDone {
                    generation,
                    outcome,
                });
            });
        if let Err(e) = spawned {
            self.active_tts = None;
            self.add_error(
                "error",
                codes::TTS_FAILED,
                &format!("cannot start TTS worker thread: {e}"),
            );
        }
        self.dirty = true;
    }

    fn start_asr(&mut self, job: AsrJob) {
        if self.stopping {
            return;
        }
        let cancel = CancelToken::new();
        let utterance_id = job.utterance_id;
        let device = job.device.clone();
        self.active_asr = Some(ActiveAsr {
            utterance_id,
            cancel: cancel.clone(),
        });
        let mode = self.speech_mode;
        let settings = self.settings.clone();
        let models_dir = self.models_dir.clone();
        let tx = self.worker_tx.clone();
        self.emit_event(json!({
            "event": "asr_started",
            "utterance_id": utterance_id,
            "device": device,
        }));
        let worker_device = device.clone();
        let spawned = std::thread::Builder::new()
            .name("scarpa-bridge-asr".to_string())
            .spawn(move || {
                let outcome = transcribe_pcm(
                    mode,
                    &settings,
                    &models_dir,
                    &job.samples,
                    cancel,
                );
                let _ = tx.send(WorkerMsg::AsrDone {
                    utterance_id,
                    device: worker_device,
                    outcome,
                });
            });
        if let Err(e) = spawned {
            self.active_asr = None;
            self.add_error(
                "error",
                codes::SPEECH_FAILED,
                &format!("cannot start ASR worker thread: {e}"),
            );
        }
        self.dirty = true;
    }

    fn drain_worker_messages(&mut self) {
        loop {
            match self.worker_rx.try_recv() {
                Ok(msg) => self.handle_worker_msg(msg),
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    fn handle_worker_msg(&mut self, msg: WorkerMsg) {
        match msg {
            WorkerMsg::TurnDone { turn_id, outcome } => self.handle_turn_done(turn_id, outcome),
            WorkerMsg::TtsDone {
                generation,
                outcome,
            } => self.handle_tts_done(generation, outcome),
            WorkerMsg::AsrDone {
                utterance_id,
                device,
                outcome,
            } => self.handle_asr_done(utterance_id, device, outcome),
        }
    }

    fn handle_turn_done(
        &mut self,
        turn_id: u64,
        outcome: Result<TurnOutcome, AgentError>,
    ) {
        let Some(active) = self.active_turn.as_ref() else {
            return;
        };
        if active.turn_id != turn_id {
            return;
        }
        self.active_turn = None;
        self.turn_active = false;

        let mut reply_for_tts: Option<String> = None;
        match outcome {
            Err(e) => {
                let code = e.code.clone();
                let message = e.message.clone();
                self.add_error("error", &code, &message);
                self.add_transcript(
                    TranscriptRole::System,
                    &format!("Agent run failed ({}): {}", code, message),
                );
                self.audit(
                    "agent_turn",
                    json!({
                        "turn": turn_id,
                        "agent": self.agent_id,
                        "ok": false,
                        "stop_reason": code,
                        "error": {"code": code, "message": message},
                    }),
                );
                self.emit_event(json!({
                    "event": "agent_turn_done",
                    "turn": turn_id,
                    "agent": self.agent_id,
                    "ok": false,
                    "error": {"code": code, "message": message},
                }));
            }
            Ok(out) => {
                let reply = out
                    .texts
                    .iter()
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                let cancelled = out.stop_reason == "Cancelled" || out.stop_reason == agent_codes::CANCELLED;
                if !reply.is_empty() {
                    self.add_transcript(TranscriptRole::Agent, &reply);
                }
                let mut error_list = Vec::new();
                for err in &out.errors {
                    if err.code == agent_codes::CANCELLED {
                        continue;
                    }
                    self.add_error("error", &err.code, &err.message);
                    error_list.push(json!({
                        "code": err.code,
                        "message": err.message,
                        "fatal": err.fatal,
                    }));
                }
                if !out.ok && !cancelled {
                    let detail = out
                        .stop_message
                        .clone()
                        .unwrap_or_else(|| out.stop_reason.clone());
                    self.add_transcript(
                        TranscriptRole::System,
                        &format!("Agent run failed ({}): {}", out.stop_reason, detail),
                    );
                } else if cancelled {
                    self.add_transcript(TranscriptRole::System, "Run cancelled.");
                }
                let mut fields = Map::new();
                fields.insert("turn".into(), json!(turn_id));
                fields.insert("agent".into(), json!(self.agent_id));
                fields.insert("ok".into(), json!(out.ok));
                fields.insert("stop_reason".into(), json!(out.stop_reason));
                fields.insert("plan_changed".into(), json!(out.plan_changed));
                fields.insert("proposal_ids".into(), json!(out.proposal_ids));
                fields.insert("errors".into(), json!(error_list));
                self.with_text(&mut fields, "reply", &reply);
                self.audit("agent_turn", Value::Object(fields));
                self.emit_event(json!({
                    "event": "agent_turn_done",
                    "turn": turn_id,
                    "agent": self.agent_id,
                    "ok": out.ok,
                    "stop_reason": out.stop_reason,
                    "plan_changed": out.plan_changed,
                    "proposal_ids": out.proposal_ids,
                }));
                if out.plan_changed {
                    self.refresh_snapshot();
                }
                self.refresh_proposals();
                if !cancelled && out.ok && !reply.is_empty() {
                    reply_for_tts = Some(reply);
                }
            }
        }
        self.dirty = true;

        // Queue the next turn (unless stopping).
        if !self.stopping && !self.turn_active {
            if let Some(next_prompt) = self.turn_queue.pop_front() {
                self.start_turn(next_prompt);
            }
        }
        if let Some(reply) = reply_for_tts {
            if !self.stopping || self.turn_queue.is_empty() {
                self.start_tts(reply);
            }
        }
    }

    fn handle_tts_done(&mut self, generation: u64, outcome: BridgeResult<PreparedReplyAudio>) {
        let Some(active) = self.active_tts.as_ref() else {
            return;
        };
        if active.generation != generation {
            return;
        }
        self.active_tts = None;
        match outcome {
            Err(e) if e.code == codes::CANCELLED => {
                self.dirty = true;
            }
            Err(e) => {
                let msg = format!("TTS failed: {}", e.message);
                self.add_error("error", codes::TTS_FAILED, &msg);
                self.audit(
                    "tts_error",
                    json!({
                        "ok": false,
                        "stage": "synthesis",
                        "error": {"code": e.code, "message": e.message},
                    }),
                );
                self.emit_event(json!({
                    "event": "tts_error",
                    "stage": "synthesis",
                    "error": {"code": e.code, "message": e.message},
                }));
                self.dirty = true;
            }
            Ok(audio) => self.deliver_tts(audio),
        }
    }

    fn deliver_tts(&mut self, audio: PreparedReplyAudio) {
        let samples = if audio.sample_rate != TARGET_SAMPLE_RATE {
            let pcm = scarpa_speech::AudioPcm {
                sample_rate: audio.sample_rate,
                channels: 1,
                pcm16: audio.pcm16.clone(),
            };
            match pcm.to_16k_mono() {
                Ok(conv) => conv.pcm16,
                Err(e) => {
                    let msg = format!("TTS audio could not be converted to 16 kHz mono: {e}");
                    self.add_error("error", codes::TTS_FAILED, &msg);
                    self.audit(
                        "tts_error",
                        json!({"ok": false, "stage": "resample", "error": {"code": codes::TTS_FAILED, "message": msg}}),
                    );
                    self.emit_event(json!({"event": "tts_error", "stage": "resample", "message": msg}));
                    self.dirty = true;
                    return;
                }
            }
        } else {
            audio.pcm16.clone()
        };
        let start_us = now_us();
        let frames = match chunk_pcm16_16k(&samples, DEFAULT_TTS_CHUNK_SAMPLES, 1, start_us) {
            Ok(f) => f,
            Err(e) => {
                let msg = format!("TTS chunking failed: {e}");
                self.add_error("error", codes::TTS_FAILED, &msg);
                self.audit(
                    "tts_error",
                    json!({"ok": false, "stage": "chunk", "error": {"code": codes::TTS_FAILED, "message": msg}}),
                );
                self.emit_event(json!({"event": "tts_error", "stage": "chunk", "message": msg}));
                self.dirty = true;
                return;
            }
        };
        let total_chunks = frames.len();
        let chunks: Vec<SayChunk> = frames
            .iter()
            .map(|f| SayChunk {
                audio_base64: base64::engine::general_purpose::STANDARD.encode(&f.payload),
                timestamp_us: f.header.timestamp_us,
            })
            .collect();
        let mut queued = 0usize;
        let mut dropped = 0usize;
        for batch in chunks.chunks(8) {
            match self.relay.say_chunks(batch, TARGET_SAMPLE_RATE) {
                Ok(out) => {
                    queued += out.queued;
                    dropped += out.dropped;
                }
                Err(e) => {
                    if e.is_unavailable() {
                        self.mark_relay_down(&e.message());
                    }
                    let msg = format!("TTS delivery failed: {}", e.message());
                    self.add_error("error", codes::TTS_FAILED, &msg);
                    self.audit(
                        "tts_error",
                        json!({
                            "ok": false,
                            "stage": "say",
                            "chunks": total_chunks,
                            "error": {"code": codes::TTS_FAILED, "message": msg},
                        }),
                    );
                    self.emit_event(json!({
                        "event": "tts_error",
                        "stage": "say",
                        "error": {"code": codes::TTS_FAILED, "message": msg},
                    }));
                    self.dirty = true;
                    return;
                }
            }
        }
        if queued == 0 && dropped > 0 {
            let msg = format!(
                "TTS audio dropped by relay ({dropped} chunk(s); no interface phone connected or backpressure)"
            );
            self.add_error("error", codes::TTS_FAILED, &msg);
            self.audit(
                "tts_error",
                json!({"ok": false, "stage": "say", "chunks": total_chunks, "dropped": dropped, "error": {"code": codes::TTS_FAILED, "message": msg}}),
            );
            self.emit_event(json!({"event": "tts_error", "stage": "say", "message": msg}));
            self.dirty = true;
            return;
        }
        if dropped > 0 {
            self.add_error(
                "warn",
                codes::TTS_FAILED,
                &format!("{dropped} TTS chunk(s) dropped by relay backpressure"),
            );
        }
        self.tts_speaking = true;
        self.tts_seq = self.tts_seq.saturating_add(1);
        let duration_ms = (samples.len() as u64 * 1000) / TARGET_SAMPLE_RATE as u64;
        self.tts_until = Some(
            Instant::now() + Duration::from_millis(duration_ms.saturating_add(150)),
        );
        self.audit(
            "tts_started",
            json!({
                "ok": true,
                "chunks": total_chunks,
                "queued": queued,
                "dropped": dropped,
                "duration_ms": duration_ms,
                "sample_rate": TARGET_SAMPLE_RATE,
            }),
        );
        self.emit_event(json!({
            "event": "tts_started",
            "chunks": total_chunks,
            "queued": queued,
            "dropped": dropped,
            "duration_ms": duration_ms,
        }));
        self.dirty = true;
    }

    fn stop_tts(&mut self, reason: &str, send_stop: bool) {
        self.tts_generation = self.tts_generation.wrapping_add(1);
        if let Some(active) = self.active_tts.take() {
            active.cancel.cancel();
        }
        if self.tts_speaking || self.tts_until.is_some() {
            if send_stop {
                if let Err(e) = self.relay.say_stop() {
                    if e.is_unavailable() {
                        self.mark_relay_down(&e.message());
                    }
                }
            }
            self.tts_speaking = false;
            self.tts_until = None;
            self.tts_seq = self.tts_seq.saturating_add(1);
            self.audit("tts_stopped", json!({"ok": true, "reason": reason}));
            self.emit_event(json!({"event": "tts_stopped", "reason": reason}));
        }
        self.dirty = true;
    }

    fn handle_asr_done(
        &mut self,
        utterance_id: u64,
        device: String,
        outcome: BridgeResult<scarpa_speech::Transcript>,
    ) {
        self.active_asr = None;
        match outcome {
            Err(e) if e.code == codes::CANCELLED => {
                self.audit(
                    "asr_cancelled",
                    json!({"utterance_id": utterance_id, "device": device}),
                );
            }
            Err(e) => {
                let msg = format!("Speech recognition failed: {}", e.message);
                self.add_error("error", &e.code, &msg);
                self.add_transcript(
                    TranscriptRole::System,
                    &format!("Speech recognition failed ({}): {}", e.code, e.message),
                );
                self.audit(
                    "asr_error",
                    json!({
                        "ok": false,
                        "utterance_id": utterance_id,
                        "device": device,
                        "error": {"code": e.code, "message": e.message},
                    }),
                );
                self.emit_event(json!({
                    "event": "asr_error",
                    "utterance_id": utterance_id,
                    "device": device,
                    "error": {"code": e.code, "message": e.message},
                }));
                self.dirty = true;
            }
            Ok(transcript) => {
                let cleaned = match cleanup_transcript(
                    &transcript.text,
                    &self.settings,
                    transcript.language.as_deref(),
                ) {
                    Ok(c) => c,
                    Err(e) => {
                        let msg = format!("Transcript cleanup failed: {}", e.message);
                        self.add_error("error", codes::SPEECH_FAILED, &msg);
                        self.add_transcript(
                            TranscriptRole::System,
                            &format!("Transcript cleanup failed: {}", e.message),
                        );
                        self.audit(
                            "asr_error",
                            json!({"ok": false, "utterance_id": utterance_id, "device": device, "stage": "cleanup", "error": {"code": e.code, "message": e.message}}),
                        );
                        self.emit_event(json!({"event": "asr_error", "utterance_id": utterance_id, "stage": "cleanup", "message": e.message}));
                        self.dirty = true;
                        return self.after_asr_job();
                    }
                };
                let text = cleaned.cleaned.trim().to_string();
                let mut fields = Map::new();
                fields.insert("utterance_id".into(), json!(utterance_id));
                fields.insert("device".into(), json!(device));
                fields.insert("duration_ms".into(), json!(transcript.duration_ms));
                fields.insert("language".into(), json!(transcript.language));
                fields.insert("style".into(), json!(cleaned.style.label()));
                fields.insert("raw_chars".into(), json!(cleaned.raw.chars().count()));
                fields.insert("cleaned_chars".into(), json!(cleaned.cleaned.chars().count()));
                fields.insert("removed_fillers".into(), json!(cleaned.removed_fillers));
                self.with_text(&mut fields, "raw", &cleaned.raw);
                self.with_text(&mut fields, "cleaned", &text);
                self.audit("asr_transcript", Value::Object(fields));
                if text.is_empty() {
                    self.add_error(
                        "warn",
                        codes::SPEECH_FAILED,
                        "speech recognition returned an empty transcript",
                    );
                    self.add_transcript(
                        TranscriptRole::System,
                        "No speech was recognized; nothing was sent to the agent.",
                    );
                    self.audit(
                        "asr_empty",
                        json!({"utterance_id": utterance_id, "device": device}),
                    );
                    self.emit_event(json!({
                        "event": "asr_empty",
                        "utterance_id": utterance_id,
                        "device": device,
                    }));
                    self.dirty = true;
                    return self.after_asr_job();
                }
                let prompt = truncate_chars(&text, MAX_PROMPT_TEXT_CHARS);
                self.emit_event(json!({
                    "event": "asr_transcript",
                    "utterance_id": utterance_id,
                    "device": device,
                    "duration_ms": transcript.duration_ms,
                    "cleaned": text,
                }));
                self.add_transcript(TranscriptRole::User, &text);
                self.queue_turn(prompt);
                self.dirty = true;
            }
        }
        self.after_asr_job();
    }

    fn after_asr_job(&mut self) {
        if self.stopping || self.active_asr.is_some() {
            return;
        }
        if let Some(next) = self.asr_queue.pop_front() {
            self.start_asr(next);
        }
    }

    fn tick_timers(&mut self) {
        if self.tts_speaking {
            if let Some(until) = self.tts_until {
                if Instant::now() >= until {
                    self.tts_speaking = false;
                    self.tts_until = None;
                    self.tts_seq = self.tts_seq.saturating_add(1);
                    self.audit("tts_stopped", json!({"ok": true, "reason": "completed"}));
                    self.emit_event(json!({"event": "tts_stopped", "reason": "completed"}));
                    self.dirty = true;
                }
            }
        } else {
            self.tts_until = None;
        }
    }

    // ------------------------------------------------------------------
    // Intents
    // ------------------------------------------------------------------

    fn audit_intent_base(&self, ev: &RelayEvent) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("kind".into(), json!(ev.kind));
        f.insert("intent_seq".into(), json!(ev.seq));
        f.insert("device".into(), json!(ev.device));
        f.insert("device_id".into(), json!(ev.device_id));
        f
    }

    fn process_event(&mut self, ev: RelayEvent) {
        let mut base = self.audit_intent_base(&ev);
        match ev.kind.as_str() {
            "prompt" => {
                let text = ev.text.clone().unwrap_or_default();
                self.with_text(&mut base, "text", &text);
                if let Some(ctx) = &ev.context {
                    base.insert("context".into(), ctx.clone());
                }
                self.audit("intent", Value::Object(base));
                self.handle_prompt(&text);
            }
            "proposal_accept" => {
                let id = ev.id.clone().unwrap_or_default();
                base.insert("proposal_id".into(), json!(id));
                self.audit("intent", Value::Object(base));
                self.handle_proposal_accept(&id, &ev.device);
            }
            "proposal_reject" => {
                let id = ev.id.clone().unwrap_or_default();
                base.insert("proposal_id".into(), json!(id));
                self.audit("intent", Value::Object(base));
                self.handle_proposal_reject(&id, &ev.device);
            }
            "proposal_edit" => {
                let id = ev.id.clone().unwrap_or_default();
                base.insert("proposal_id".into(), json!(id));
                base.insert("has_text".into(), json!(ev.text.is_some()));
                if let Some(t) = &ev.text {
                    self.with_text(&mut base, "text", t);
                }
                self.audit("intent", Value::Object(base));
                self.handle_proposal_edit(&id, ev.text.as_deref(), &ev.device);
            }
            "voice_start" => {
                self.audit("intent", Value::Object(base));
                self.listening = true;
                self.dirty = true;
                self.emit_event(json!({"event": "voice_start", "device": ev.device}));
            }
            "voice_stop" => {
                self.audit("intent", Value::Object(base));
                self.listening = false;
                self.dirty = true;
                self.emit_event(json!({"event": "voice_stop", "device": ev.device}));
            }
            "interrupt" => {
                self.audit("intent", Value::Object(base));
                self.handle_interrupt("interrupt");
            }
            "cancel_run" => {
                self.audit("intent", Value::Object(base));
                self.handle_interrupt("cancel_run");
            }
            "tab" | "camera_start" | "camera_stop" | "ping" => {
                if let Some(name) = &ev.name {
                    base.insert("name".into(), json!(name));
                }
                self.audit("intent", Value::Object(base));
                if ev.kind == "camera_start" || ev.kind == "camera_stop" {
                    self.dirty = true;
                }
                self.emit_event(json!({"event": "intent_ignored", "kind": ev.kind}));
            }
            other => {
                base.insert("kind".into(), json!(other));
                self.audit("intent", Value::Object(base));
                self.emit_event(json!({"event": "intent_ignored", "kind": other}));
            }
        }
    }

    fn handle_prompt(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.add_error("warn", agent_codes::INVALID_ARGS, "prompt text is empty");
            return;
        }
        let text = truncate_chars(trimmed, MAX_PROMPT_TEXT_CHARS);
        self.add_transcript(TranscriptRole::User, &text);
        self.queue_turn(text);
        self.dirty = true;
    }

    fn handle_interrupt(&mut self, reason: &str) {
        if let Some(active) = &self.active_turn {
            active.slot.cancel();
        }
        self.turn_queue.clear();
        if let Some(active) = &self.active_asr {
            active.cancel.cancel();
        }
        self.asr_queue.clear();
        self.listening = false;
        self.stop_tts(reason, true);
        self.audit(
            "interrupt",
            json!({"ok": true, "reason": reason}),
        );
        self.emit_event(json!({"event": "interrupt", "reason": reason}));
        self.dirty = true;
    }

    fn handle_proposal_accept(&mut self, id: &str, device: &str) {
        let id = id.trim();
        if id.is_empty() {
            self.add_error(
                "error",
                agent_codes::INVALID_ARGS,
                "proposal_accept requires a non-empty proposal id",
            );
            return;
        }
        let store = match ProposalStore::open(&self.proposals_path) {
            Ok(s) => s,
            Err(e) => {
                let code = e.code.clone();
                let msg = e.message.clone();
                self.add_error("error", codes::PROPOSAL_FAILED, &format!("cannot open proposal store: {code}: {msg}"));
                self.add_transcript(TranscriptRole::System, &format!("Proposal accept failed: {code}: {msg}"));
                self.audit("proposal_accept_failed", json!({"proposal_id": id, "approver": self.cfg.approver, "device": device, "ok": false, "error": {"code": code, "message": msg}}));
                return;
            }
        };
        let existing = match store.get(id) {
            Ok(p) => p,
            Err(e) => {
                let code = e.code.clone();
                let msg = e.message.clone();
                self.add_error("error", codes::PROPOSAL_FAILED, &format!("cannot read proposal store: {code}: {msg}"));
                return;
            }
        };
        let approver = self.cfg.approver.clone();
        match existing {
            None => {
                let msg = format!("unknown proposal '{id}'");
                self.add_error("error", agent_codes::PROPOSAL_NOT_FOUND, &msg);
                self.add_transcript(
                    TranscriptRole::System,
                    &format!("Proposal {id} could not be accepted: {msg}"),
                );
                self.audit(
                    "proposal_accept_failed",
                    json!({"proposal_id": id, "approver": approver, "device": device, "ok": false, "error": {"code": agent_codes::PROPOSAL_NOT_FOUND, "message": msg}}),
                );
                self.emit_event(json!({"event": "proposal_accept_failed", "proposal_id": id, "code": agent_codes::PROPOSAL_NOT_FOUND, "message": msg}));
                self.dirty = true;
            }
            Some(p) if p.state != StoreProposalState::Pending => {
                // Terminal/duplicate: ignore honestly, leave the plan untouched.
                self.audit(
                    "proposal_duplicate_ignored",
                    json!({
                        "proposal_id": id,
                        "state": p.state.as_str(),
                        "action": "accept",
                        "approver": approver,
                        "device": device,
                    }),
                );
                self.emit_event(json!({
                    "event": "proposal_ignored",
                    "proposal_id": id,
                    "state": p.state.as_str(),
                    "action": "accept",
                }));
            }
            Some(_) => {
                let audit_log = match AuditLog::open(&self.agent_audit_path) {
                    Ok(a) => a,
                    Err(e) => {
                        let code = e.code.clone();
                        let msg = e.message.clone();
                        self.add_error("error", codes::PROPOSAL_FAILED, &format!("cannot open agent audit log: {code}: {msg}"));
                        return;
                    }
                };
                let result = store.accept(
                    id,
                    Some(self.plan.as_path()),
                    &approver,
                    &self.loop_cli,
                    &audit_log,
                );
                match result {
                    Ok(out) => {
                        self.audit(
                            "proposal_accept",
                            json!({
                                "ok": true,
                                "proposal_id": id,
                                "approver": approver,
                                "device": device,
                                "plan": out.plan_path.display().to_string(),
                                "before_sha256": out.before_sha256,
                                "after_sha256": out.after_sha256,
                            }),
                        );
                        self.emit_event(json!({
                            "event": "proposal_accepted",
                            "proposal_id": id,
                            "approver": approver,
                            "device": device,
                            "before_sha256": out.before_sha256,
                            "after_sha256": out.after_sha256,
                        }));
                        self.refresh_snapshot();
                        self.refresh_proposals();
                        self.dirty = true;
                    }
                    Err(e) => {
                        let code = e.code.clone();
                        let msg = e.message.clone();
                        self.add_error("error", &code, &msg);
                        self.add_transcript(
                            TranscriptRole::System,
                            &format!("Proposal {id} could not be accepted ({code}): {msg}"),
                        );
                        self.audit(
                            "proposal_accept_failed",
                            json!({
                                "ok": false,
                                "proposal_id": id,
                                "approver": approver,
                                "device": device,
                                "error": {"code": code, "message": msg},
                            }),
                        );
                        self.emit_event(json!({
                            "event": "proposal_accept_failed",
                            "proposal_id": id,
                            "code": code,
                            "message": msg,
                        }));
                        // The proposal stays pending; refresh cards from the store.
                        self.refresh_proposals();
                        self.dirty = true;
                    }
                }
            }
        }
    }

    fn handle_proposal_reject(&mut self, id: &str, device: &str) {
        let id = id.trim();
        if id.is_empty() {
            self.add_error(
                "error",
                agent_codes::INVALID_ARGS,
                "proposal_reject requires a non-empty proposal id",
            );
            return;
        }
        let store = match ProposalStore::open(&self.proposals_path) {
            Ok(s) => s,
            Err(e) => {
                let msg = format!("cannot open proposal store: {}", e.message);
                self.add_error("error", codes::PROPOSAL_FAILED, &msg);
                return;
            }
        };
        let existing = match store.get(id) {
            Ok(p) => p,
            Err(e) => {
                self.add_error("error", codes::PROPOSAL_FAILED, &format!("cannot read proposal store: {}", e.message));
                return;
            }
        };
        let approver = self.cfg.approver.clone();
        match existing {
            None => {
                let msg = format!("unknown proposal '{id}'");
                self.add_error("error", agent_codes::PROPOSAL_NOT_FOUND, &msg);
                self.add_transcript(
                    TranscriptRole::System,
                    &format!("Proposal {id} could not be rejected: {msg}"),
                );
                self.audit(
                    "proposal_reject_failed",
                    json!({"proposal_id": id, "approver": approver, "device": device, "ok": false, "error": {"code": agent_codes::PROPOSAL_NOT_FOUND, "message": msg}}),
                );
                self.emit_event(json!({"event": "proposal_reject_failed", "proposal_id": id, "code": agent_codes::PROPOSAL_NOT_FOUND, "message": msg}));
                self.dirty = true;
            }
            Some(p) if p.state != StoreProposalState::Pending => {
                self.audit(
                    "proposal_duplicate_ignored",
                    json!({
                        "proposal_id": id,
                        "state": p.state.as_str(),
                        "action": "reject",
                        "approver": approver,
                        "device": device,
                    }),
                );
                self.emit_event(json!({
                    "event": "proposal_ignored",
                    "proposal_id": id,
                    "state": p.state.as_str(),
                    "action": "reject",
                }));
            }
            Some(_) => {
                let audit_log = match AuditLog::open(&self.agent_audit_path) {
                    Ok(a) => a,
                    Err(e) => {
                        self.add_error("error", codes::PROPOSAL_FAILED, &format!("cannot open agent audit log: {}", e.message));
                        return;
                    }
                };
                match store.reject(id, &approver, None, &audit_log) {
                    Ok(updated) => {
                        self.audit(
                            "proposal_reject",
                            json!({
                                "ok": true,
                                "proposal_id": id,
                                "approver": approver,
                                "device": device,
                                "state": updated.state.as_str(),
                            }),
                        );
                        self.emit_event(json!({
                            "event": "proposal_rejected",
                            "proposal_id": id,
                            "approver": approver,
                            "device": device,
                        }));
                        self.refresh_proposals();
                        self.dirty = true;
                    }
                    Err(e) => {
                        let code = e.code.clone();
                        let msg = e.message.clone();
                        self.add_error("error", &code, &msg);
                        self.add_transcript(
                            TranscriptRole::System,
                            &format!("Proposal {id} could not be rejected ({code}): {msg}"),
                        );
                        self.audit(
                            "proposal_reject_failed",
                            json!({
                                "ok": false,
                                "proposal_id": id,
                                "approver": approver,
                                "device": device,
                                "error": {"code": code, "message": msg},
                            }),
                        );
                        self.emit_event(json!({
                            "event": "proposal_reject_failed",
                            "proposal_id": id,
                            "code": code,
                            "message": msg,
                        }));
                        self.refresh_proposals();
                        self.dirty = true;
                    }
                }
            }
        }
    }

    fn handle_proposal_edit(&mut self, id: &str, text: Option<&str>, device: &str) {
        let id = id.trim();
        if id.is_empty() {
            self.add_error(
                "error",
                agent_codes::INVALID_ARGS,
                "proposal_edit requires a non-empty proposal id",
            );
            return;
        }
        let store = match ProposalStore::open(&self.proposals_path) {
            Ok(s) => s,
            Err(e) => {
                self.add_error("error", codes::PROPOSAL_FAILED, &format!("cannot open proposal store: {}", e.message));
                return;
            }
        };
        let existing = match store.get(id) {
            Ok(p) => p,
            Err(e) => {
                self.add_error("error", codes::PROPOSAL_FAILED, &format!("cannot read proposal store: {}", e.message));
                return;
            }
        };
        let approver = self.cfg.approver.clone();
        match existing {
            None => {
                let msg = format!("unknown proposal '{id}'");
                self.add_error("error", agent_codes::PROPOSAL_NOT_FOUND, &msg);
                self.add_transcript(
                    TranscriptRole::System,
                    &format!("Proposal {id} not found; edit not started."),
                );
                self.audit(
                    "proposal_edit_failed",
                    json!({"proposal_id": id, "device": device, "ok": false, "error": {"code": agent_codes::PROPOSAL_NOT_FOUND, "message": msg}}),
                );
                self.dirty = true;
            }
            Some(p) if p.state != StoreProposalState::Pending => {
                self.audit(
                    "proposal_duplicate_ignored",
                    json!({
                        "proposal_id": id,
                        "state": p.state.as_str(),
                        "action": "edit",
                        "device": device,
                    }),
                );
                self.emit_event(json!({
                    "event": "proposal_ignored",
                    "proposal_id": id,
                    "state": p.state.as_str(),
                    "action": "edit",
                }));
            }
            Some(p) => {
                let summary = crate::state::proposal_summary_text(&p);
                let edit_text = text.map(str::trim).filter(|t| !t.is_empty());
                let (prompt, display) = match edit_text {
                    Some(t) => {
                        let t = truncate_chars(t, MAX_PROMPT_TEXT_CHARS);
                        (
                            format!(
                                "Revise proposal {id} ({summary}). Requested edit: {t}"
                            ),
                            format!("Edit proposal {id}: {t}"),
                        )
                    }
                    None => (
                        format!(
                            "Revise proposal {id} ({summary}). Propose an edited version that still addresses the request; explain what you changed."
                        ),
                        format!("Edit proposal {id} ({summary})"),
                    ),
                };
                let mut fields = Map::new();
                fields.insert("ok".into(), json!(true));
                fields.insert("proposal_id".into(), json!(id));
                fields.insert("device".into(), json!(device));
                fields.insert("has_text".into(), json!(edit_text.is_some()));
                fields.insert("approver".into(), json!(approver));
                if let Some(t) = edit_text {
                    self.with_text(&mut fields, "text", t);
                }
                self.audit("proposal_edit", Value::Object(fields));
                self.emit_event(json!({
                    "event": "proposal_edit_started",
                    "proposal_id": id,
                    "has_text": edit_text.is_some(),
                }));
                self.add_transcript(TranscriptRole::User, &display);
                self.queue_turn(prompt);
                self.dirty = true;
            }
        }
    }

    // ------------------------------------------------------------------
    // Audio utterances
    // ------------------------------------------------------------------

    fn handle_audio_response(&mut self, resp: AudioResponse) {
        let mut max_id = self.last_audio_id;
        for utt in resp.utterances {
            if utt.id <= self.last_audio_id {
                continue;
            }
            max_id = max_id.max(utt.id);
            self.process_utterance(utt);
            if self.stopping {
                break;
            }
        }
        self.last_audio_id = self.last_audio_id.max(max_id).max(resp.next_after);
    }

    fn process_utterance(&mut self, utt: AudioUtterance) {
        if utt.codec != 0 {
            let (code, msg, system) = if utt.codec == 1 {
                (
                    codes::AUDIO_UNSUPPORTED,
                    format!(
                        "voice utterance {} from {} uses codec 1 (WebM/Opus), which is not supported; no transcript was produced",
                        utt.id, utt.device
                    ),
                    "Voice message used WebM/Opus (codec 1), which is not supported by the bridge; it was not transcribed. Use PCM16 push-to-talk or type your request.",
                )
            } else {
                (
                    codes::AUDIO_UNSUPPORTED,
                    format!(
                        "voice utterance {} from {} uses unsupported codec {}; no transcript was produced",
                        utt.id, utt.device, utt.codec
                    ),
                    "Voice message used an unsupported audio codec; it was not transcribed. Use PCM16 push-to-talk or type your request.",
                )
            };
            self.add_error("warn", code, &msg);
            self.add_transcript(TranscriptRole::System, system);
            self.audit(
                "asr_unsupported",
                json!({
                    "ok": false,
                    "utterance_id": utt.id,
                    "device": utt.device,
                    "codec": utt.codec,
                    "error": {"code": code, "message": msg},
                }),
            );
            self.emit_event(json!({
                "event": "asr_unsupported",
                "utterance_id": utt.id,
                "device": utt.device,
                "codec": utt.codec,
                "message": msg,
            }));
            self.dirty = true;
            return;
        }
        let samples = match decode_utterance_pcm(&utt) {
            Ok(s) => s,
            Err(e) => {
                let msg = format!("Voice message decode failed: {}", e.message);
                self.add_error("error", &e.code, &msg);
                self.add_transcript(
                    TranscriptRole::System,
                    &format!("Voice message could not be decoded ({}): {}", e.code, e.message),
                );
                self.audit(
                    "asr_error",
                    json!({
                        "ok": false,
                        "utterance_id": utt.id,
                        "device": utt.device,
                        "stage": "decode",
                        "error": {"code": e.code, "message": e.message},
                    }),
                );
                self.emit_event(json!({
                    "event": "asr_error",
                    "utterance_id": utt.id,
                    "stage": "decode",
                    "message": e.message,
                }));
                self.dirty = true;
                return;
            }
        };
        let job = AsrJob {
            utterance_id: utt.id,
            device: utt.device.clone(),
            samples,
        };
        if self.stopping {
            return;
        }
        if self.active_asr.is_some() {
            if self.asr_queue.len() < MAX_ASR_QUEUE {
                self.asr_queue.push_back(job);
            } else {
                self.add_error(
                    "warn",
                    codes::SPEECH_FAILED,
                    &format!(
                        "speech recognition queue is full ({MAX_ASR_QUEUE}); utterance {} dropped",
                        utt.id
                    ),
                );
            }
        } else {
            self.start_asr(job);
        }
    }

    // ------------------------------------------------------------------
    // Engines
    // ------------------------------------------------------------------

    fn is_idle(&self) -> bool {
        self.active_turn.is_none()
            && !self.turn_active
            && self.active_asr.is_none()
            && self.active_tts.is_none()
            && self.turn_queue.is_empty()
            && self.asr_queue.is_empty()
    }

    /// `once`: publish initial state, poll events + audio once, process them and wait for
    /// their work (turns/TTS synthesis/ASR) to finish, then publish the final state.
    pub fn once(&mut self) -> BridgeResult<()> {
        if self.cfg.dry_run {
            return Ok(());
        }
        self.publish_now().map_err(|e| self.to_bridge_relay_err(e))?;
        let events = self
            .relay
            .poll_events(self.last_event_seq)
            .map_err(|e| self.to_bridge_relay_err(e))?;
        for ev in events {
            if let Some(max) = self.cfg.max_intents {
                if self.intents_processed >= max {
                    break;
                }
            }
            self.last_event_seq = self.last_event_seq.max(ev.seq);
            self.intents_processed = self.intents_processed.saturating_add(1);
            self.process_event(ev);
            if let Some(max) = self.cfg.max_intents {
                if self.intents_processed >= max {
                    break;
                }
            }
        }
        match self.relay.poll_audio(self.last_audio_id, AUDIO_POLL_LIMIT) {
            Ok(resp) => {
                self.last_relay_protocol_error = None;
                if self.relay_down {
                    self.mark_relay_up();
                }
                self.handle_audio_response(resp);
            }
            Err(RelayCallError::Http { status: 404, .. }) => {
                if !self.audio_endpoint_noticed {
                    self.audio_endpoint_noticed = true;
                    self.add_error(
                        "info",
                        "AudioEndpointUnavailable",
                        "relay audio endpoint /api/interface/audio is not available (HTTP 404); push-to-talk utterances cannot be fetched",
                    );
                    self.audit(
                        "notice",
                        json!({"code": "AudioEndpointUnavailable", "message": "relay audio endpoint unavailable (HTTP 404)"}),
                    );
                }
            }
            Err(e) => return Err(self.to_bridge_relay_err(e)),
        }
        self.wait_for_work_idle()?;
        if self.dirty {
            self.publish_now().map_err(|e| self.to_bridge_relay_err(e))?;
        }
        Ok(())
    }

    fn wait_for_work_idle(&mut self) -> BridgeResult<()> {
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            self.tick_timers();
            if self.is_idle() {
                break;
            }
            if Instant::now() >= deadline {
                return Err(BridgeError::new(
                    codes::AGENT_FAILED,
                    "once timed out waiting for agent/speech work to finish",
                )
                .with_subject(self.relay.base().to_string()));
            }
            match self.worker_rx.recv_timeout(Duration::from_millis(50)) {
                Ok(msg) => self.handle_worker_msg(msg),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        Ok(())
    }

    /// `run`: poll relay and process intents/audio until `--max-intents` is reached (clean
    /// stop), retrying with backoff while the relay is down (no crash).
    pub fn run(&mut self) -> BridgeResult<()> {
        loop {
            self.drain_worker_messages();
            self.tick_timers();
            if self.stopping && self.is_idle() {
                break;
            }
            if !self.initial_published {
                match self.publish_now() {
                    Ok(()) => {
                        self.initial_published = true;
                        if self.cfg.max_intents == Some(0) {
                            self.stopping = true;
                        }
                    }
                    Err(e) => {
                        self.handle_relay_call_error(&e);
                        std::thread::sleep(Duration::from_millis(self.backoff_ms()));
                        continue;
                    }
                }
            }
            if self.initial_published && !self.stopping {
                let gap_threshold =
                    Duration::from_millis(self.cfg.poll_ms.saturating_mul(3).max(100));
                if self.last_continuity_check.elapsed() >= Duration::from_millis(400) {
                    self.check_relay_continuity();
                    self.last_continuity_check = Instant::now();
                }
                match self.relay.poll_events(self.last_event_seq) {
                    Ok(events) => {
                        self.last_relay_protocol_error = None;
                        if self.relay_down {
                            self.mark_relay_up();
                        }
                        if self.last_success_poll.elapsed() > gap_threshold {
                            self.check_relay_continuity();
                            self.last_continuity_check = Instant::now();
                        }
                        self.last_success_poll = Instant::now();
                        for ev in events {
                            if self.stopping {
                                break;
                            }
                            self.last_event_seq = self.last_event_seq.max(ev.seq);
                            self.intents_processed = self.intents_processed.saturating_add(1);
                            self.process_event(ev);
                            if let Some(max) = self.cfg.max_intents {
                                if self.intents_processed >= max {
                                    self.stopping = true;
                                    self.turn_queue.clear();
                                    self.asr_queue.clear();
                                    self.emit_event(json!({
                                        "event": "max_intents_reached",
                                        "processed": self.intents_processed,
                                    }));
                                    break;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        self.handle_relay_call_error(&e);
                    }
                }
                if !self.stopping {
                    match self.relay.poll_audio(self.last_audio_id, AUDIO_POLL_LIMIT) {
                        Ok(resp) => {
                            self.last_relay_protocol_error = None;
                            self.last_success_poll = Instant::now();
                            if self.relay_down {
                                self.mark_relay_up();
                            }
                            self.handle_audio_response(resp);
                        }
                        Err(RelayCallError::Http { status: 404, .. }) => {
                            if !self.audio_endpoint_noticed {
                                self.audio_endpoint_noticed = true;
                                self.add_error(
                                    "info",
                                    "AudioEndpointUnavailable",
                                    "relay audio endpoint /api/interface/audio is not available (HTTP 404); push-to-talk utterances cannot be fetched",
                                );
                                self.audit(
                                    "notice",
                                    json!({"code": "AudioEndpointUnavailable", "message": "relay audio endpoint unavailable (HTTP 404)"}),
                                );
                            }
                        }
                        Err(e) => {
                            self.handle_relay_call_error(&e);
                        }
                    }
                }
            }
            if self.initial_published && self.dirty {
                if let Err(e) = self.publish_now() {
                    self.handle_relay_call_error(&e);
                }
            }
            let sleep_ms = if self.relay_down {
                self.backoff_ms()
            } else if self.stopping
                || self.active_turn.is_some()
                || self.active_tts.is_some()
                || self.active_asr.is_some()
            {
                10
            } else {
                self.cfg.poll_ms.max(1)
            };
            std::thread::sleep(Duration::from_millis(sleep_ms));
        }
        if self.initial_published && self.dirty {
            if let Err(e) = self.publish_now() {
                self.handle_relay_call_error(&e);
            }
        }
        self.emit_event(json!({"event": "bridge_stopped", "intents_processed": self.intents_processed}));
        Ok(())
    }
}

// ----------------------------------------------------------------------
// Worker threads
// ----------------------------------------------------------------------

fn build_provider(job: &TurnJob) -> Result<Box<dyn ModelProvider>, AgentError> {
    match job.provider_choice {
        ProviderChoice::OpenAi => {
            let base_url = job
                .spec
                .model
                .base_url
                .clone()
                .unwrap_or_else(|| "https://api.openai.com/v1".to_string());
            let api_key_env = job
                .spec
                .model
                .api_key_env
                .clone()
                .unwrap_or_else(|| "SCARPA_LLM_API_KEY".to_string());
            let timeout_ms = job
                .spec
                .permissions
                .timeout_ms
                .clamp(1_000, 300_000);
            let provider = OpenAiCompatibleProvider::new(
                &base_url,
                &job.spec.model.model,
                &api_key_env,
                Duration::from_millis(timeout_ms),
            )?;
            Ok(Box::new(provider))
        }
        ProviderChoice::Mock => {
            let scenario = match &job.mock_scenario {
                Some(path) => MockScenario::from_file(path)?,
                None => MockScenario {
                    schema: Some("scarpa.agent.mock/1".to_string()),
                    description: Some("bridge default mock reply".to_string()),
                    turns: Vec::new(),
                    final_text: Some("Done.".to_string()),
                    usage: None,
                },
            };
            Ok(Box::new(MockProvider::new(scenario)))
        }
    }
}

fn run_turn_worker(
    turn_id: u64,
    job: TurnJob,
    slot: Arc<TurnSlot>,
    tx: Sender<WorkerMsg>,
) {
    let outcome: Result<TurnOutcome, AgentError> = (|| {
        let provider = build_provider(&job)?;
        let mut config = SessionConfig::new(&job.workspace, &job.plan, BRIDGE_SESSION_ID);
        config.context = job.context.clone();
        config.loop_exe = Some(job.loop_exe.clone());
        config.audit_path = Some(job.agent_audit_path.clone());
        config.proposals_path = Some(job.proposals_path.clone());
        let mut session =
            AgentSession::spawn_with(job.spec.clone(), config, provider, job.catalog.clone())?;
        let cancel = session.cancel_handle();
        if let Ok(mut guard) = slot.session_cancel.lock() {
            *guard = Some(cancel.clone());
        }
        if slot.cancel_requested.load(Ordering::SeqCst) {
            cancel.store(true, Ordering::SeqCst);
        }
        let report = session.run(&job.prompt, &job.context);
        let texts: Vec<String> = report
            .events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::Text { text } => Some(text.clone()),
                _ => None,
            })
            .collect();
        let errors: Vec<TurnErr> = report
            .errors()
            .into_iter()
            .map(|(e, fatal)| TurnErr {
                code: e.code,
                message: e.message,
                fatal,
            })
            .collect();
        Ok(TurnOutcome {
            ok: report.ok,
            texts,
            errors,
            proposal_ids: report.summary.proposal_ids.clone(),
            stop_reason: report.summary.stop_reason.clone(),
            stop_message: report.summary.stop_message.clone(),
            plan_changed: report.summary.plan_changed,
        })
    })();
    let _ = tx.send(WorkerMsg::TurnDone { turn_id, outcome });
}
