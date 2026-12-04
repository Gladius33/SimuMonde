//! Compare only a selected observable of two fictional suffix traces.

use crate::{
    authored_reciprocal_inert::AuthoredReciprocalInertFrame,
    authored_reciprocal_inert_observation::{
        InertTrialChannel, InertTrialSampleError, project_inert_frame,
    },
    synthetic_observation::Availability,
    synthetic_sampling::MAX_SOURCE_ROWS,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertCounterfactualRow {
    pub start_ms: u64,
    pub end_ms: u64,
    pub baseline: Availability,
    pub alternate: Availability,
    pub delta: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InertCounterfactualView {
    pub rows: Vec<InertCounterfactualRow>,
    /// Zero-based index of the first mathematical value or availability difference.
    pub first_difference: Option<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InertCounterfactualError {
    RowCount,
    Grid { index: usize },
    Baseline(InertTrialSampleError),
    Alternate(InertTrialSampleError),
    DeltaRange { index: usize },
}

/// No interpolation, hidden state comparison, or inferred value for an unavailable channel.
/// These traces may start at a nonzero, verified checkpoint time.
pub fn compare_authored_inert_traces(
    baseline: &[AuthoredReciprocalInertFrame],
    alternate: &[AuthoredReciprocalInertFrame],
    channel: InertTrialChannel,
) -> Result<InertCounterfactualView, InertCounterfactualError> {
    use InertCounterfactualError as Error;
    if baseline.is_empty() || baseline.len() != alternate.len() || baseline.len() > MAX_SOURCE_ROWS
    {
        return Err(Error::RowCount);
    }
    let mut previous_end = None;
    let mut first_difference = None;
    let mut rows = Vec::with_capacity(baseline.len());
    for (index, (base, alt)) in baseline.iter().zip(alternate).enumerate() {
        let (start_ms, end_ms) = (base.start_ms, base.end_ms);
        if (start_ms, end_ms) != (alt.start_ms, alt.end_ms) {
            return Err(Error::Grid { index });
        }
        let baseline = project_inert_frame(base, previous_end, index, channel)
            .map_err(Error::Baseline)?
            .availability;
        let alternate = project_inert_frame(alt, previous_end, index, channel)
            .map_err(Error::Alternate)?
            .availability;
        previous_end = Some(end_ms);
        let delta = match (baseline, alternate) {
            (Availability::Available(b), Availability::Available(a)) => {
                let delta = a - b;
                if !delta.is_finite() {
                    return Err(Error::DeltaRange { index });
                }
                Some(if delta == 0.0 { 0.0 } else { delta })
            }
            _ => None,
        };
        if baseline != alternate {
            first_difference.get_or_insert(index);
        }
        rows.push(InertCounterfactualRow {
            start_ms,
            end_ms,
            baseline,
            alternate,
            delta,
        });
    }
    Ok(InertCounterfactualView {
        rows,
        first_difference,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_reciprocal_inert::run_authored_reciprocal_inert,
        authored_reciprocal_program::AuthoredReciprocalProgram,
        reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
    };

    fn fixture(air: &str, duration: u64) -> Vec<AuthoredReciprocalInertFrame> {
        let source = format!(
            concat!(
                "p01-reciprocal-program-v1\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\t",
                "external_b_pa\treturn_ml_per_s\n",
                "1000\t0\t0\t0\t1\n1000\t1\t0\t0\t0\n",
                "{}\t{}\t0\t0\t0.3\n600\t0.1\t0\t0\t0.1\n",
            ),
            duration, air
        );
        let program = AuthoredReciprocalProgram::parse(source.as_bytes()).unwrap();
        run_authored_reciprocal_inert(&mut new_reciprocal_inert_fixture_trial().unwrap(), &program)
            .unwrap()
    }

    #[test]
    fn liquid_and_inert_do_not_change_before_the_next_causal_frontier() {
        let base = fixture("0.4", 800);
        let alternate = fixture("0.8", 800);
        let inert = compare_authored_inert_traces(
            &base[2..],
            &alternate[2..],
            InertTrialChannel::InertNetTransfer,
        )
        .unwrap();
        assert_eq!(inert.rows[0].start_ms, 2000);
        assert_eq!(inert.rows[0].delta, Some(0.0));
        assert_eq!(inert.first_difference, Some(1));
        assert_ne!(inert.rows[1].delta, Some(0.0));
        let air = compare_authored_inert_traces(
            &base[2..],
            &alternate[2..],
            InertTrialChannel::AirExcursion,
        )
        .unwrap();
        assert_eq!(air.first_difference, Some(0));
        let oxygen = compare_authored_inert_traces(
            &base[2..],
            &alternate[2..],
            InertTrialChannel::OxygenSaturation,
        )
        .unwrap();
        assert_eq!(oxygen.first_difference, None);
        assert!(
            oxygen
                .rows
                .iter()
                .all(|row| row.baseline == Availability::Unavailable && row.delta.is_none())
        );
    }

    #[test]
    fn incompatible_grid_or_malformed_nested_clock_does_not_make_a_comparison() {
        let base = fixture("0.4", 800);
        let alternate = fixture("0.4", 900);
        let channel = InertTrialChannel::AirExcursion;
        assert_eq!(
            compare_authored_inert_traces(&base[2..], &alternate[2..], channel),
            Err(InertCounterfactualError::Grid { index: 0 }),
        );
        let mut alternate = base.clone();
        alternate[3].observation.tracer.state.elapsed_ms -= 1;
        assert_eq!(
            compare_authored_inert_traces(&base[2..], &alternate[2..], channel),
            Err(InertCounterfactualError::Alternate(
                InertTrialSampleError::Frontier { index: 1 }
            )),
        );
        assert_eq!(
            compare_authored_inert_traces(&base[2..], &[], channel),
            Err(InertCounterfactualError::RowCount),
        );
    }
}
