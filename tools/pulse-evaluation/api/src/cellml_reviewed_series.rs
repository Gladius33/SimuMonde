//! A bounded observation request for an operator-pinned local CellML model.
//! The envelope contains no model bytes, arbitrary paths or patient parameters.

pub const SCHEMA: &str = "simumonde-cellml-reviewed-series-request-v1";
pub const VOLUME_SCHEMA: &str = "simumonde-cellml-strict-volume-observation-request-v1";
pub const VOLUME_RESULT: &str = "simumonde-cellml-strict-volume-observation-result-v1";
pub const VOLUME_SCOPE: &str = "direct-built-in-litre-no-scale-no-clinical-use";
pub const CLOCKED_VOLUME_SCHEMA: &str = "simumonde-cellml-volume-clocked-observation-request-v1";
pub const CLOCKED_VOLUME_RESULT: &str = "simumonde-cellml-volume-clocked-observation-result-v1";
pub const CLOCKED_SEGMENT_SCHEMA: &str = "simumonde-cellml-volume-clocked-segment-request-v1";
pub const CLOCKED_SEGMENT_RESULT: &str = "simumonde-cellml-volume-clocked-segment-result-v1";
pub const RESULT: &str = "simumonde-cellml-reviewed-series-result-v1";
pub const INITIAL_SCHEMA: &str = "simumonde-cellml-reviewed-initial-series-request-v1";
pub const INITIAL_RESULT: &str = "simumonde-cellml-reviewed-initial-series-result-v1";
pub const SEGMENT_SCHEMA: &str = "simumonde-cellml-reviewed-offset-segment-request-v1";
pub const SEGMENT_RESULT: &str = "simumonde-cellml-reviewed-offset-segment-result-v1";
pub const ENGINE: &str = "libopencor-reviewed-series-1.20261113.0";
pub const SCOPE: &str = "operator-reviewed-mathematical-model-no-clinical-use";
pub const MAX_REQUEST: usize = 1024;
pub const MAX_REPLY: usize = 32768;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Channel<'a> {
    pub id: &'a str,
    pub unit: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Initial<'a> {
    pub id: &'a str,
    pub unit: &'a str,
    pub micros: i32,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Request<'a> {
    pub profile_sha256: &'a str,
    pub start_ms: u32,
    pub step_ms: u32,
    pub steps: u32,
    pub strict_volume: bool,
    pub model_clock: Option<&'a str>,
    pub channels: Vec<Channel<'a>>,
    pub initial: Vec<Initial<'a>>,
}

pub const MAX_CHANNELS: usize = 4;
pub const MAX_INITIAL: usize = 4;
pub const MAX_ABS_MICROS: u32 = 2_000_000_000;
pub const MAX_STEP_MS: u32 = 200;
pub const MAX_STEPS: u32 = 64;
pub const MAX_HORIZON_MS: u32 = 4000;
pub const MAX_ABSOLUTE_MS: u32 = 60_000;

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

pub(crate) fn signed_micros(raw: &str) -> Option<i32> {
    let (sign, digits) = raw.strip_prefix('-').map_or((1, raw), |value| (-1, value));
    let magnitude = integer(digits)?;
    if magnitude > MAX_ABS_MICROS || (sign < 0 && magnitude == 0) {
        return None;
    }
    Some(sign * i32::try_from(magnitude).ok()?)
}

