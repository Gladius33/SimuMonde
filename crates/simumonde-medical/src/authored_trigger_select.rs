//! Select one possible next-step change from a fictional committed trace.
//!
//! The threshold is a mathematical comparison for this synthetic exercise,
//! not a clinical threshold. Selection reads only the explicit committed
//! pressure output, not held commands or hidden inventories. It reports a
//! boundary for a caller to use; it never changes the run itself.

use crate::{
    authored_runner::{
        AUTHORED_RUN_SCHEMA, AuthoredRun, MAX_AUTHORED_DURATION_MS, MAX_AUTHORED_STEP_MS,
        MAX_AUTHORED_STEPS,
    },
    synthetic_observation::{ObservationChannel, observe},
};

/// An invalid threshold or malformed complete source trace.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TriggerError {
    Threshold,
    Schema,
    Empty,
    TooManySteps,
    StepDuration { index: usize },
    DurationBudget { index: usize },
    RowIndex { index: usize },
    Frontier { index: usize },
    NonFiniteObservation { index: usize },
    UnavailableObservation { index: usize },
}

/// The first exact next-step start selected by a committed observation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriggerPoint {
    /// Committed source time, also the start time of the next row.
    pub start_ms: u64,
    /// Zero-based index of the selected **next** row, not of its source.
    pub trigger_index: usize,
    /// The signed committed source pressure in cmH₂O.
    pub observed_cmh2o: f64,
}

/// Select the earliest eligible committed pressure with |value| ≥ threshold.
///
/// The supplied trace must be zero-based and start at time zero. Only its
/// own rows are eligible: the final row is validated but cannot select a
/// row outside the trace. All rows are checked before returning a selection.
pub fn select_trigger(
    run: &AuthoredRun,
    threshold_cmh2o: f64,
) -> Result<Option<TriggerPoint>, TriggerError> {
    if !threshold_cmh2o.is_finite() || threshold_cmh2o <= 0.0 {
        return Err(TriggerError::Threshold);
    }
    if run.schema != AUTHORED_RUN_SCHEMA {
        return Err(TriggerError::Schema);
    }
    let count = run.observations.len();
    if count == 0 {
        return Err(TriggerError::Empty);
    }
    if count > MAX_AUTHORED_STEPS {
        return Err(TriggerError::TooManySteps);
    }

    let mut elapsed = 0_u64;
    let mut selected = None;
    for (index, row) in run.observations.iter().enumerate() {
        if row.index != index {
            return Err(TriggerError::RowIndex { index });
        }
        let duration = row.drive.duration.as_millis();
        if duration > MAX_AUTHORED_STEP_MS {
            return Err(TriggerError::StepDuration { index });
        }
        elapsed = elapsed
            .checked_add(duration)
            .filter(|&time| time <= MAX_AUTHORED_DURATION_MS)
            .ok_or(TriggerError::DurationBudget { index })?;
        let step = &row.result.committed;
        if step.elapsed.as_millis() != elapsed || step.hydraulic.end.elapsed != step.elapsed {
            return Err(TriggerError::Frontier { index });
        }
        let respiratory = step.respiratory;
        if ![
            respiratory.volume_excursion_l,
            respiratory.alveolar_pressure_cmh2o,
            respiratory.displacement_l,
            respiratory.average_flow_l_per_s,
            respiratory.final_flow_l_per_s,
        ]
        .into_iter()
        .all(f64::is_finite)
        {
            return Err(TriggerError::NonFiniteObservation { index });
        }
        let reading = observe(step, ObservationChannel::AirAlveolarPressureCmh2o);
        let value = reading
            .value()
            .ok_or(TriggerError::UnavailableObservation { index })?;
        if selected.is_none() && index + 1 < count && value.abs() >= threshold_cmh2o {
            selected = Some(TriggerPoint {
                start_ms: reading.elapsed.as_millis(),
                trigger_index: index + 1,
                observed_cmh2o: value,
            });
        }
    }
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        arterial_reservoir::FlowMlPerS,
        authored_runner::{BoundaryStep, run_authored},
        respiratory_mechanics::HeldAirwayPressure,
        units::StepMs,
    };

    fn source(pressure: &[f64]) -> AuthoredRun {
        let steps: Vec<_> = pressure
            .iter()
            .map(|&value| BoundaryStep {
                duration: StepMs::from_millis(1000).unwrap(),
                airway: HeldAirwayPressure::from_cmh2o(value).unwrap(),
                hydraulic_inflow: FlowMlPerS::new(8.0 * core::f64::consts::LN_2).unwrap(),
            })
            .collect();
        run_authored(&steps).unwrap()
    }

    #[test]
    fn threshold_equality_uses_committed_signed_pressure_and_the_next_index() {
        let trace = source(&[0.0, -0.5, 1.0, 0.0]);
        let actual = trace.observations[1]
            .result
            .committed
            .respiratory
            .alveolar_pressure_cmh2o;
        assert!(actual < 0.0);
        let target = select_trigger(&trace, actual.abs()).unwrap().unwrap();
        assert_eq!(
            target,
            TriggerPoint {
                start_ms: 2000,
                trigger_index: 2,
                observed_cmh2o: actual
            }
        );
        // The held input at this earlier step was more negative than its
        // committed reading; it cannot select a row before the reading warrants it.
        assert_ne!(select_trigger(&trace, 0.49).unwrap(), Some(target));
    }

    #[test]
    fn final_crossing_and_single_row_never_target_a_past_or_missing_step() {
        let final_crossing = source(&[0.0, 0.0, 1.0]);
        assert!(
            final_crossing.observations[2]
                .result
                .committed
                .respiratory
                .alveolar_pressure_cmh2o
                >= 0.4
        );
        assert_eq!(select_trigger(&final_crossing, 0.4), Ok(None));
        assert_eq!(select_trigger(&source(&[1.0]), 0.1), Ok(None));
        assert_eq!(select_trigger(&source(&[0.0; 3]), 0.01), Ok(None));
    }

    #[test]
    fn invalid_late_data_is_rejected_even_with_an_earlier_match() {
        let complete = source(&[1.0, 0.0, 0.0]);
        assert_eq!(
            select_trigger(&complete, 0.4)
                .unwrap()
                .unwrap()
                .trigger_index,
            1
        );
        for threshold in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                select_trigger(&complete, threshold),
                Err(TriggerError::Threshold)
            );
        }

        let mut bad = complete.clone();
        bad.observations[2]
            .result
            .committed
            .respiratory
            .average_flow_l_per_s = f64::NAN;
        assert_eq!(
            select_trigger(&bad, 0.4),
            Err(TriggerError::NonFiniteObservation { index: 2 })
        );
        let mut wrong_frontier = complete.clone();
        wrong_frontier.observations[2].drive.duration = StepMs::from_millis(999).unwrap();
        assert_eq!(
            select_trigger(&wrong_frontier, 0.4),
            Err(TriggerError::Frontier { index: 2 })
        );
        let mut wrong_index = complete.clone();
        wrong_index.observations[2].index = 1;
        assert_eq!(
            select_trigger(&wrong_index, 0.4),
            Err(TriggerError::RowIndex { index: 2 })
        );
        let mut too_many = complete.clone();
        too_many
            .observations
            .resize(MAX_AUTHORED_STEPS + 1, complete.observations[0]);
        assert_eq!(
            select_trigger(&too_many, 0.4),
            Err(TriggerError::TooManySteps)
        );
        let mut empty = complete;
        empty.observations.clear();
        assert_eq!(select_trigger(&empty, 0.4), Err(TriggerError::Empty));
    }
}
