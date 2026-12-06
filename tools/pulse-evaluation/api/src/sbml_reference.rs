//! Optional numeric reference contract, not a medical model or solver dependency.
pub const REQUEST_LIMIT: usize = 4096;
pub const RESPONSE_LIMIT: usize = 8192;
pub const REQUEST_SCHEMA: &str = "simumonde-inert-exchange-request-v1";
pub const PROGRAM_SCHEMA: &str = "simumonde-inert-exchange-program-v1";
pub const PROGRAM_RESULT: &str = "simumonde-native-inert-exchange-program-v1";
pub const PROGRAM_BOUNDARY: &str = "sample-before-rate-change";
const MAX_CHANGES: usize = 5;
pub const RESULT_SCHEMA: &str = "simumonde-native-inert-exchange-v1";
pub const SCOPE: &str = "inert-mathematical-reference-only";

#[derive(Debug)]
pub struct Case {
    pub a: f64,
    pub b: f64,
    pub rate: f64,
    pub grid: Vec<u32>,
    pub changes: Vec<(u32, f64)>,
}

fn decimal(s: &str) -> Option<f64> {
    let fraction = s.split_once('.');
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit());
    if s.len() > 24
        || !fraction.map_or_else(|| digits(s), |(whole, part)| digits(whole) && digits(part))
    {
        return None;
    }
    s.parse::<f64>().ok().filter(|x| x.is_finite())
}

fn time(s: &str) -> Option<u32> {
    if !(1..=6).contains(&s.len()) || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse::<u32>()
        .ok()
        .filter(|t| *t <= 120_000 && t.to_string() == s)
}