pub fn parse(input: &[u8]) -> Option<Request<'_>> {
    if input.len() > MAX_REQUEST || !input.is_ascii() {
        return None;
    }
    let raw = std::str::from_utf8(input).ok()?.strip_suffix('\n')?;
    let mut parts = raw.split('\n');
    let (initial_mode, explicit_start, strict_volume, clocked) = match parts.next()? {
        SCHEMA => (false, false, false, false),
        INITIAL_SCHEMA => (true, false, false, false),
        SEGMENT_SCHEMA => (true, true, false, false),
        VOLUME_SCHEMA => (false, false, true, false),
        CLOCKED_VOLUME_SCHEMA => (false, false, true, true),
        CLOCKED_SEGMENT_SCHEMA => (true, true, false, true),
        _ => return None,
    };
    let profile_sha256 = parts.next()?.strip_prefix("reviewed-profile-sha256\t")?;
    if !digest(profile_sha256) {
        return None;
    }
    let model_clock = if clocked {
        let clock = parts.next()?.strip_prefix("model-clock\t")?;
        if !matches!(clock, "second" | "minute") {
            return None;
        }
        Some(clock)
    } else {
        None
    };
    let start_ms = if explicit_start {
        let start = integer(parts.next()?.strip_prefix("segment-start-ms\t")?)?;
        if start == 0 || start >= MAX_ABSOLUTE_MS {
            return None;
        }
        start
    } else {
        0
    };
    let (step, steps) = parts.next()?.strip_prefix("grid-ms\t")?.split_once('\t')?;
    let step_ms = integer(step)?;
    let steps = integer(steps)?;
    if !(1..=MAX_STEP_MS).contains(&step_ms)
        || !(1..=MAX_STEPS).contains(&steps)
        || step_ms.checked_mul(steps)? > MAX_HORIZON_MS
        || start_ms.checked_add(step_ms * steps)? > MAX_ABSOLUTE_MS
    {
        return None;
    }
    let mut channels: Vec<Channel<'_>> = Vec::with_capacity(MAX_CHANNELS);
    let mut initial: Vec<Initial<'_>> = Vec::with_capacity(MAX_INITIAL);
    for line in parts {
        if let Some(fields) = line.strip_prefix("initial-micro\t") {
            if !initial_mode || !channels.is_empty() || initial.len() >= MAX_INITIAL {
                return None;
            }
            let (id, tail) = fields.split_once('\t')?;
            let (unit, raw) = tail.split_once('\t')?;
            let micros = signed_micros(raw)?;
            if !label(id)
                || !matches!(unit, "dimensionless" | "per-sec" | "l")
                || (unit == "l" && micros < 0)
                || initial.iter().any(|entry| entry.id == id)
            {
                return None;
            }
            initial.push(Initial { id, unit, micros });
            continue;
        }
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
    if strict_volume && (channels.len() != 1 || channels[0].unit != "l") {
        return None;
    }
    if clocked
        && explicit_start
        && (initial.len() != 1
            || initial[0].unit != "l"
            || channels.len() != 1
            || channels[0].unit != "l")
    {
        return None;
    }
    (!channels.is_empty() && initial_mode != initial.is_empty()).then_some(Request {
        profile_sha256,
        start_ms,
        step_ms,
        steps,
        strict_volume,
        model_clock,
        channels,
        initial,
    })
}

