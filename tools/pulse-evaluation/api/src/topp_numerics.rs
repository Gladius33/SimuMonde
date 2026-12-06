//! Independent verification of the bounded metabolic reference, not a medical model or estimate.

use crate::topp_reference::{CLOCK, Case, SCOPE, State};

pub const REPLY: &str = "simumonde-topp-reference-result-v1";
pub const MAX_REPLY: usize = 16384;
pub const BRANCHES: [&str; 3] = ["control", "production-factor", "response-factor"];
const COLUMNS: &str =
    "columns\tbranch\tsource-model-day\tglucose-mg-per-dl\tinsulin-uu-per-ml\tbeta-cell-mass-mg";
const ABSOLUTE: f64 = 0.000_03;
const DT: f64 = 0.002;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sample {
    pub day: u16,
    pub state: State,
}

fn rhs([g, i, b]: [f64; 3], production: f64, sensitivity: f64) -> [f64; 3] {
    [
        production - (1.44 + sensitivity * i) * g,
        (b * 43.2) * (g * g) / (20_000.0 + g * g) - 432.0 * i,
        (-0.06 + 0.00084 * g - 0.0000024 * (g * g)) * b,
    ]
}

fn shifted(x: [f64; 3], y: [f64; 3], step: f64) -> [f64; 3] {
    std::array::from_fn(|i| x[i] + step * y[i])
}

fn integrate(x: &mut [f64; 3], production: f64, sensitivity: f64, days: u16) -> Option<()> {
    for _ in 0..usize::from(days) * 500 {
        let q = rhs(*x, production, sensitivity);
        let r = rhs(shifted(*x, q, DT / 2.0), production, sensitivity);
        let s = rhs(shifted(*x, r, DT / 2.0), production, sensitivity);
        let t = rhs(shifted(*x, s, DT), production, sensitivity);
        for i in 0..3 {
            x[i] += (DT / 6.0) * (q[i] + 2.0 * r[i] + 2.0 * s[i] + t[i]);
            if !(-1.0e-8..=1.0e6).contains(&x[i]) {
                return None;
            }
        }
    }
    Some(())
}

fn oracle(case: &Case, arm: usize) -> Option<Vec<Sample>> {
    let (mut prior, mut x) = (0, case.initial().0);
    let mut samples = Vec::new();
    for &day in case.grid() {
        let production = if arm == 1 && prior >= case.frontier() {
            864.0 * case.production_ratio()
        } else {
            864.0
        };
        let sensitivity = if arm == 2 && prior >= case.frontier() {
            case.sensitivity() * case.response_ratio()
        } else {
            case.sensitivity()
        };
        integrate(&mut x, production, sensitivity, day.checked_sub(prior)?)?;
        samples.push(Sample {
            day,
            state: State(x),
        });
        prior = day;
    }
    Some(samples)
}

fn samples(
    lines: &mut std::str::Split<'_, char>,
    expected: &[Sample],
    arm: &str,
) -> Option<Vec<Sample>> {
    let mut actual = Vec::new();
    for want in expected {
        let mut row = lines.next()?.split('\t');
        if row.next()? != "sample" || row.next()? != arm || row.next()? != want.day.to_string() {
            return None;
        }
        let mut values = [0.0; 3];
        for (i, v) in values.iter_mut().enumerate() {
            let item = row.next()?;
            if !item
                .bytes()
                .all(|b| b.is_ascii_digit() || b".-+eE".contains(&b))
                || item.len() > 25
            {
                return None;
            }
            *v = item.parse::<f64>().ok()?;
            if !(-1.0e-8..=1.0e6).contains(v) || (*v - want.state.0[i]).abs() > ABSOLUTE {
                return None;
            }
        }
        if row.next().is_some() {
            return None;
        }
        actual.push(Sample {
            day: want.day,
            state: State(values),
        });
    }
    Some(actual)
}

