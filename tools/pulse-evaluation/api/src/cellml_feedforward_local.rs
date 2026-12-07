use simumonde_pulse_api_probe::cellml_feedforward::{MAX_DOCUMENT, parse, preflight};
use std::io::Read as _;

pub(crate) fn check() -> Result<String, &'static str> {
    let mut body = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_DOCUMENT as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|_| "feedforward-input-unavailable")?;
    let plan = parse(&body).ok_or("invalid-reviewed-cellml-feedforward-plan")?;
    Ok(preflight(&plan))
}
