//! `scarpa-eval` — Rust eval/E2E harness for the Scarpa paper loop.
//!
//! The harness drives the frozen `scarpa-sense` / `scarpa-loop` CLI contract
//! (`docs/paper-loop/v0-contract.md`) end to end on deterministic scenarios,
//! asserts exact predicates, tolerances, honesty/register rules and byte
//! determinism, records timings, and writes `build/eval-report.json`
//! (`scarpa.eval/1`). No Python, no network, no LLM in the measurement path.

pub mod command;
pub mod dxfgen;
pub mod eval_report;
pub mod geom;
pub mod model;
pub mod report;
pub mod runner;
pub mod scenarios;
pub mod svg;
