//! Optional numeric reference contract, not a medical model or solver dependency.
pub const REQUEST_LIMIT: usize = 4096;
pub const RESPONSE_LIMIT: usize = 8192;
pub const REQUEST_SCHEMA: &str = "simumonde-inert-exchange-request-v1";
pub const RESULT_SCHEMA: &str = "simumonde-native-inert-exchange-v1";
pub const SCOPE: &str = "inert-mathematical-reference-only";

#[derive(Debug)]
pub struct Case {
    pub a: f64,
    pub b: f64,
    pub rate: f64,
    pub grid: Vec<u32>,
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
    if rows.next()? != REQUEST_SCHEMA {
        return None;
    }
    let initial: Vec<_> = rows.next()?.split('\t').collect();
    let ["initial-inert-amount", a, b] = initial.as_slice() else {
        return None;
    };
    let (a, b) = (decimal(a)?, decimal(b)?);
    let rate = decimal(rows.next()?.strip_prefix("forward-rate-per-sec\t")?)?;
    if !(0. < a + b && a + b <= 1e6 && 0. < rate && rate <= 3.) {
        return None;
    }
    let mut grid = Vec::new();
    for row in rows {
        let t = time(row.strip_prefix("sample-ms\t")?)?;
        if grid.len() == 24 || grid.last().map_or_else(|| t != 0, |p| *p >= t) {
            return None;
        }
        grid.push(t);
    }
    (grid.len() >= 2).then_some(Case { a, b, rate, grid })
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
    if rows.next()? != format!("{RESULT_SCHEMA}\tlibroadrunner-cvode\t2.11.0\t{SCOPE}")
        || rows.next()? != "units\telapsed-ms\tmodel-sec\tmol"
    {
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
    for &offset_ms in &case.grid {
        let fields: Vec<_> = rows.next()?.split('\t').collect();
        let ["sample", raw_ms, native, a, b] = fields.as_slice() else {
            return None;
        };
        let (native_time_sec, a, b) = (finite(native)?, finite(a)?, finite(b)?);
        let t = f64::from(offset_ms) / 1000.;
        let expected_a = case.a * (-case.rate * t).exp();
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
        valid.push(NumericSample {
            offset_ms,
            native_time_sec,
            a,
            b,
        });
    }
    if rows.next()? != format!("complete\t{}", case.grid.len()) || rows.next().is_some() {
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