pub fn parse(raw: &[u8]) -> Option<Case> {
    if raw.len() > REQUEST_LIMIT || !raw.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(raw).ok()?.strip_suffix('\n')?;
    let mut rows = body.split('\n');
    let programmed = match rows.next()? {
        REQUEST_SCHEMA => false,
        PROGRAM_SCHEMA => true,
        _ => return None,
    };
    let initial: Vec<_> = rows.next()?.split('\t').collect();
    let ["initial-inert-amount", a, b] = initial.as_slice() else {
        return None;
    };
    let (a, b) = (decimal(a)?, decimal(b)?);
    let rate = decimal(rows.next()?.strip_prefix("forward-rate-per-sec\t")?)?;
    if !(0. < a + b && a + b <= 1e6 && (0. ..=3.).contains(&rate) && (programmed || rate > 0.)) {
        return None;
    }
    let mut grid = Vec::new();
    let mut changes = Vec::<(u32, f64)>::new();
    for row in rows {
        if let Some(command) = row.strip_prefix("change-rate\t") {
            if !programmed || !grid.is_empty() || changes.len() == MAX_CHANGES {
                return None;
            }
            let (at, level) = command.split_once('\t')?;
            let at = time(at)?;
            let level = decimal(level)?;
            if at == 0
                || !(0. ..=3.).contains(&level)
                || changes.last().is_some_and(|(previous, _)| at <= *previous)
            {
                return None;
            }
            changes.push((at, level));
        } else {
            let at = time(row.strip_prefix("sample-ms\t")?)?;
            if grid.len() == 24 || grid.last().map_or_else(|| at != 0, |p| *p >= at) {
                return None;
            }
            grid.push(at);
        }
    }
    if grid.len() < 2
        || (programmed
            && (changes.is_empty()
                || changes
                    .iter()
                    .any(|(at, _)| !grid.contains(at) || Some(at) == grid.last())))
    {
        return None;
    }
    Some(Case {
        a,
        b,
        rate,
        grid,
        changes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const REQUEST: &str = "simumonde-inert-exchange-request-v1\ninitial-inert-amount\t64\t8\nforward-rate-per-sec\t0.12\nsample-ms\t0\nsample-ms\t500\nsample-ms\t1300\n";
    #[test]
    fn inert_sbml_preflight_admits_only_a_bounded_numerical_document() {
        assert_eq!(parse(REQUEST.as_bytes()).unwrap().grid, [0, 500, 1300]);
        for invalid in [
            REQUEST.replace("64", "-0"),
            REQUEST.replace("0.12", "NaN"),
            REQUEST.replace("500", "0500"),
            format!("{REQUEST}model\thttps://example.invalid/a.sbml\n"),
            REQUEST.replace("initial-inert-amount", "patient-mass"),
        ] {
            assert!(parse(invalid.as_bytes()).is_none());
        }
    }
}

#[derive(Debug)]
pub struct NumericSample {
    pub offset_ms: u32,
    pub native_time_sec: f64,
    pub a: f64,
    pub b: f64,
}

pub fn verify(raw: &[u8], case: &Case) -> Option<Vec<NumericSample>> {
    if raw.len() > RESPONSE_LIMIT || !raw.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(raw).ok()?.strip_suffix('\n')?;
    let mut rows = body.split('\n');
    let model_header = if case.changes.is_empty() {
        format!("{RESULT_SCHEMA}\tlibroadrunner-cvode\t2.11.0\t{SCOPE}")
    } else {
        format!("{PROGRAM_RESULT}\tlibroadrunner-cvode\t2.11.0\t{SCOPE}\t{PROGRAM_BOUNDARY}")
    };
    if rows.next()? != model_header || rows.next()? != "units\telapsed-ms\tmodel-sec\tmol" {
        return None;
    }
    let total = case.a + case.b;
    let limit = 2e-8 * total.max(1.);
    let finite = |s: &str| {
        if s.len() > 40 {
            return None;
        }
        s.parse::<f64>().ok().filter(|x| x.is_finite())
    };
    let mut valid = Vec::with_capacity(case.grid.len());
    let mut previous: Option<(f64, f64)> = None;
    let mut exposure = 0.0;
    let mut previous_ms = 0u32;
    let mut rate = case.rate;
    let mut events = case.changes.iter().peekable();
    for &offset_ms in &case.grid {
        let fields: Vec<_> = rows.next()?.split('\t').collect();
        let ["sample", raw_ms, native, a, b] = fields.as_slice() else {
            return None;
        };
        let (native_time_sec, a, b) = (finite(native)?, finite(a)?, finite(b)?);
        let t = f64::from(offset_ms) / 1000.;
        let expected_a = if case.changes.is_empty() {
            case.a * (-case.rate * t).exp()
        } else {
            exposure += rate * f64::from(offset_ms.checked_sub(previous_ms)?) / 1000.;
            case.a * (-exposure).exp()
        };
        let expected_b = case.b + (case.a - expected_a);
        if time(raw_ms)? != offset_ms
            || (native_time_sec - t).abs() > 1e-12
            || a.min(b) < -limit
            || ((a + b) - total).abs() > limit
            || (a - expected_a).abs() > limit
            || (b - expected_b).abs() > limit
            || previous.is_some_and(|(pa, pb)| pa + limit < a || pb - limit > b)
        {
            return None;
        }
        previous = Some((a, b));
        previous_ms = offset_ms;
        if events.peek().is_some_and(|(at, _)| *at == offset_ms) {
            let (expected_at, expected_rate) = events.next()?;
            let fields: Vec<_> = rows.next()?.split('\t').collect();
            let ["rate-applied", raw_ms, raw_rate, PROGRAM_BOUNDARY] = fields.as_slice() else {
                return None;
            };
            if time(raw_ms)? != *expected_at
                || finite(raw_rate)?.to_bits() != expected_rate.to_bits()
            {
                return None;
            }
            rate = *expected_rate;
        }
        valid.push(NumericSample {
            offset_ms,
            native_time_sec,
            a,
            b,
        });
    }
    if events.next().is_some()
        || rows.next()? != format!("complete\t{}", case.grid.len())
        || rows.next().is_some()
    {
        return None;
    }
    Some(valid)
}

#[cfg(test)]
mod solver_contract_tests {
    use super::*;
    #[test]
    fn inert_sbml_parent_rejects_conserved_but_incorrect_trajectories() {
        let request = b"simumonde-inert-exchange-request-v1\ninitial-inert-amount\t64\t8\nforward-rate-per-sec\t0.12\nsample-ms\t0\nsample-ms\t500\n";
        let case = parse(request).unwrap();
        let a = 64. * (-0.12_f64 * 0.5).exp();
        let b = 72. - a;
        let correct = format!(
            "{RESULT_SCHEMA}\tlibroadrunner-cvode\t2.11.0\t{SCOPE}\nunits\telapsed-ms\tmodel-sec\tmol\nsample\t0\t0\t64\t8\nsample\t500\t0.5\t{a}\t{b}\ncomplete\t2\n"
        );
        assert_eq!(verify(correct.as_bytes(), &case).unwrap().len(), 2);
        let forged = correct.replace(&format!("\t{a}\t{b}\n"), "\t63\t9\n");
        assert!(verify(forged.as_bytes(), &case).is_none());
        let forged = correct.replace("500\t0.5", "500\t0.50001");
        assert!(verify(forged.as_bytes(), &case).is_none());
    }
    #[test]
    fn inert_sbml_program_binds_pause_restart_and_observe_before_change() {
        let request = concat!(
            "simumonde-inert-exchange-program-v1\ninitial-inert-amount\t4\t8\n",
            "forward-rate-per-sec\t0.27\nchange-rate\t500\t0\nchange-rate\t1000\t1.3\n",
            "sample-ms\t0\nsample-ms\t500\nsample-ms\t700\nsample-ms\t1000\nsample-ms\t1400\n"
        );
        let case = parse(request.as_bytes()).unwrap();
        assert_eq!(case.changes, [(500, 0.), (1000, 1.3)]);
        for wrong in [
            request.replace("change-rate\t500", "change-rate\t499"),
            request.replace("change-rate\t1000\t1.3", "change-rate\t1400\t1.3"),
            request.replace("change-rate\t1000\t1.3", "change-rate\t500\t1.3"),
            request.replace("change-rate\t500\t0", "change-rate\t500\t-0.1"),
        ] {
            assert!(parse(wrong.as_bytes()).is_none());
        }
        let held = 4. * (-0.135_f64).exp();
        let resumed = 4. * (-0.655_f64).exp();
        let mut valid = format!(
            "{PROGRAM_RESULT}\tlibroadrunner-cvode\t2.11.0\t{SCOPE}\t{PROGRAM_BOUNDARY}\nunits\telapsed-ms\tmodel-sec\tmol\n"
        );
        for (t, a, change) in [
            (0, 4., None),
            (500, held, Some(0.)),
            (700, held, None),
            (1000, held, Some(1.3)),
            (1400, resumed, None),
        ] {
            valid.push_str(&format!(
                "sample\t{t}\t{}\t{a}\t{}\n",
                f64::from(t) / 1000.,
                12. - a
            ));
            if let Some(rate) = change {
                valid.push_str(&format!("rate-applied\t{t}\t{rate}\t{PROGRAM_BOUNDARY}\n"));
            }
        }
        valid.push_str("complete\t5\n");
        assert_eq!(verify(valid.as_bytes(), &case).unwrap().len(), 5);
        for bad in [
            valid.replace("rate-applied\t500\t0", "rate-applied\t500\t1"),
            valid.replace("sample\t700\t0.7", "sample\t700\t0.71"),
            valid.replace(
                &format!("sample\t700\t0.7\t{held}"),
                "sample\t700\t0.7\t4.0",
            ),
            valid.replace(&format!("rate-applied\t500\t0\t{PROGRAM_BOUNDARY}\n"), ""),
            valid.replace(PROGRAM_BOUNDARY, "change-before-sample"),
        ] {
            assert!(verify(bad.as_bytes(), &case).is_none());
        }
    }
}

pub const PAIR_SCHEMA: &str = "simumonde-inert-program-pair-v1";
pub const PAIR_LIMIT: usize = 2 * REQUEST_LIMIT + 96;

pub struct ProgramPair<'a> {
    pub control: &'a [u8],
    pub alternative: &'a [u8],
    pub first_distinct_interval_start_ms: u32,
}

pub fn parse_program_pair(raw: &[u8]) -> Option<ProgramPair<'_>> {
    if raw.len() > PAIR_LIMIT || !raw.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(raw)
        .ok()?
        .strip_prefix("simumonde-inert-program-pair-v1\ncontrol\n")?;
    let (control, alternative) = body.split_once("\nalternative\n")?;
    let control = &raw[raw.len() - body.len()..][..control.len() + 1];
    let alternative = alternative.as_bytes();
    let a = parse(control)?;
    let b = parse(alternative)?;
    if a.changes.is_empty() || b.changes.is_empty() || a.a != b.a || a.b != b.b || a.grid != b.grid
    {
        return None;
    }
    let mut ar = a.rate;
    let mut br = b.rate;
    let mut ae = a.changes.iter().peekable();
    let mut be = b.changes.iter().peekable();
    for &ts in &a.grid[..a.grid.len() - 1] {
        if ae.peek().is_some_and(|(t, _)| *t == ts) {
            ar = ae.next()?.1;
        }
        if be.peek().is_some_and(|(t, _)| *t == ts) {
            br = be.next()?.1;
        }
        if ar != br {
            return Some(ProgramPair {
                control,
                alternative,
                first_distinct_interval_start_ms: ts,
            });
        }
    }
    None
}

