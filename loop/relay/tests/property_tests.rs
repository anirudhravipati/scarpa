//! Deterministic seeded property loops for the interface bridge (review 008b P1-4
//! follow-up; an independent test/property pod may extend these later). No network or
//! wall-clock dependence: every loop is driven by a fixed-seed LCG.

mod common;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use scarpa_relay::error::RelayError;
use scarpa_relay::interface::{
    IntentAck, InterfaceState, PhoneIntent, Proposal, ProposalState, TtsChunkInput,
    MAX_INTERFACE_EVENTS, MAX_TTS_QUEUED_BYTES_PER_PHONE, MAX_TTS_QUEUED_BYTES_TOTAL,
};
use scarpa_relay::protocol::TtsCodec;
use scarpa_relay::registry::Role;
use scarpa_relay::state::{RelayState, ServerConfig, TokenSpec};
use scarpa_relay::token::SessionAuth;

const TOKEN: &str = "property-test-token-0123456789";

struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next_u32() % n
    }
}

fn bare_state() -> RelayState {
    let mut cfg = ServerConfig::default();
    cfg.bind = "127.0.0.1".parse().unwrap();
    cfg.no_tls = true;
    cfg.token = TokenSpec::Fixed(TOKEN.to_string());
    let now = Instant::now();
    RelayState::new(
        cfg,
        SessionAuth::from_parts(TOKEN, "042917", now + Duration::from_secs(3600), Duration::from_secs(3600)),
        None,
    )
    .unwrap()
}

fn make_state(seq: u64, proposals: &[(&str, ProposalState)], speaking: bool) -> InterfaceState {
    InterfaceState {
        schema: scarpa_relay::interface::PHONE_SCHEMA.to_string(),
        seq,
        plan: Default::default(),
        agent: Default::default(),
        transcript: vec![],
        proposals: proposals
            .iter()
            .map(|(id, state)| Proposal {
                id: id.to_string(),
                agent: "agent".to_string(),
                summary: "summary".to_string(),
                affected_ids: vec![],
                register_delta: String::new(),
                state: *state,
                created_seq: 0,
            })
            .collect(),
        register: Default::default(),
        errors: Default::default(),
        camera: Default::default(),
        tts: scarpa_relay::interface::TtsState { speaking, seq: 0 },
    }
}

#[test]
fn state_sequence_rules_hold_for_seeded_sequences() {
    let state = bare_state();
    let mut rng = Lcg::new(0x5eed_0001);
    let mut last = 0u64;
    let mut accepted: Option<InterfaceState> = None;
    let mut next_fresh = 1u64;
    let mut accepts = 0u32;
    let mut duplicates = 0u32;
    let mut stales = 0u32;
    let statuses = [ProposalState::Pending, ProposalState::Accepted, ProposalState::Rejected];
    for step in 0..200u64 {
        let proposed_seq = match rng.below(10) {
            0..=4 => {
                next_fresh += 1 + u64::from(rng.below(3));
                next_fresh - 1
            }
            5..=6 => last.max(1), // equal to last: duplicate or stale depending on content
            _ => 1 + u64::from(rng.below(last.max(1) as u32)), // older or equal
        };
        let speaking = rng.below(2) == 0;
        let pstate = statuses[(rng.below(3)) as usize];
        let candidate = make_state(proposed_seq, &[("p-1", pstate), ("p-2", ProposalState::Pending)], speaking);
        let expected_duplicate = accepted
            .as_ref()
            .is_some_and(|a| a.seq == proposed_seq && *a == candidate);
        let expected_stale = accepted
            .as_ref()
            .is_some_and(|a| proposed_seq < a.seq || (proposed_seq == a.seq && *a != candidate));
        match state.publish_interface_state(candidate.clone(), step * 10) {
            Ok(out) => {
                accepts += 1;
                assert_eq!(out.seq, proposed_seq);
                if expected_duplicate {
                    duplicates += 1;
                    assert!(out.duplicate, "identical retransmit must be idempotent");
                    assert_eq!(out.broadcast, 0);
                    assert_eq!(out.proposal_updates, 0);
                } else {
                    assert!(!expected_stale, "stale/equal-different must be refused: seq {proposed_seq} last {last}");
                    assert!(!out.duplicate);
                    last = proposed_seq;
                    accepted = Some(candidate);
                }
                assert!(status_seq(&state) >= last);
            }
            Err(RelayError::StaleState { got, last: refused_last }) => {
                stales += 1;
                assert!(expected_stale, "unexpected stale refusal seq {got} vs last {refused_last}");
                assert_eq!(got, proposed_seq);
                assert_eq!(refused_last, last);
                assert_eq!(status_seq(&state), last);
            }
            Err(other) => panic!("unexpected error: {other:?}"),
        }
        assert_eq!(status_seq(&state), last, "last_state_seq must track the model");
    }
    assert!(accepts > 20 && duplicates > 5 && stales > 20, "coverage: accepts {accepts} dup {duplicates} stale {stales}");
}

