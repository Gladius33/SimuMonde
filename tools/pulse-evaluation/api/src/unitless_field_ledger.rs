//! Optional purely mathematical stock handoff, not a medical model or provider combination.
use crate::sbml_reference::{NumericSample, REQUEST_SCHEMA};
use std::fmt::Write as _;

pub const REQUEST: &str = "simumonde-unitless-field-ledger-study-v1";
pub const FIELD_INPUT: &str = "simumonde-inert-field-ledger-input-v1";
pub const MAX_INPUT: usize = 100;
pub const STEPS: usize = 9;
pub const N: usize = 8;
pub const SCALE: u64 = 1_000_000_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Study(u16);

pub fn parse(input: &[u8]) -> Option<Study> {
    if input.len() > MAX_INPUT || !input.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(input).ok()?.strip_suffix('\n')?;
    let (schema, coefficient) = body.split_once('\n')?;
    if schema != REQUEST {
        return None;
    }
    Some(Study(
        match coefficient.strip_prefix("source-coefficient-milli\t")? {
            "125" => 125,
            "250" => 250,
            "500" => 500,
            _ => return None,
        },
    ))
}

impl Study {
    pub fn sbml_request(self) -> String {
        let amount = match self.0 {
            125 => "0.125",
            250 => "0.25",
            _ => "0.5",
        };
        let mut output = format!(
            "{REQUEST_SCHEMA}\ninitial-inert-amount\t1\t0\nforward-rate-per-sec\t{amount}\n"
        );
        for i in 0..STEPS {
            writeln!(&mut output, "sample-ms\t{}", i * 125).unwrap();
        }
        output
    }
}

pub fn source_ledger(study: Study, observed: &[NumericSample]) -> Option<[u64; STEPS]> {
    if observed.len() != STEPS {
        return None;
    }
    let mut ledger = [0; STEPS];
    let rate = f64::from(study.0) / 1000.;
    let bound = 2e-8;
    for (i, s) in observed.iter().enumerate() {
        let ms = u32::try_from(i).ok()? * 125;
        let t = f64::from(ms) / 1000.;
        let exact = (-rate * t).exp();
        if s.offset_ms != ms
            || !s.native_time_sec.is_finite()
            || (s.native_time_sec - t).abs() > 1e-12
            || !s.a.is_finite()
            || !s.b.is_finite()
            || !(0.0..=1.0).contains(&s.b)
            || (s.a + s.b - 1.).abs() > bound
            || (s.a - exact).abs() > bound
            || (s.b - (1. - exact)).abs() > bound
        {
            return None;
        }
        let credit = (s.b * SCALE as f64).round_ties_even() as u64;
        if (i == 0 && credit != 0) || (i > 0 && credit < ledger[i - 1]) {
            return None;
        }
        ledger[i] = credit;
    }
    Some(ledger)
}

pub fn field_request(ledger: [u64; STEPS]) -> String {
    let mut out = format!("{FIELD_INPUT}\n");
    for (i, amount) in ledger.into_iter().enumerate() {
        writeln!(&mut out, "transfer\t{i}\t{amount}").unwrap();
    }
    out
}