/// Checks ordered branch and event semantics against independent RK4, not a trusted-worker flag.
pub fn verify(raw: &[u8], case: &Case) -> Option<[Vec<Sample>; 3]> {
    if !raw.is_ascii() || raw.len() > MAX_REPLY {
        return None;
    }
    let body = std::str::from_utf8(raw).ok()?.strip_suffix('\n')?;
    let mut lines = body.split('\n');
    if lines.next()? != format!("{REPLY}\t{SCOPE}\t{CLOCK}\t{}", case.frontier())
        || lines.next()? != COLUMNS
    {
        return None;
    }
    let mut actual = [Vec::new(), Vec::new(), Vec::new()];
    for (arm, value) in actual.iter_mut().enumerate() {
        *value = samples(&mut lines, &oracle(case, arm)?, BRANCHES[arm])?;
    }
    if lines.next()? != format!("complete\t{}", case.grid().len() * BRANCHES.len())
        || lines.next().is_some()
    {
        return None;
    }
    for i in 0..case.grid().len() {
        if actual[0][i].day > case.frontier() {
            break;
        }
        let key = |branch: usize| actual[branch][i].state.0.map(f64::to_bits);
        if key(0) != key(1) || key(0) != key(2) {
            return None;
        }
    }
    Some(actual)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topp_reference::parse;
    use std::fmt::Write as _;

    const REQUEST: &str = concat!(
        "simumonde-topp-reference-v1\nclock\ttopp-source-model-day\n",
        "synthetic-initial\t250\t2.8\t37\nsensitivity-factor\t0.45\n",
        "compare-after\t7\nsample-model-day\t0\nsample-model-day\t7\n",
        "sample-model-day\t8\nsample-model-day\t30\n",
    );

    #[test]
    fn topp_oracle_matches_pinned_numeric_reference_on_both_authored_states() {
        for (request, expected) in [
            (
                REQUEST.to_owned(),
                [594.945_644_2, 251.378_979_5, 378.184_456_1],
            ),
            (
                REQUEST.replace("250\t2.8\t37", "240\t3\t44"),
                [522.613_304_6, 208.901_837_0, 239.083_461_7],
            ),
        ] {
            let c = parse(request.as_bytes()).unwrap();
            let paths = [
                oracle(&c, 0).unwrap(),
                oracle(&c, 1).unwrap(),
                oracle(&c, 2).unwrap(),
            ];
            for (p, value) in paths.iter().zip(expected) {
                assert_eq!(&p[..2], &paths[0][..2]);
                assert!((p[3].state.0[0] - value).abs() < 1e-6);
            }
        }
    }

    fn result(c: &Case, changed: bool) -> String {
        let mut body = format!("{REPLY}\t{SCOPE}\t{CLOCK}\t{}\n{COLUMNS}\n", c.frontier());
        for (arm, branch) in BRANCHES.into_iter().enumerate() {
            for s in oracle(c, arm).unwrap() {
                let [mut g, i, b] = s.state.0;
                if changed && arm == 1 && s.day == c.frontier() {
                    g += 1e-7;
                }
                writeln!(
                    body,
                    "sample\t{branch}\t{}\t{g:.16e}\t{i:.16e}\t{b:.16e}",
                    s.day
                )
                .unwrap();
            }
        }
        writeln!(body, "complete\t{}", c.grid().len() * BRANCHES.len()).unwrap();
        body
    }

    #[test]
    fn topp_reply_verification_rejects_small_pre_event_drift_and_misaligned_rows() {
        let c = parse(REQUEST.as_bytes()).unwrap();
        let body = result(&c, false);
        assert!(verify(body.as_bytes(), &c).is_some());
        assert!(verify(result(&c, true).as_bytes(), &c).is_none());
        for corrupt in [
            body.replace(CLOCK, "hours"),
            body.replace("sample\tresponse-factor\t8", "sample\tcontrol\t8"),
            body.replace("sample\tcontrol\t8", "sample\tcontrol\t9"),
            body.replace("complete\t12", "complete\t13"),
            format!("{body}extra\n"),
        ] {
            assert!(verify(corrupt.as_bytes(), &c).is_none());
        }
    }
}