fn status_seq(state: &RelayState) -> u64 {
    state.interface_status().last_state_seq
}

#[test]
fn event_queue_after_and_limit_match_the_bounded_ring_model() {
    let state = bare_state();
    let mut rng = Lcg::new(0x5eed_0002);
    let mut model: VecDeque<(u64, &'static str)> = VecDeque::new();
    let mut next_seq = 1u64;
    let intents: Vec<PhoneIntent> = vec![
        PhoneIntent::VoiceStart,
        PhoneIntent::VoiceStop,
        PhoneIntent::Interrupt,
        PhoneIntent::CancelRun,
        PhoneIntent::Tab { name: "review".into() },
        PhoneIntent::CameraStart,
        PhoneIntent::CameraStop,
        PhoneIntent::Prompt { text: "hello".into(), context: None },
    ];
    for step in 0..320u64 {
        let intent = &intents[rng.below(intents.len() as u32) as usize];
        let ack = state
            .submit_interface_intent("dev-1", "phone", intent, step)
            .unwrap();
        match ack {
            IntentAck::Queued { seq, kind } => {
                assert_eq!(seq, next_seq);
                next_seq += 1;
                assert_eq!(kind, intent.kind());
                if model.len() >= MAX_INTERFACE_EVENTS {
                    model.pop_front();
                }
                model.push_back((seq, kind));
            }
            other => panic!("unexpected ack for non-proposal intent: {other:?}"),
        }
        let st = state.interface_status();
        assert_eq!(st.last_intent_seq, next_seq - 1);
        assert_eq!(st.queued_events, model.len());
        assert_eq!(st.oldest_event_seq, model.front().map(|e| e.0));
        if step % 7 == 0 {
            let max_seq = next_seq - 1;
            let after = if max_seq == 0 { 0 } else { u64::from(rng.below(max_seq as u32 + 3)) };
            let limit = 1 + rng.below(MAX_INTERFACE_EVENTS as u32) as usize;
            let events = state.interface_events_after(after, limit);
            let expected: Vec<(u64, &str)> = model
                .iter()
                .filter(|(seq, _)| *seq > after)
                .take(limit)
                .map(|(seq, kind)| (*seq, *kind))
                .collect();
            let got: Vec<(u64, &str)> = events.iter().map(|e| (e.seq, e.kind.as_str())).collect();
            assert_eq!(got, expected, "after={after} limit={limit}");
        }
    }
    assert_eq!(model.len(), MAX_INTERFACE_EVENTS);
    assert_eq!(next_seq - 1, 320);
    assert_eq!(state.interface_events_after(0, 1000).len(), MAX_INTERFACE_EVENTS);
    assert!(state.interface_events_after(320, 10).is_empty());
}

#[test]
fn proposal_first_wins_and_bounds_hold_for_seeded_actions() {
    let state = bare_state();
    let mut rng = Lcg::new(0x5eed_0003);
    let ids: Vec<String> = (0..40)
        .map(|i| format!("p-{i}"))
        .chain(["__proto__".to_string(), "constructor".to_string(), "toString".to_string()])
        .collect();
    let mut decided: HashMap<String, &'static str> = HashMap::new();
    let mut queued = 0u64;
    let mut duplicates = 0u64;
    for step in 0..400u64 {
        let id = ids[rng.below(ids.len() as u32) as usize].clone();
        let intent = match rng.below(3) {
            0 => PhoneIntent::ProposalAccept { id: id.clone() },
            1 => PhoneIntent::ProposalReject { id: id.clone() },
            _ => PhoneIntent::ProposalEdit { id: id.clone(), text: if rng.below(2) == 0 { Some("change".into()) } else { None } },
        };
        let kind = intent.kind();
        let ack = state.submit_interface_intent("dev-1", "phone", &intent, step).unwrap();
        if let Some(first_kind) = decided.get(&id) {
            duplicates += 1;
            assert_eq!(
                ack,
                IntentAck::AlreadyDecided { kind, id: id.clone() },
                "duplicate of {id} (first {first_kind}) must be already_decided"
            );
        } else {
            decided.insert(id.clone(), kind);
            queued += 1;
            assert_eq!(ack, IntentAck::Queued { seq: queued, kind });
        }
        // Desktop-decided proposals mixed in: publish an accepted state once per ~50 steps.
        if step % 50 == 49 {
            let desktop_id = format!("desk-{step}");
            let st = state
                .publish_interface_state(make_state(step + 1, &[(&desktop_id, ProposalState::Accepted)], false), step)
                .unwrap();
            assert!(!st.duplicate);
            assert!(!decided.contains_key(&desktop_id));
            decided.insert(desktop_id.clone(), "desktop");
            let ack = state
                .submit_interface_intent("dev-1", "phone", &PhoneIntent::ProposalAccept { id: desktop_id.clone() }, step)
                .unwrap();
            assert_eq!(ack, IntentAck::AlreadyDecided { kind: "proposal_accept", id: desktop_id });
            duplicates += 1;
        }
        let status = state.interface_status();
        assert_eq!(status.last_intent_seq, queued);
        assert_eq!(status.decided_proposals, decided.len());
        assert_eq!(status.duplicates_rejected, duplicates);
    }
    assert!(queued + duplicates >= 400);
    // Every accepted proposal action is queued exactly once and carries its id.
    let events = state.interface_events_after(0, MAX_INTERFACE_EVENTS);
    let mut seen = std::collections::HashSet::new();
    for ev in &events {
        assert!(ev.kind.starts_with("proposal_"), "unexpected event {}", ev.kind);
        let id = ev.id.clone().expect("proposal id");
        assert!(seen.insert(id.clone()), "proposal {id} queued twice");
    }
}

#[test]
fn tts_backpressure_budgets_epochs_and_stop_watch_hold_for_seeded_traffic() {
    let state = bare_state();
    let mut rng = Lcg::new(0x5eed_0004);
    let mut ids = Vec::new();
    let mut rxs = Vec::new();
    for i in 0..3 {
        let id = state
            .registry_lock()
            .unwrap()
            .register(&format!("phone-{i}"), Role::Interface, "127.0.0.1:1", 1, Instant::now())
            .unwrap();
        let (rx, queued) = state.interface_out_register(&id);
        assert_eq!(queued.load(Ordering::Acquire), 0);
        ids.push(id);
        rxs.push(rx);
    }
    let mut stop_rx = state.subscribe_tts_stop();
    let mut active = false;
    let mut epoch = 0u64;
    let mut expected_dropped = 0u64;
    let mut next_seq = 1u32;
    let mut last_stop_epoch = 0u64;
    for step in 0..160u64 {
        if rng.below(3) == 0 {
            // Stop via the watch.
            let reason = if rng.below(2) == 0 { "interrupt" } else { "stopped" };
            let phones = state.interface_tts_stop(reason);
            assert_eq!(phones, ids.len());
            assert!(stop_rx.has_changed().unwrap());
            let signal = stop_rx.borrow_and_update().clone().expect("stop signal");
            assert_eq!(signal.epoch, epoch);
            assert_eq!(signal.reason, reason);
            last_stop_epoch = signal.epoch;
            active = false;
            assert!(!state.interface_status().tts.speaking);
            continue;
        }
        // Push 1..=4 even-length PCM16 chunks.
        let count = 1 + rng.below(4) as usize;
        let chunks: Vec<TtsChunkInput> = (0..count)
            .map(|j| {
                let len = 2 + 2 * (rng.below(2048) as usize);
                TtsChunkInput {
                    codec: TtsCodec::Pcm16,
                    sample_rate: 16000,
                    timestamp_us: None,
                    payload: vec![(step as u8).wrapping_add(j as u8); len],
                }
            })
            .collect();
        let total_payload: usize = chunks.iter().map(|c| c.payload.len()).sum();
        let out = state.interface_say(chunks, step * 1000).unwrap();
        if !active {
            epoch += 1;
            assert_eq!(out.epoch, epoch, "new speech after stop must advance epoch");
            assert!(out.epoch > last_stop_epoch || epoch == 1);
        } else {
            assert_eq!(out.epoch, epoch, "active speech keeps its epoch");
        }
        active = true;
        assert_eq!(out.chunks, count);
        assert_eq!(out.seqs, (next_seq..next_seq + count as u32).collect::<Vec<_>>());
        next_seq += count as u32;
        assert_eq!(out.phones, ids.len());
        let attempts = ids.len() * count;
        assert_eq!(out.queued + out.dropped, attempts, "every enqueue counted once");
        expected_dropped += out.dropped as u64;
        let status = state.interface_status();
        assert_eq!(status.tts.speaking, true);
        assert_eq!(status.tts.epoch, epoch);
        assert_eq!(status.tts.dropped, expected_dropped);
        assert_eq!(status.tts.chunks_sent, u64::from(next_seq - 1));
        assert!(status.tts.queued_bytes_total <= MAX_TTS_QUEUED_BYTES_TOTAL);
        let sum: usize = status.phones.iter().map(|p| p.tts_queued_bytes).sum();
        assert_eq!(sum, status.tts.queued_bytes_total);
        for p in &status.phones {
            assert!(p.tts_queued_bytes <= MAX_TTS_QUEUED_BYTES_PER_PHONE);
        }
        assert!(total_payload > 0);
    }
    // Cleanup releases every queued byte from the aggregate budget.
    drop(rxs);
    for id in &ids {
        state.interface_out_unregister(id);
    }
    assert_eq!(state.interface_status().tts.queued_bytes_total, 0);
}
