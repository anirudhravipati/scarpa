//! evalkit — native ports of the hot numeric kernels of scripts/design-eval.py.
//!
//! Every kernel is a bit-exact port of a named Python function/loop in the
//! harness (see README.md for the exact source lines). The harness calls the
//! binary as `evalkit <subcommand> <request.json> <response.json>`; the library
//! entry point [`dispatch`] is the same code path the binary uses.

pub mod grey;
pub mod highlight;
pub mod jsonutil;
pub mod palette;
pub mod pngdiff;
pub mod pngimg;
pub mod svgscan;
pub mod textink;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Every subcommand the binary understands.
pub const SUBCOMMANDS: &[&str] = &[
    "png-diff",
    "highlight-count",
    "palette-counts",
    "grey-indicator",
    "text-ink",
    "svg-colour-scan",
];

/// Run one subcommand on a parsed JSON request, returning the JSON response.
pub fn dispatch(subcommand: &str, request: &serde_json::Value) -> Result<serde_json::Value, String> {
    match subcommand {
        "png-diff" => pngdiff::run(request),
        "highlight-count" => highlight::run(request),
        "palette-counts" => palette::run(request),
        "grey-indicator" => grey::run(request),
        "text-ink" => textink::run(request),
        "svg-colour-scan" => svgscan::run(request),
        other => Err(format!(
            "unknown subcommand '{}' (expected one of: {})",
            other,
            SUBCOMMANDS.join(", ")
        )),
    }
}
