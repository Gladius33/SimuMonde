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
}
