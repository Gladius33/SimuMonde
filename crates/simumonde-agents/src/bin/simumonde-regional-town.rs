//! Offline entry point for the joined Central fiscal and household owner.
#[cfg(feature = "legacy-full")]
#[path = "support/regional_town_cli.rs"]
mod cli;

#[cfg(feature = "legacy-full")]
fn main() -> std::process::ExitCode {
    if let Err(error) = cli::run() {
        eprintln!("{error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(not(feature = "legacy-full"))]
fn main() -> std::process::ExitCode {
    eprintln!("simumonde-regional-town requires the legacy-full feature");
    std::process::ExitCode::FAILURE
}
