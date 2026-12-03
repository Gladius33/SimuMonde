//! Offline operator of the bounded regional fiscal demo checkpoint.
#[cfg(all(feature = "economy", feature = "navigation"))]
#[path = "support/regional_fiscal_cli.rs"]
mod regional;

#[cfg(all(feature = "economy", feature = "navigation"))]
fn main() -> std::process::ExitCode {
    if let Err(error) = regional::run() {
        eprintln!("regional fiscal: {error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(not(all(feature = "economy", feature = "navigation")))]
fn main() -> std::process::ExitCode {
    eprintln!("simumonde-regional-fiscal requires the economy and navigation features");
    std::process::ExitCode::FAILURE
}
