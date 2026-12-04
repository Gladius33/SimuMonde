//! An explicit one-step override for an authored fictional boundary program.
//!
//! The time selects an exact step start, including zero but excluding the
//! final endpoint. This does not split a step, carry a change forward, or
//! alter the source program. Inputs are synthetic model boundaries, not
//! patient data, device controls, or treatment parameters.

use crate::{
    arterial_reservoir::FlowMlPerS,
    authored_runner::{
        BoundaryStep, MAX_AUTHORED_DURATION_MS, MAX_AUTHORED_STEP_MS, MAX_AUTHORED_STEPS,
    },
    respiratory_mechanics::HeldAirwayPressure,
};

/// Replacement boundary values for one existing step start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundaryAdjustment {
    pub start_ms: u64,
    pub airway: HeldAirwayPressure,
    pub hydraulic_inflow: FlowMlPerS,
}

/// A fresh, validated sequence and the zero-based index of its selected step.
/// Identical replacement values are a valid no-op at that index.
#[derive(Clone, Debug, PartialEq)]
pub struct AdjustedProgram {
    pub changed_index: usize,
    pub steps: Vec<BoundaryStep>,
}

/// An invalid source sequence or target boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdjustmentError {
    Empty,
    TooManySteps,
    StepDuration { index: usize },
    TotalDuration { index: usize },
    NotStepStart,
}

/// Copy a bounded source sequence and replace inputs on just one step.
///
/// The full source is validated before allocating, even when the requested
/// boundary occurs early. No text budget applies because the input is a
/// typed slice, not an encoded program.
pub fn apply_adjustment(
    baseline: &[BoundaryStep],
    adjustment: BoundaryAdjustment,
) -> Result<AdjustedProgram, AdjustmentError> {
    if baseline.is_empty() {
        return Err(AdjustmentError::Empty);
    }
    if baseline.len() > MAX_AUTHORED_STEPS {
        return Err(AdjustmentError::TooManySteps);
    }

    let mut time = 0_u64;
    let mut selected = None;
    for (index, step) in baseline.iter().enumerate() {
        if time == adjustment.start_ms {
            selected = Some(index);
        }
        let duration = step.duration.as_millis();
        if duration > MAX_AUTHORED_STEP_MS {
            return Err(AdjustmentError::StepDuration { index });
        }
        time = time
            .checked_add(duration)
            .filter(|&value| value <= MAX_AUTHORED_DURATION_MS)
            .ok_or(AdjustmentError::TotalDuration { index })?;
    }

    let changed_index = selected.ok_or(AdjustmentError::NotStepStart)?;
    let mut steps = baseline.to_vec();
    steps[changed_index].airway = adjustment.airway;
    steps[changed_index].hydraulic_inflow = adjustment.hydraulic_inflow;
    Ok(AdjustedProgram {
        changed_index,
        steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::StepMs;

    fn step(duration: u64, pressure: f64, inflow: f64) -> BoundaryStep {
        BoundaryStep {
            duration: StepMs::from_millis(duration).unwrap(),
            airway: HeldAirwayPressure::from_cmh2o(pressure).unwrap(),
            hydraulic_inflow: FlowMlPerS::new(inflow).unwrap(),
        }
    }

    fn replacement(start_ms: u64) -> BoundaryAdjustment {
        BoundaryAdjustment {
            start_ms,
            airway: HeldAirwayPressure::from_cmh2o(-2.0).unwrap(),
            hydraulic_inflow: FlowMlPerS::new(0.0).unwrap(),
        }
    }

    #[test]
    fn exact_first_and_middle_step_replace_only_boundary_inputs() {
        let baseline = [
            step(400, 1.0, 3.0),
            step(700, 2.0, 4.0),
            step(200, 1.0, 3.0),
        ];
        let before = baseline;
        for (start, index, duration) in [(0, 0, 400), (400, 1, 700), (1100, 2, 200)] {
            let actual = apply_adjustment(&baseline, replacement(start)).unwrap();
            let mut expected = baseline;
            expected[index] = step(duration, -2.0, 0.0);
            assert_eq!(actual.changed_index, index);
            assert_eq!(actual.steps, expected);
            assert_eq!(baseline, before);
        }
    }

    #[test]
    fn mid_step_final_endpoint_and_later_timestamps_do_not_match() {
        let baseline = [step(250, 1.0, 3.0), step(1000, 2.0, 4.0)];
        for time in [1, 249, 251, 1249, 1250, 1251, u64::MAX] {
            assert_eq!(
                apply_adjustment(&baseline, replacement(time)),
                Err(AdjustmentError::NotStepStart)
            );
        }
    }

    #[test]
    fn identical_values_are_a_valid_no_op() {
        let baseline = [step(1, 1.0, 1.0), step(2, -2.0, 0.0)];
        let actual = apply_adjustment(&baseline, replacement(1)).unwrap();
        assert_eq!(actual.changed_index, 1);
        assert_eq!(actual.steps, baseline);
    }

    #[test]
    fn rejects_late_budget_violations_even_if_target_was_found() {
        let max_step = step(MAX_AUTHORED_STEP_MS, 0.0, 0.0);
        let mut baseline = vec![max_step; 10];
        assert_eq!(
            apply_adjustment(&baseline, replacement(0))
                .unwrap()
                .steps
                .len(),
            10
        );
        baseline.push(step(1, 0.0, 0.0));
        assert_eq!(
            apply_adjustment(&baseline, replacement(0)),
            Err(AdjustmentError::TotalDuration { index: 10 })
        );
        baseline[10] = step(MAX_AUTHORED_STEP_MS + 1, 0.0, 0.0);
        assert_eq!(
            apply_adjustment(&baseline, replacement(0)),
            Err(AdjustmentError::StepDuration { index: 10 })
        );
        assert_eq!(
            apply_adjustment(&[], replacement(0)),
            Err(AdjustmentError::Empty)
        );
        let short = step(1, 0.0, 0.0);
        let excessive = [short; MAX_AUTHORED_STEPS + 1];
        assert!(apply_adjustment(&excessive[..MAX_AUTHORED_STEPS], replacement(0)).is_ok());
        assert_eq!(
            apply_adjustment(&excessive, replacement(0)),
            Err(AdjustmentError::TooManySteps)
        );
    }
}
