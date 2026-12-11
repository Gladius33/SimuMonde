//! Project a bounded continuation of the historical RNG, not a World tick.
use simumonde_core::rng::LegacyRng;
use std::io::{self, Write};
use std::num::NonZeroU32;

fn decimal(raw: &str) -> Option<u32> {
    if raw.is_empty()
        || raw.len() > 10
        || !raw.bytes().all(|b| b.is_ascii_digit())
        || (raw.len() > 1 && raw.starts_with('0'))
    {
        return None;
    }
    raw.parse().ok()
}

fn run<W: Write>(mut args: impl Iterator<Item = String>, mut out: W) -> io::Result<()> {
    let bad = || io::Error::new(io::ErrorKind::InvalidInput, "invalid state or draw count");
    let state = args
        .next()
        .and_then(|v| decimal(&v))
        .and_then(NonZeroU32::new)
        .ok_or_else(bad)?;
    let count = args
        .next()
        .and_then(|v| decimal(&v))
        .filter(|&n| n <= 4096)
        .ok_or_else(bad)?;
    if args.next().is_some() {
        return Err(bad());
    }
    let mut rng = LegacyRng::from_persisted_state(state);
    writeln!(out, "SMLRNG01\t{}\t{count}", state.get())?;
    for _ in 0..count {
        writeln!(out, "{}", rng.next_u32())?;
    }
    writeln!(out, "state\t{}", rng.state())
}

fn main() -> std::process::ExitCode {
    if run(
        std::env::args_os()
            .skip(1)
            .map(|a| a.into_string().unwrap_or_default()),
        io::stdout().lock(),
    )
    .is_err()
    {
        eprintln!("RNG continuation refused");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_cli_rejects_noncanonical_state_before_writing() {
        for args in [
            ["0", "1"],
            ["01", "1"],
            ["4294967296", "1"],
            ["1", "4097"],
            ["1", "-1"],
        ] {
            let mut out = Vec::new();
            assert!(run(args.map(String::from).into_iter(), &mut out).is_err());
            assert!(out.is_empty());
        }
    }

    #[test]
    fn rng_cli_emits_resumable_fixed_state_without_advancing_on_zero_draws() {
        let mut out = Vec::new();
        run(["1", "0"].map(String::from).into_iter(), &mut out).unwrap();
        assert_eq!(out, b"SMLRNG01\t1\t0\nstate\t1\n");
    }
}
