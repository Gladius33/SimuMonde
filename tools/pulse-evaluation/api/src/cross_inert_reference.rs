//! Intersection of two inert reference equations, not model or state coupling.
use crate::{osp_reference, sbml_reference};
use std::fmt::Write as _;

pub const REQUEST: &str = "simumonde-cross-solver-inert-decay-v1";
pub const MAX_INPUT: usize = 256;
pub const SCOPE: &str = "shared-inert-coordinate-only-no-model-or-state-coupling";

#[derive(Clone, Copy, Debug)]
pub struct CrossCase<'a> {
    pub pair: osp_reference::Pair,
    initial: &'a str,
    rates: [&'a str; 2],
}

fn numeric(s: &str) -> Option<f64> {
    let (a, b) = s.split_once('.').map_or((s, None), |(a, b)| (a, Some(b)));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    if !digits(a)
        || a.len() > 2
        || a.starts_with('0') && a.len() > 1
        || b.is_some_and(|b| !digits(b) || b.len() > 6)
    {
        return None;
    }
    s.parse().ok()
}

pub fn parse(raw: &[u8]) -> Option<CrossCase<'_>> {
    if !raw.is_ascii() || raw.len() > MAX_INPUT {
        return None;
    }
    let body = std::str::from_utf8(raw).ok()?.strip_suffix('\n')?;
    let mut lines = body.split('\n');
    if lines.next()? != REQUEST {
        return None;
    }
    let [one, two] = [lines.next()?, lines.next()?];
    if lines.next().is_some() {
        return None;
    }
    let (one_initial, one_rate) = one.strip_prefix("reference\t")?.split_once('\t')?;
    let (two_initial, two_rate) = two.strip_prefix("alternative\t")?.split_once('\t')?;
    let (a, b, k, alt) = (
        numeric(one_initial)?,
        numeric(two_initial)?,
        numeric(one_rate)?,
        numeric(two_rate)?,
    );
    if a != b
        || !(1.0..=20.0).contains(&a)
        || k == alt
        || [k, alt].into_iter().any(|k| !(0.1..=2.0).contains(&k))
    {
        return None;
    }
    Some(CrossCase {
        pair: osp_reference::Pair {
            reference: osp_reference::Arm {
                initial: a,
                coefficient: k,
            },
            alternative: osp_reference::Arm {
                initial: a,
                coefficient: alt,
            },
        },
        initial: one_initial,
        rates: [one_rate, two_rate],
    })
}

