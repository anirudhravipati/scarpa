//! `scarpa-uninstall`: companion uninstaller binary (same crate/behavior as
//! the installed `scarpa-uninstall[.exe]` copy).

fn main() {
    std::process::exit(scarpa_install::cli::run_main(
        scarpa_install::cli::ProgramMode::Uninstaller,
    ));
}