#[cfg(test)]
fn source_fixture() -> (Study, Vec<NumericSample>) {
    let study = parse(b"simumonde-unitless-field-ledger-study-v1\nsource-coefficient-milli\t250\n")
        .unwrap();
    let data = (0_u32..9)
        .map(|i| {
            let t = f64::from(i) / 8.;
            let a = (-0.25 * t).exp();
            NumericSample {
                offset_ms: i * 125,
                native_time_sec: t,
                a,
                b: 1. - a,
            }
        })
        .collect();
    (study, data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unitless_ledger_requires_fixed_matching_source_before_deriving_monotone_credits() {
        let (study, mut data) = source_fixture();
        let lower = study.sbml_request();
        let model = crate::sbml_reference::parse(lower.as_bytes()).unwrap();
        assert_eq!(model.grid, (0..9).map(|i| i * 125).collect::<Vec<_>>());
        let credit = source_ledger(study, &data).unwrap();
        let message = field_request(credit);
        assert!(message.lines().next().unwrap() == FIELD_INPUT);
        assert_eq!(message.lines().count(), 10);
        assert_eq!(credit[0], 0);
        assert!(credit.windows(2).all(|p| p[0] < p[1]));
        data[4].native_time_sec = f64::NAN;
        assert!(source_ledger(study, &data).is_none());
        for malformed in [
            "simumonde-unitless-field-ledger-study-v1\nsource-coefficient-milli\t251\n",
            "simumonde-unitless-field-ledger-study-v1\nsource-coefficient-milli\t0.25\n",
            "simumonde-unitless-field-ledger-study-v1\nsource-coefficient-milli\t250\0\n",
            "simumonde-unitless-field-ledger-study-v1\nsource-coefficient-milli\t250\npatient\tignored\n",
        ] {
            assert!(parse(malformed.as_bytes()).is_none());
        }
    }
}

pub const MAX_NATIVE: usize = 4096;
const HEADER: &str = "simumonde-inert-field-ledger-native-v1\t1.14.2\tunitless-math-only";
const COMPLETE: &str = "complete\t9\t8\tend-credit-after-field-step-no-feedback";
const REFLECTING_RATIO: f64 = 1. / 32.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Boundary {
    pub index: usize,
    pub stock: u64,
    pub source_remaining: f64,
    pub field: [f64; N],
    pub field_total: f64,
}

pub fn reconcile(
    ledger: [u64; STEPS],
    source: [f64; STEPS],
    native: &[u8],
) -> Option<Vec<Boundary>> {
    if native.len() > MAX_NATIVE
        || !native.is_ascii()
        || ledger[0] != 0
        || ledger.iter().any(|&v| v > SCALE)
        || ledger.windows(2).any(|p| p[0] > p[1])
    {
        return None;
    }
    let body = std::str::from_utf8(native).ok()?.strip_suffix('\n')?;
    let mut rows = body.split('\n');
    if rows.next()? != HEADER {
        return None;
    }
    let mut previous = [0.; N];
    let mut out = Vec::with_capacity(STEPS);
    let point_limit = 2e-13;
    for (i, (stock, remaining)) in ledger.into_iter().zip(source).enumerate() {
        let line = rows.next()?;
        let mut fields = line.split('\t');
        if fields.next()? != "sample"
            || fields.next()? != i.to_string()
            || fields.next()? != stock.to_string()
            || !remaining.is_finite()
        {
            return None;
        }
        let mut field = [0.; N];
        for point in &mut field {
            let lexeme = fields.next()?;
            if !lexeme
                .bytes()
                .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'+' | b'-'))
                || lexeme.len() > 28
            {
                return None;
            }
            *point = lexeme.parse::<f64>().ok()?;
            if !(0.0..=1.0).contains(point) {
                return None;
            }
        }
        if fields.next().is_some() {
            return None;
        }
        let field_total = field.iter().sum::<f64>();
        let expected_stock = stock as f64 / SCALE as f64;
        if (field_total - expected_stock).abs() > point_limit
            || (field_total + remaining - 1.).abs() > 5e-12
        {
            return None;
        }
        if i == 0 && field.iter().any(|&point| point != 0.) {
            return None;
        }
        if i > 0 {
            // Recover the pre-credit state and verify its backward-Euler residual
            // against the old state. This does not reimplement the vendor solver.
            let delta = (stock - ledger[i - 1]) as f64 / SCALE as f64;
            let mut propagated = field;
            propagated[0] -= delta;
            for (j, &here) in propagated.iter().enumerate() {
                let left = propagated[j.saturating_sub(1)];
                let right = propagated[(j + 1).min(N - 1)];
                if here < -point_limit
                    || (here - REFLECTING_RATIO * ((left - here) + (right - here)) - previous[j])
                        .abs()
                        > point_limit
                {
                    return None;
                }
            }
        }
        out.push(Boundary {
            index: i,
            stock,
            source_remaining: remaining,
            field,
            field_total,
        });
        previous = field;
    }
    (rows.next()? == COMPLETE && rows.next().is_none()).then_some(out)
}

#[cfg(test)]
mod field_tests {
    use super::*;
    #[test]
    fn unitless_ledger_refuses_same_total_with_invalid_boundary_credit_order() {
        let mut ledger = [0; STEPS];
        let mut source = [1.; STEPS];
        ledger[8] = SCALE / 2;
        source[8] = 0.5;
        let mut wire = format!("{HEADER}\n");
        for i in 0..8 {
            writeln!(&mut wire, "sample\t{i}\t0\t0\t0\t0\t0\t0\t0\t0\t0").unwrap();
        }
        let right = format!(
            "{wire}sample\t8\t{}\t0.5\t0\t0\t0\t0\t0\t0\t0\n{COMPLETE}\n",
            SCALE / 2
        );
        let wrong = right.replace("\t0.5\t0\t", "\t0.49\t0.01\t");
        let points = reconcile(ledger, source, right.as_bytes()).unwrap();
        assert_eq!(points[8].field_total, 0.5);
        assert!(reconcile(ledger, source, wrong.as_bytes()).is_none());
        let wrong = right.replace("end-credit-after-field-step-no-feedback", "clinical");
        assert!(reconcile(ledger, source, wrong.as_bytes()).is_none());
        source[8] = f64::NAN;
        assert!(reconcile(ledger, source, right.as_bytes()).is_none());
    }
}
