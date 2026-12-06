//! Independent verification of the bounded metabolic reference, not a medical model or estimate.

use crate::topp_reference::{CLOCK, Case, SCOPE, State};

pub const REPLY: &str = "simumonde-topp-reference-result-v1";
pub const MAX_REPLY: usize = 16384;
pub const BRANCHES: [&str; 3] = ["control", "production-factor", "response-factor"];
const COLUMNS: &str =
    "columns\tbranch\tsource-model-day\tglucose-mg-per-dl\tinsulin-uu-per-ml\tbeta-cell-mass-mg";
const ABSOLUTE: f64 = 0.000_03;
// Integer substeps land exactly on each caller-authored model-day boundary.
const STANDARD_STEPS_PER_DAY: u16 = 1000;
const REFINED_STEPS_PER_DAY: u16 = 2000;
const EXTRA_FINE_STEPS_PER_DAY: u16 = 4000;

#[derive(Clone, Copy)]
enum Resolution {
    Standard,
    Refined,
    ExtraFine,
}

impl Resolution {
    fn steps_per_day(self) -> u16 {
        match self {
            Self::Standard => STANDARD_STEPS_PER_DAY,
            Self::Refined => REFINED_STEPS_PER_DAY,
            Self::ExtraFine => EXTRA_FINE_STEPS_PER_DAY,
        }
    }
}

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

fn integrate(
    x: &mut [f64; 3],
    production: f64,
    sensitivity: f64,
    days: u16,
    resolution: Resolution,
) -> Option<()> {
    let count = resolution.steps_per_day();
    let dt = 1.0 / f64::from(count);
    for _ in 0..usize::from(days) * usize::from(count) {
        let q = rhs(*x, production, sensitivity);
        let r = rhs(shifted(*x, q, dt / 2.0), production, sensitivity);
        let s = rhs(shifted(*x, r, dt / 2.0), production, sensitivity);
        let t = rhs(shifted(*x, s, dt), production, sensitivity);
        for i in 0..3 {
            x[i] += (dt / 6.0) * (q[i] + 2.0 * r[i] + 2.0 * s[i] + t[i]);
            if !(-1.0e-8..=1.0e6).contains(&x[i]) {
                return None;
            }
        }
    }
    Some(())
}

fn solve(case: &Case, arm: usize, resolution: Resolution) -> Option<Vec<Sample>> {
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
        integrate(
            &mut x,
            production,
            sensitivity,
            day.checked_sub(prior)?,
            resolution,
        )?;
        samples.push(Sample {
            day,
            state: State(x),
        });
        prior = day;
    }
    Some(samples)
}

#[cfg(test)]
fn oracle(case: &Case, arm: usize) -> Option<Vec<Sample>> {
    solve(case, arm, Resolution::Standard)
}

/// Sampled refinement evidence, not an error bound or biological uncertainty.
#[derive(Debug)]
pub struct Refinement {
    pub traces: [Vec<Sample>; 3],
    pub maximum_sample_gap: [[f64; 3]; 3],
    pub accepted_steps_per_day: [u16; 2],
    coarse: [Vec<Sample>; 3],
}

const REFINEMENT_LIMIT: f64 = 0.000_01;

fn sampled_gap(coarse: &[Sample], fine: &[Sample]) -> Option<[f64; 3]> {
    if coarse.len() != fine.len() || coarse.is_empty() {
        return None;
    }
    let mut peaks = [0.0_f64; 3];
    for (a, b) in coarse.iter().zip(fine) {
        if a.day != b.day {
            return None;
        }
        for (i, peak) in peaks.iter_mut().enumerate() {
            let gap = (a.state.0[i] - b.state.0[i]).abs();
            if !gap.is_finite() || gap > REFINEMENT_LIMIT {
                return None;
            }
            *peak = peak.max(gap);
        }
    }
    Some(peaks)
}

/// Computes all arms with two bounded resolutions and refuses nonconvergent samples.
fn solve_all(case: &Case, resolution: Resolution) -> Option<[Vec<Sample>; 3]> {
    Some([
        solve(case, 0, resolution)?,
        solve(case, 1, resolution)?,
        solve(case, 2, resolution)?,
    ])
}

fn all_sampled_gaps(coarse: &[Vec<Sample>; 3], fine: &[Vec<Sample>; 3]) -> Option<[[f64; 3]; 3]> {
    Some([
        sampled_gap(&coarse[0], &fine[0])?,
        sampled_gap(&coarse[1], &fine[1])?,
        sampled_gap(&coarse[2], &fine[2])?,
    ])
}

/// Computes all arms with two bounded resolutions and refuses nonconvergent samples.
pub fn solve_refined(case: &Case) -> Option<Refinement> {
    let refined = solve_all(case, Resolution::Refined)?;
    if let Some((coarse, gap)) = solve_all(case, Resolution::Standard)
        .and_then(|coarse| all_sampled_gaps(&coarse, &refined).map(|gap| (coarse, gap)))
    {
        return Some(Refinement {
            traces: refined,
            maximum_sample_gap: gap,
            accepted_steps_per_day: [STANDARD_STEPS_PER_DAY, REFINED_STEPS_PER_DAY],
            coarse,
        });
    }
    // Refine all arms together once. This preserves identical observations
    // through the shared event boundary even if just one arm needed refinement.
    let fine = solve_all(case, Resolution::ExtraFine)?;
    let gap = all_sampled_gaps(&refined, &fine)?;
    Some(Refinement {
        traces: fine,
        maximum_sample_gap: gap,
        accepted_steps_per_day: [REFINED_STEPS_PER_DAY, EXTRA_FINE_STEPS_PER_DAY],
        coarse: refined,
    })
}

