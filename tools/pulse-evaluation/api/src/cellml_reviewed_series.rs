//! A bounded observation request for an operator-pinned local CellML model.
//! The envelope contains no model bytes, arbitrary paths or patient parameters.

pub const SCHEMA: &str = "simumonde-cellml-reviewed-series-request-v1";
pub const RESULT: &str = "simumonde-cellml-reviewed-series-result-v1";
pub const ENGINE: &str = "libopencor-reviewed-series-1.20261113.0";
pub const SCOPE: &str = "operator-reviewed-mathematical-model-no-clinical-use";
pub const MAX_REQUEST: usize = 1024;
pub const MAX_REPLY: usize = 32768;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Channel<'a> {
    pub id: &'a str,
    pub unit: &'a str,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Request<'a> {
    pub profile_sha256: &'a str,
    pub step_ms: u32,
    pub steps: u32,
    pub channels: Vec<Channel<'a>>,
}

pub const MAX_CHANNELS: usize = 4;
pub const MAX_STEP_MS: u32 = 200;
pub const MAX_STEPS: u32 = 64;
pub const MAX_HORIZON_MS: u32 = 4000;

pub fn digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

fn label(text: &str) -> bool {
    (1..=36).contains(&text.len())
        && text.as_bytes()[0].is_ascii_lowercase()
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

fn integer(raw: &str) -> Option<u32> {
    if !raw.bytes().all(|b| b.is_ascii_digit())
        || raw.is_empty()
        || (raw.len() > 1 && raw.starts_with('0'))
    {
        return None;
    }
    raw.parse().ok()
}

pub fn parse(input: &[u8]) -> Option<Request<'_>> {
    if input.len() > MAX_REQUEST || !input.is_ascii() {
        return None;
    }
    let raw = std::str::from_utf8(input).ok()?.strip_suffix('\n')?;
    let mut parts = raw.split('\n');
    if parts.next()? != SCHEMA {
        return None;
    }
    let profile_sha256 = parts.next()?.strip_prefix("reviewed-profile-sha256\t")?;
    if !digest(profile_sha256) {
        return None;
    }
    let (step, steps) = parts.next()?.strip_prefix("grid-ms\t")?.split_once('\t')?;
    let step_ms = integer(step)?;
    let steps = integer(steps)?;
    if !(1..=MAX_STEP_MS).contains(&step_ms)
        || !(1..=MAX_STEPS).contains(&steps)
        || step_ms.checked_mul(steps)? > MAX_HORIZON_MS
    {
        return None;
    }
    let mut channels: Vec<Channel<'_>> = Vec::with_capacity(MAX_CHANNELS);
    for line in parts {
        let (id, unit) = line.strip_prefix("observe\t")?.split_once('\t')?;
        if channels.len() >= MAX_CHANNELS
            || !label(id)
            || !matches!(unit, "dimensionless" | "pa" | "l")
            || channels.iter().any(|channel| channel.id == id)
        {
            return None;
        }
        channels.push(Channel { id, unit });
    }
    (!channels.is_empty()).then_some(Request {
        profile_sha256,
        step_ms,
        steps,
        channels,
    })
}

pub fn preflight(req: &Request<'_>) -> String {
    use std::fmt::Write as _;
    let mut out = format!(
        "simumonde-cellml-reviewed-series-preflight-v1\t{}\tprofile-not-loaded\tno-model-executed\ngrid-ms\t{}\t{}\n",
        req.profile_sha256, req.step_ms, req.steps
    );
    for channel in &req.channels {
        writeln!(out, "observe\t{}\t{}", channel.id, channel.unit).unwrap();
    }
    out
}

