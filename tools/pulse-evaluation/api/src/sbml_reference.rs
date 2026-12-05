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