impl CrossCase<'_> {
    pub fn road_request(self, arm: usize) -> Option<String> {
        let rate = self.rates.get(arm)?;
        let mut output = format!(
            "{}\ninitial-inert-amount\t{}\t0\nforward-rate-per-sec\t{rate}\n",
            sbml_reference::REQUEST_SCHEMA,
            self.initial
        );
        for i in 0..osp_reference::SAMPLE_COUNT {
            writeln!(&mut output, "sample-ms\t{}", i * 200).unwrap();
        }
        Some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RAW: &str =
        "simumonde-cross-solver-inert-decay-v1\nreference\t7\t0.25\nalternative\t7.000000\t1.1\n";

    #[test]
    fn inert_cross_solver_allows_only_a_named_shared_coefficient_experiment() {
        let case = parse(RAW.as_bytes()).unwrap();
        assert_eq!(case.pair.reference.initial, case.pair.alternative.initial);
        let document = case.road_request(1).unwrap();
        let road = sbml_reference::parse(document.as_bytes()).unwrap();
        assert_eq!(road.grid.len(), 21);
        assert_eq!(road.grid.last(), Some(&4000));
        assert_eq!(road.b, 0.0);
        assert_eq!(road.rate, 1.1);
        assert!(case.road_request(2).is_none());
        for malformed in [
            RAW.replace("7.000000", "8"),
            RAW.replace("1.1", "0.2500"),
            RAW.replace("0.25", "0.2500000"),
            RAW.replace("1.1", "1.1e0"),
            RAW.replace("7.000000", "07.000000"),
            RAW.replace("reference", "treatment"),
            format!("{RAW}clinical\tvalue\n"),
            RAW.replace('\n', "\r\n"),
        ] {
            assert!(parse(malformed.as_bytes()).is_none(), "{malformed:?}");
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SharedSample {
    pub coordinate_milli: u32,
    pub osp: [f64; 2],
    pub road: [f64; 2],
    pub analytic: [f64; 2],
}

pub fn reconcile(
    case: CrossCase<'_>,
    osp: &[osp_reference::Sample],
    roads: [&[sbml_reference::NumericSample]; 2],
) -> Option<Vec<SharedSample>> {
    let count = osp_reference::SAMPLE_COUNT;
    if osp.len() != count || roads.iter().any(|rows| rows.len() != count) {
        return None;
    }
    let initial = case.pair.reference.initial;
    let bound = osp_reference::MAX_ABSOLUTE_ERROR / initial + 2e-8;
    let mut samples = Vec::with_capacity(count);
    for (i, source) in osp.iter().enumerate() {
        let ms = u32::try_from(i).ok()? * 200;
        let tau = f64::from(ms) / 1000.0;
        if source.time_milli != ms {
            return None;
        }
        let mut sample = SharedSample {
            coordinate_milli: ms,
            osp: [source.reference / initial, source.alternative / initial],
            road: [0.; 2],
            analytic: [0.; 2],
        };
        let rates = [
            case.pair.reference.coefficient,
            case.pair.alternative.coefficient,
        ];
        for (arm, rows) in roads.into_iter().enumerate() {
            let item = &rows[i];
            if item.offset_ms != ms
                || !item.native_time_sec.is_finite()
                || (item.native_time_sec - tau).abs() > 1e-12
            {
                return None;
            }
            let a = sample.osp[arm];
            let b = item.a / initial;
            let oracle = (-rates[arm] * tau).exp();
            if !a.is_finite()
                || !b.is_finite()
                || a < 0.
                || b < -bound
                || (a - b).abs() > bound
                || (a - oracle).abs() > bound
                || (b - oracle).abs() > bound
            {
                return None;
            }
            sample.road[arm] = b;
            sample.analytic[arm] = oracle;
        }
        samples.push(sample);
    }
    Some(samples)
}

#[cfg(test)]
mod reconciliation_tests {
    use super::*;
    #[test]
    fn inert_cross_solver_reconciles_every_shared_coordinate_and_never_uses_receiver_state() {
        let case = parse(
            b"simumonde-cross-solver-inert-decay-v1\nreference\t7\t0.25\nalternative\t7\t1.1\n",
        )
        .unwrap();
        let road = |coefficient: f64| {
            (0..21)
                .map(|i| {
                    let t = f64::from(i) / 5.;
                    sbml_reference::NumericSample {
                        offset_ms: i * 200,
                        native_time_sec: t,
                        a: 7. * (-coefficient * t).exp(),
                        b: f64::NAN,
                    }
                })
                .collect::<Vec<_>>()
        };
        let first = road(0.25);
        let mut second = road(1.1);
        let source = first
            .iter()
            .zip(&second)
            .map(|(a, b)| osp_reference::Sample {
                time_milli: a.offset_ms,
                reference: a.a,
                alternative: b.a,
            })
            .collect::<Vec<_>>();
        let output = reconcile(case, &source, [&first, &second]).unwrap();
        assert_eq!(output.len(), 21);
        assert!(output[20].osp[1] < output[20].osp[0]);
        second[20].a += 0.01;
        assert!(reconcile(case, &source, [&first, &second]).is_none());
        let mut second = road(1.1);
        second[20].native_time_sec = f64::NAN;
        assert!(reconcile(case, &source, [&first, &second]).is_none());
        assert!(reconcile(case, &source, [&first, &second[..20]]).is_none());
    }
}
