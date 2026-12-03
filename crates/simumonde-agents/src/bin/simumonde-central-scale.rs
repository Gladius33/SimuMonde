//! Offline entry point for the bounded synthetic Central household scenario.
#[cfg(feature = "legacy-full")]
#[path = "support/central_scale_cli.rs"]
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
    eprintln!("simumonde-central-scale requires the legacy-full feature");
    std::process::ExitCode::FAILURE
}
