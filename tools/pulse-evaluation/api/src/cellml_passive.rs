//! An explicit, bounded CellML reference for conservative dimensionless exchange.
pub const SCHEMA: &str = "simumonde-cellml-passive-request-v1";
pub const RESULT: &str = "simumonde-cellml-passive-native-v1";
pub const SCOPE: &str = "dimensionless-conservative-mathematics-only";
pub const VERSION: &str = "1.20261113.0";
pub const MAX_REQUEST: usize = 256;
pub const MAX_REPLY: usize = 4096;
const MAX_ABS_ERROR: f64 = 2e-7;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Request {
    reversible: bool,
    initial: [u32; 2],
    rates: [u32; 2],
    step_ms: u32,
    intervals: u32,
}

impl Request {
    fn mode(self) -> &'static str {
        if self.reversible {
            "reversible"
        } else {
            "one-way"
        }
    }
}

fn pair(line: &str, name: &str) -> Option<[u32; 2]> {
    fn scalar(x: &str) -> Option<u32> {
        if x.is_empty()
            || x.len() > 5
            || (x.len() > 1 && x.starts_with('0'))
            || !x.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        x.parse().ok()
    }
    let mut fields = line.split('\t');
    if fields.next()? != name {
        return None;
    }
    let values = [scalar(fields.next()?)?, scalar(fields.next()?)?];
    fields.next().is_none().then_some(values)
}

pub fn parse(raw: &[u8]) -> Option<Request> {
    if raw.is_empty() || raw.len() > MAX_REQUEST || !raw.is_ascii() {
        return None;
    }
    let mut rows = std::str::from_utf8(raw)
        .ok()?
        .strip_suffix('\n')?
        .split('\n');
    if rows.next()? != SCHEMA {
        return None;
    }
    let reversible = match rows.next()? {
        "exchange\tone-way" => false,
        "exchange\treversible" => true,
        _ => return None,
    };
    let initial = pair(rows.next()?, "initial-permille")?;
    let rates = pair(rows.next()?, "rate-permille-per-second")?;
    let [step_ms, intervals] = pair(rows.next()?, "grid")?;
    (rows.next().is_none()
        && (1..=4000).contains(&(initial[0] + initial[1]))
        && (1..=2000).contains(&rates[0])
        && rates[1] <= 2000
        && (rates[1] != 0) == reversible
        && (100..=1000).contains(&step_ms)
        && step_ms.is_multiple_of(100)
        && (2..=16).contains(&intervals)
        && step_ms * intervals <= 10_000)
        .then_some(Request {
            reversible,
            initial,
            rates,
            step_ms,
            intervals,
        })
}

pub fn preflight(request: Request) -> String {
    format!(
        "simumonde-cellml-passive-preflight-v1\t{VERSION}\t{SCOPE}\t{}\t{}\t{}\tnot-executed\n",
        request.mode(),
        request.step_ms,
        request.intervals,
    )
}

fn expected(request: Request, index: u32) -> [f64; 2] {
    let source = f64::from(request.initial[0]) / 1000.;
    let sink = f64::from(request.initial[1]) / 1000.;
    if index == 0 {
        return [source, sink];
    }
    let total = source + sink;
    let rate = f64::from(request.rates[0] + request.rates[1]) / 1000.;
    let equilibrium =
        total * f64::from(request.rates[1]) / f64::from(request.rates[0] + request.rates[1]);
    let time = f64::from(index * request.step_ms) / 1000.;
    let left = equilibrium + (source - equilibrium) * (-rate * time).exp();
    [left, total - left]
}

pub fn verify(request: Request, raw: &[u8]) -> bool {
    let checked = || -> Option<()> {
        if raw.len() > MAX_REPLY || !raw.is_ascii() {
            return None;
        }
        let mut rows = std::str::from_utf8(raw)
            .ok()?
            .strip_suffix('\n')?
            .split('\n');
        if rows.next()? != format!("{RESULT}\t{VERSION}\t{SCOPE}\t{}", request.mode())
            || rows.next()? != "columns\ttime-ms\tcvode-source\tcvode-sink\trk4-source\trk4-sink"
        {
            return None;
        }
        let total = f64::from(request.initial[0] + request.initial[1]) / 1000.;
        for index in 0..=request.intervals {
            let mut cells = rows.next()?.split('\t');
            if cells.next()? != "row" || cells.next()? != (index * request.step_ms).to_string() {
                return None;
            }
            let analytic = expected(request, index);
            for _ in 0..2 {
                let mut sum = 0.;
                for exact in analytic {
                    let token = cells.next()?;
                    if token.len() > 32 {
                        return None;
                    }
                    let value = token.parse::<f64>().ok()?;
                    if !value.is_finite()
                        || !(-MAX_ABS_ERROR..=total + MAX_ABS_ERROR).contains(&value)
                        || (value - exact).abs() > MAX_ABS_ERROR
                        || index == 0 && value != exact
                    {
                        return None;
                    }
                    sum += value;
                }
                if (sum - total).abs() > MAX_ABS_ERROR {
                    return None;
                }
            }
            if cells.next().is_some() {
                return None;
            }
        }
        (rows.next()?
            == format!(
                "complete\t{}\tno-patient-treatment-or-outcomes",
                request.intervals + 1
            )
            && rows.next().is_none())
        .then_some(())
    };
    checked().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    const REQUEST: &str = concat!(
        "simumonde-cellml-passive-request-v1\nexchange\treversible\n",
        "initial-permille\t940\t60\nrate-permille-per-second\t400\t325\ngrid\t500\t8\n"
    );

    #[test]
    fn cellml_passive_requests_are_strict_and_do_not_accept_xml_or_provider_fallback() {
        assert!(parse(REQUEST.as_bytes()).is_some());
        for malformed in [
            REQUEST.replace("reversible", "one-way"),
            REQUEST.replace("initial-permille", "patient-mass"),
            REQUEST.replace("500\t8", "600\t17"),
            REQUEST.replace("940", "0940"),
            REQUEST.replace("325", "NaN"),
            format!("{REQUEST}file\tmodel.cellml\n"),
        ] {
            assert!(parse(malformed.as_bytes()).is_none());
        }
    }

    #[test]
    fn cellml_passive_reply_checks_each_solver_against_the_analytic_full_series() {
        let request = parse(REQUEST.as_bytes()).unwrap();
        let mut record = format!(
            "{RESULT}\t{VERSION}\t{SCOPE}\treversible\ncolumns\ttime-ms\tcvode-source\tcvode-sink\trk4-source\trk4-sink\n"
        );
        for i in 0..=request.intervals {
            let [a, b] = expected(request, i);
            writeln!(record, "row\t{}\t{a}\t{b}\t{a}\t{b}", i * request.step_ms).unwrap();
        }
        writeln!(record, "complete\t9\tno-patient-treatment-or-outcomes").unwrap();
        assert!(verify(request, record.as_bytes()));
        for invalid in [
            record.replace("row\t1000", "row\t1001"),
            record.replace("row\t0\t0.94", "row\t0\t0.95"),
            record.replace("cvode-source", "outcome"),
            record.replace("0.06", "NaN"),
            record.replace("complete\t9", "complete\t8"),
            format!("{record}extra\n"),
        ] {
            assert!(!verify(request, invalid.as_bytes()));
        }
    }
}
