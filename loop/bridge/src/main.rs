//! `scarpa-bridge` binary entry point (thin wrapper around `scarpa_bridge::cli`).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = scarpa_bridge::cli::run_cli(&args);
    std::process::exit(code);
}
