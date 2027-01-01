//! `scarpa-install`: self-extracting installer stub and (when its file name is
//! `scarpa-uninstall[.exe]`, e.g. the installed companion copy) uninstaller.

use scarpa_install::cli::{run_main, ProgramMode};

fn main() {
    let default = ProgramMode::Installer;
    let mode = match std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()))
    {
        Some(stem) if stem == "scarpa-uninstall" => ProgramMode::Uninstaller,
        _ => default,
    };
    std::process::exit(run_main(mode));
}