/// Verify only transport integrity, exact caller order and finite native numbers.
/// The operator-reviewed profile supplies numerical comparison bounds in the worker.
pub fn verify(req: &Request<'_>, output: &[u8]) -> bool {
    (|| {
        if output.len() > MAX_REPLY || !output.is_ascii() {
            return None;
        }
        let text = std::str::from_utf8(output).ok()?.strip_suffix('\n')?;
        let mut lines = text.split('\n');
        let mut first = lines.next()?.split('\t');
        if first.next()? != RESULT
            || first.next()? != ENGINE
            || first.next()? != req.profile_sha256
            || !digest(first.next()?)
            || first.next()? != SCOPE
            || first.next().is_some()
        {
            return None;
        }
        for channel in &req.channels {
            let mut observed = lines.next()?.split('\t');
            if observed.next()? != "observe"
                || observed.next()? != channel.id
                || observed.next()? != channel.unit
                || observed.next().is_some()
            {
                return None;
            }
        }
        for i in 0..=req.steps {
            let mut fields = lines.next()?.split('\t');
            if fields.next()? != "row" || integer(fields.next()?)? != i * req.step_ms {
                return None;
            }
            for _ in 0..2 * req.channels.len() {
                let v = fields.next()?;
                if v.len() > 32 || !v.parse::<f64>().ok()?.is_finite() {
                    return None;
                }
            }
            if fields.next().is_some() {
                return None;
            }
        }
        let mut final_fields = lines.next()?.split('\t');
        if final_fields.next()? != "complete"
            || integer(final_fields.next()?)? != req.steps + 1
            || final_fields.next()? != "no-patient-treatment-or-outcomes"
            || final_fields.next().is_some()
            || lines.next().is_some()
        {
            return None;
        }
        Some(())
    })()
    .is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    const PIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn sample() -> String {
        format!(
            "{SCHEMA}\nreviewed-profile-sha256\t{PIN}\ngrid-ms\t100\t1\nobserve\taortic-pressure\tpa\n"
        )
    }

    #[test]
    fn reviewed_cellml_request_binds_profile_grid_and_order_without_model_bytes() {
        let body = format!("{}observe\tloop-volume\tl\n", sample());
        let req = parse(body.as_bytes()).unwrap();
        assert_eq!(req.profile_sha256, PIN);
        assert_eq!(req.channels.len(), 2);
        assert_eq!(req.channels[1].id, "loop-volume");
        assert!(preflight(&req).contains("profile-not-loaded\tno-model-executed"));
        for malformed in [
            sample().replace(PIN, "../model"),
            sample().replace(PIN, &PIN.to_uppercase()),
            sample().replace("100\t1", "200\t21"),
            sample().replace("100\t1", "010\t1"),
            sample().replace("100\t1", "100\t0"),
            format!("{}observe\taortic-pressure\tl\n", sample()),
            format!("{}observe\thttps://site.invalid\tpa\n", sample()),
            format!("{}age\t54\n", sample()),
            format!("{}model\t<xml/>\n", sample()),
        ] {
            assert!(parse(malformed.as_bytes()).is_none(), "{malformed}");
        }
    }

    #[test]
    fn reviewed_cellml_reply_requires_exact_grid_complete_finite_columns_and_scope() {
        let raw = sample();
        let req = parse(raw.as_bytes()).unwrap();
        let ready = format!(
            "{RESULT}\t{ENGINE}\t{PIN}\t{PIN}\t{SCOPE}\nobserve\taortic-pressure\tpa\nrow\t0\t1.0\t1.0\nrow\t100\t2.0\t2.0\ncomplete\t2\tno-patient-treatment-or-outcomes\n"
        );
        assert!(verify(&req, ready.as_bytes()));
        for invalid in [
            ready.replace("row\t100", "row\t101"),
            ready.replace("2.0\t2.0", "nan\t2.0"),
            ready.replace("2.0\t2.0", "2.0"),
            ready.replace("2.0\t2.0", "2.0\t2.0\t2.0"),
            ready.replace("aortic-pressure\tpa", "aortic-pressure\tmmhg"),
            ready.replace(PIN, "wrong"),
            ready.replace(SCOPE, "clinical"),
            ready.replace("complete\t2", "complete\t1"),
            format!("{ready}extra\n"),
        ] {
            assert!(!verify(&req, invalid.as_bytes()), "{invalid}");
        }
    }
}