pub fn preflight(req: &Request<'_>) -> String {
    use std::fmt::Write as _;
    let mut out = format!(
        "simumonde-cellml-reviewed-series-preflight-v1\t{}\tprofile-not-loaded\tno-model-executed\n",
        req.profile_sha256
    );
    if req.strict_volume {
        writeln!(out, "scope\t{VOLUME_SCOPE}").unwrap();
    }
    if let Some(clock) = req.model_clock {
        writeln!(
            out,
            "model-clock\t{clock}\toperator-source-unit-not-yet-verified"
        )
        .unwrap();
    }
    if req.start_ms != 0 {
        writeln!(out, "segment-start-ms\t{}", req.start_ms).unwrap();
    }
    writeln!(out, "grid-ms\t{}\t{}", req.step_ms, req.steps).unwrap();
    for setting in &req.initial {
        writeln!(
            out,
            "initial-micro\t{}\t{}\t{}",
            setting.id, setting.unit, setting.micros
        )
        .unwrap();
    }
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
        let expected = if req.strict_volume {
            if req.model_clock.is_some() {
                CLOCKED_VOLUME_RESULT
            } else {
                VOLUME_RESULT
            }
        } else if req.start_ms != 0 {
            if req.model_clock.is_some() {
                CLOCKED_SEGMENT_RESULT
            } else {
                SEGMENT_RESULT
            }
        } else if req.initial.is_empty() {
            RESULT
        } else {
            INITIAL_RESULT
        };
        if first.next()? != expected
            || first.next()? != ENGINE
            || first.next()? != req.profile_sha256
            || !digest(first.next()?)
            || first.next()?
                != if req.strict_volume {
                    VOLUME_SCOPE
                } else {
                    SCOPE
                }
            || first.next().is_some()
        {
            return None;
        }
        if let Some(clock) = req.model_clock {
            let seconds = if clock == "minute" { 60 } else { 1 };
            if lines.next()? != format!("model-clock\t{clock}\tseconds-per-unit\t{seconds}") {
                return None;
            }
        }
        if req.start_ms != 0 {
            let time = lines.next()?.strip_prefix("segment-start-ms\t")?;
            if integer(time)? != req.start_ms {
                return None;
            }
        }
        for setting in &req.initial {
            let mut echo = lines.next()?.split('\t');
            if echo.next()? != "applied-initial-micro"
                || echo.next()? != setting.id
                || echo.next()? != setting.unit
                || signed_micros(echo.next()?)? != setting.micros
                || echo.next().is_some()
            {
                return None;
            }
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
        let direct_volumes = req.strict_volume || req.initial.iter().any(|entry| entry.unit == "l");
        for i in 0..=req.steps {
            let mut fields = lines.next()?.split('\t');
            if fields.next()? != "row"
                || integer(fields.next()?)? != req.start_ms.checked_add(i * req.step_ms)?
            {
                return None;
            }
            for channel in &req.channels {
                for _ in 0..2 {
                    let v = fields.next()?;
                    let value = v.parse::<f64>().ok()?;
                    if v.len() > 32
                        || !value.is_finite()
                        || (direct_volumes
                            && channel.unit == "l"
                            && !(0. ..=2000.).contains(&value))
                    {
                        return None;
                    }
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

#[cfg(test)]
mod initial_tests {
    use super::*;
    const PIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    fn seed() -> String {
        format!(
            "{INITIAL_SCHEMA}\nreviewed-profile-sha256\t{PIN}\ngrid-ms\t100\t1\ninitial-micro\ta-source\tdimensionless\t125000\ninitial-micro\ttransfer\tper-sec\t400000\nobserve\taortic-pressure\tpa\n"
        )
    }

    #[test]
    fn reviewed_cellml_initial_request_requires_explicit_canonical_units_values_and_order() {
        let body = seed();
        let req = parse(body.as_bytes()).unwrap();
        assert_eq!(req.initial[0].micros, 125000);
        assert_eq!(req.initial[1].unit, "per-sec");
        assert!(preflight(&req).contains("initial-micro\ttransfer\tper-sec\t400000"));
        for bad in [
            body.replace(INITIAL_SCHEMA, SCHEMA),
            body.replace("125000", "0125000"),
            body.replace("125000", "-0"),
            body.replace("125000", "2000000001"),
            body.replace("125000", "0.125"),
            body.replace("a-source\tdimensionless", "a-source\tkg"),
            body.replace("transfer\tper-sec", "a-source\tper-sec"),
            body.replace("initial-micro\ttransfer", "initial-micro-at-5\ttransfer"),
            format!("{body}initial-micro\tlate\tdimensionless\t0\n"),
            format!(
                "{INITIAL_SCHEMA}\nreviewed-profile-sha256\t{PIN}\ngrid-ms\t100\t1\nobserve\tpressure\tpa\n"
            ),
        ] {
            assert!(parse(bad.as_bytes()).is_none(), "{bad}");
        }
    }

    #[test]
    fn reviewed_cellml_initial_reply_cannot_claim_partial_or_changed_initial_assignments() {
        let seed = seed();
        let req = parse(seed.as_bytes()).unwrap();
        let reply = format!(
            "{}\t{}\t{}\t{}\t{}\n{}",
            INITIAL_RESULT,
            ENGINE,
            PIN,
            PIN,
            SCOPE,
            concat!(
                "applied-initial-micro\ta-source\tdimensionless\t125000\n",
                "applied-initial-micro\ttransfer\tper-sec\t400000\n",
                "observe\taortic-pressure\tpa\n",
                "row\t0\t1.0\t1.0\nrow\t100\t2.0\t2.0\n",
                "complete\t2\tno-patient-treatment-or-outcomes\n"
            )
        );
        assert!(verify(&req, reply.as_bytes()));
        for invalid in [
            reply.replace(INITIAL_RESULT, RESULT),
            reply.replace("125000", "125001"),
            reply.replace("applied-initial-micro\ttransfer\tper-sec\t400000\n", ""),
            reply.replace("transfer\tper-sec", "transfer\tdimensionless"),
            reply.replace("125000", "+125000"),
            reply.replace("row\t100", "row\t0"),
        ] {
            assert!(!verify(&req, invalid.as_bytes()), "{invalid}");
        }
    }
}

#[cfg(test)]
mod offset_tests {
    use super::*;
    const PIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    fn segment() -> String {
        format!(
            "{SEGMENT_SCHEMA}\nreviewed-profile-sha256\t{PIN}\nsegment-start-ms\t1000\ngrid-ms\t500\t2\n"
        ) + "initial-micro\ta-source\tdimensionless\t900000\nobserve\tp\tdimensionless\n"
    }

    #[test]
    fn reviewed_cellml_segment_binds_explicit_nonzero_origin_and_bounded_end() {
        let body = segment().replace("500\t2", "100\t2");
        let req = parse(body.as_bytes()).unwrap();
        assert_eq!((req.start_ms, req.step_ms, req.steps), (1000, 100, 2));
        assert!(preflight(&req).contains("segment-start-ms\t1000\ngrid-ms\t100\t2"));
        for bad in [
            body.replace("segment-start-ms\t1000", "segment-start-ms\t0"),
            body.replace("segment-start-ms\t1000", "segment-start-ms\t01000"),
            body.replace("segment-start-ms\t1000", "segment-start-ms\t59999"),
            body.replace("segment-start-ms\t1000", "segment-start-ms\t60001"),
            body.replace("segment-start-ms\t1000\n", ""),
            body.replace(SEGMENT_SCHEMA, INITIAL_SCHEMA),
            body.replace("initial-micro\ta-source\tdimensionless\t900000\n", ""),
        ] {
            assert!(parse(bad.as_bytes()).is_none(), "{bad}");
        }
    }

    #[test]
    fn reviewed_cellml_segment_refuses_time_zero_reset_and_requires_absolute_rows() {
        let body = segment().replace("500\t2", "100\t2");
        let req = parse(body.as_bytes()).unwrap();
        let reply = format!(
            "{}\t{}\t{}\t{}\t{}\n{}",
            SEGMENT_RESULT,
            ENGINE,
            PIN,
            PIN,
            SCOPE,
            concat!(
                "segment-start-ms\t1000\n",
                "applied-initial-micro\ta-source\tdimensionless\t900000\n",
                "observe\tp\tdimensionless\n",
                "row\t1000\t0.9\t0.9\nrow\t1100\t0.95\t0.95\nrow\t1200\t1.0\t1.0\n",
                "complete\t3\tno-patient-treatment-or-outcomes\n"
            )
        );
        assert!(verify(&req, reply.as_bytes()));
        for invalid in [
            reply.replace("row\t1000", "row\t0"),
            reply.replace("segment-start-ms\t1000", "segment-start-ms\t1001"),
            reply.replace(SEGMENT_RESULT, INITIAL_RESULT),
            reply.replace("row\t1100", "row\t1000"),
            reply.replace("row\t1200", "row\t1199"),
        ] {
            assert!(!verify(&req, invalid.as_bytes()), "{invalid}");
        }
    }
}
