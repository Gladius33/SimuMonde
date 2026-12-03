//! Offline operator demo of the paired regional cash and service owner.
#[cfg(all(
    feature = "economy",
    feature = "navigation",
    feature = "behavior",
    feature = "social"
))]
#[path = "support/paired_market_cli.rs"]
mod cli;

#[cfg(all(
    feature = "economy",
    feature = "navigation",
    feature = "behavior",
    feature = "social"
))]
fn main() -> std::process::ExitCode {
    if let Err(error) = cli::run() {
        eprintln!("{error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(not(all(
    feature = "economy",
    feature = "navigation",
    feature = "behavior",
    feature = "social"
)))]
fn main() -> std::process::ExitCode {
    eprintln!("simumonde-paired-market requires economy,navigation,behavior,social");
    std::process::ExitCode::FAILURE
}
