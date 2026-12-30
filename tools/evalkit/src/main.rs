//! evalkit CLI: `evalkit <subcommand> <request.json> <response.json>`.
//!
//! Reads one UTF-8 JSON request, writes one UTF-8 JSON response, exits 0 on
//! success; on any error prints a message on stderr, writes no response and
//! exits nonzero (1 for a kernel/request error, 2 for a usage error).
//! `evalkit --version` prints `evalkit <version>` and exits 0.

use std::env;
use std::fs;
use std::process::ExitCode;

fn usage() -> String {
    format!(
        "usage: evalkit <subcommand> <request.json> <response.json>\n\
         subcommands: {}\n\
         \x20      evalkit --version",
        evalkit::SUBCOMMANDS.join(", ")
    )
}

fn run(subcommand: &str, request_path: &str, response_path: &str) -> Result<(), String> {
    let raw = fs::read_to_string(request_path)
        .map_err(|e| format!("cannot read request '{}': {}", request_path, e))?;
    let request: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("invalid request JSON '{}': {}", request_path, e))?;
    let response = evalkit::dispatch(subcommand, &request)?;
    let text = serde_json::to_string(&response)
        .map_err(|e| format!("cannot serialize response: {}", e))?;
    fs::write(response_path, text.as_bytes())
        .map_err(|e| format!("cannot write response '{}': {}", response_path, e))?;
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() == 2 && (args[1] == "--version" || args[1] == "-V") {
        println!("evalkit {}", evalkit::VERSION);
        return ExitCode::SUCCESS;
    }
    if args.len() == 2 && (args[1] == "--help" || args[1] == "-h" || args[1] == "help") {
        println!("{}", usage());
        return ExitCode::SUCCESS;
    }
    if args.len() != 4 {
        eprintln!("{}", usage());
        return ExitCode::from(2);
    }
    let subcommand = &args[1];
    match run(subcommand, &args[2], &args[3]) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("evalkit {}: {}", subcommand, message);
            ExitCode::from(1)
        }
    }
}