/// A distinct local numerical trace: never a native result or a fallback.
pub fn render_refined(case: &Case) -> Option<String> {
    use crate::topp_reference::CLOCK;
    use std::fmt::Write as _;
    let evidence = solve_refined(case)?;
    let mut output = format!(
        "simumonde-topp-local-refinement-v1\t{SCOPE}\t{CLOCK}\t{}\tno-native-provider\n",
        case.frontier()
    );
    writeln!(
        output,
        "method\tfixed-rk4\t{STANDARD_STEPS_PER_DAY}\t{REFINED_STEPS_PER_DAY}\t{EXTRA_FINE_STEPS_PER_DAY}\tmaximum-sampled-gap-not-error-bound"
    )
    .ok()?;
    writeln!(output, "{COLUMNS}").ok()?;
    let [coarse, fine] = evidence.accepted_steps_per_day;
    writeln!(
        output,
        "accepted-steps-per-day\tall-branches\t{coarse}\t{fine}"
    )
    .ok()?;
    for (i, branch) in BRANCHES.into_iter().enumerate() {
        let [g, i_gap, b] = evidence.maximum_sample_gap[i];
        writeln!(
            output,
            "max-gap\t{branch}\t{g:.16e}\t{i_gap:.16e}\t{b:.16e}"
        )
        .ok()?;
        for sample in &evidence.traces[i] {
            let [g, insulin, b] = sample.state.0;
            writeln!(
                output,
                "sample\t{branch}\t{}\t{g:.16e}\t{insulin:.16e}\t{b:.16e}",
                sample.day
            )
            .ok()?;
        }
    }
    writeln!(output, "complete\t{}", case.grid().len() * BRANCHES.len()).ok()?;
    (output.len() <= MAX_REPLY).then_some(output)
}

fn samples(
    lines: &mut std::str::Split<'_, char>,
    coarse: &[Sample],
    fine: &[Sample],
    arm: &str,
) -> Option<Vec<Sample>> {
    let mut actual = Vec::new();
    for (a, want) in coarse.iter().zip(fine) {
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
            if !(-1.0e-8..=1.0e6).contains(v)
                || (*v - a.state.0[i]).abs() > ABSOLUTE
                || (*v - want.state.0[i]).abs() > ABSOLUTE
            {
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

/// Checks ordered branch and event semantics against both RK4 resolutions, not a worker flag.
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
    let reference = solve_refined(case)?;
    for (arm, value) in actual.iter_mut().enumerate() {
        *value = samples(
            &mut lines,
            &reference.coarse[arm],
            &reference.traces[arm],
            BRANCHES[arm],
        )?;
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

    #[test]
    fn refined_solver_preserves_boundary_samples_and_does_not_need_a_provider() {
        let c = parse(REQUEST.as_bytes()).unwrap();
        let a = solve(&c, 1, Resolution::Refined).unwrap();
        let b = solve(&c, 2, Resolution::Refined).unwrap();
        let standard = solve(&c, 1, Resolution::Standard).unwrap();
        assert_eq!(&a[..2], &b[..2]);
        assert_eq!(a[1].day, 7);
        assert!(a[2].day == 8 && a[2].state != b[2].state);
        assert!(a.iter().zip(standard).all(|(a, b)| {
            a.state
                .0
                .into_iter()
                .zip(b.state.0)
                .all(|(x, y)| (x - y).abs() < ABSOLUTE)
        }));
    }

    #[test]
    fn topp_bounded_refinement_rejects_bad_grid_nan_and_excess_drift() {
        let c = parse(REQUEST.as_bytes()).unwrap();
        let evidence = solve_refined(&c).unwrap();
        assert_eq!(evidence.traces[0].len(), 4);
        assert!(
            evidence
                .maximum_sample_gap
                .into_iter()
                .flatten()
                .all(|n| n <= REFINEMENT_LIMIT)
        );
        let a = &evidence.traces[0];
        let mut b = a.clone();
        b[1].day += 1;
        assert!(sampled_gap(a, &b).is_none());
        b[1] = a[1];
        b[1].state.0[1] = f64::NAN;
        assert!(sampled_gap(a, &b).is_none());
        b[1].state.0[1] = a[1].state.0[1] + 2.0 * REFINEMENT_LIMIT;
        assert!(sampled_gap(a, &b).is_none());
        assert!(sampled_gap(a, &b[..1]).is_none());
        let stiff = REQUEST
            .replace("250\t2.8\t37", "1000\t100\t1000")
            .replace("factor\t0.45", "factor\t1");
        let stiff = parse(stiff.as_bytes()).unwrap();
        let evidence = solve_refined(&stiff).unwrap();
        assert_eq!(
            evidence.accepted_steps_per_day,
            [REFINED_STEPS_PER_DAY, EXTRA_FINE_STEPS_PER_DAY]
        );
        assert_eq!(&evidence.traces[0][..2], &evidence.traces[1][..2]);
        assert_eq!(&evidence.traces[0][..2], &evidence.traces[2][..2]);
    }

    #[test]
    fn topp_reply_point_must_agree_with_both_resolution_traces() {
        let coarse = [Sample {
            day: 1,
            state: State([1.0, 2.0, 3.0]),
        }];
        let mut fine = coarse;
        fine[0].state.0[0] += 0.000_008;
        let a = "sample\tcontrol\t1\t1.000012\t2\t3";
        assert!(samples(&mut a.split('\n'), &coarse, &fine, "control").is_some());
        // This would pass the former coarse-only check.
        let b = "sample\tcontrol\t1\t0.999975\t2\t3";
        assert!(samples(&mut b.split('\n'), &coarse, &fine, "control").is_none());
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