#[cfg(test)]
mod pair_tests {
    use super::*;
    const SIDE: &str = concat!(
        "simumonde-inert-exchange-program-v1\ninitial-inert-amount\t4\t8\n",
        "forward-rate-per-sec\t0.27\nchange-rate\t500\t0\nchange-rate\t1000\t1.3\n",
        "sample-ms\t0\nsample-ms\t500\nsample-ms\t700\nsample-ms\t1000\nsample-ms\t1400\n"
    );

    #[test]
    fn inert_pair_requires_identical_start_grid_and_effectively_distinct_timeline() {
        let case = |b: &str| format!("{PAIR_SCHEMA}\ncontrol\n{SIDE}alternative\n{b}");
        let other = SIDE.replace("500\t0", "500\t0.4");
        let text = case(&other);
        let pair = parse_program_pair(text.as_bytes()).unwrap();
        assert_eq!(pair.control, SIDE.as_bytes());
        assert_eq!(pair.alternative, other.as_bytes());
        assert_eq!(pair.first_distinct_interval_start_ms, 500);
        for invalid in [
            case(SIDE),
            case(&SIDE.replace("500\t0", "500\t0.0")),
            case(&other.replace("amount\t4", "amount\t5")),
            case(&other.replace("sample-ms\t700", "sample-ms\t701")),
            case(&other.replace("program-v1", "request-v1")),
        ] {
            assert!(parse_program_pair(invalid.as_bytes()).is_none());
        }
    }
}
