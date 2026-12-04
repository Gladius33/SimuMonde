//! Audit a single selected command change between two fictional programs.
//!
//! This compares typed boundary inputs only; no model is advanced and no
//! interpretation, recommendation, or real-world intervention is implied.
//! The audit covers the whole program, including boundaries after the changed
//! index, and preserves the exact integer schedule.

use crate::authored_runner::{
    BoundaryStep, MAX_AUTHORED_DURATION_MS, MAX_AUTHORED_STEP_MS, MAX_AUTHORED_STEPS,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AdjustmentAudit {
    /// Zero-based index of the selected boundary.
    pub changed_index: usize,
    /// Sum of the exact positive durations preceding the boundary.
    pub start_ms: u64,
    /// Whether either selected command differs in its validated bit encoding.
    pub command_changed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditError {
    Empty,
    LengthMismatch,
    TooManySteps,
    ChangedIndex,
    DurationChanged { index: usize },
    StepDuration { index: usize },
    DurationBudget { index: usize },
    UnexpectedCommandChange { index: usize },
}

/// Certify that at most the selected boundary's command fields changed.
/// Both command fields on that row may be changed or left unchanged. No
/// duration may change; unselected command fields must match bit-for-bit,
/// including signed zero. This does not certify model feasibility.
pub fn audit_adjusted_program(
    original: &[BoundaryStep],
    adjusted: &[BoundaryStep],
    changed_index: usize,
) -> Result<AdjustmentAudit, AuditError> {
    if original.len() != adjusted.len() {
        return Err(AuditError::LengthMismatch);
    }
    if original.is_empty() {
        return Err(AuditError::Empty);
    }
    if original.len() > MAX_AUTHORED_STEPS {
        return Err(AuditError::TooManySteps);
    }
    if changed_index >= original.len() {
        return Err(AuditError::ChangedIndex);
    }

    let mut time = 0_u64;
    let mut result = AdjustmentAudit {
        changed_index,
        start_ms: 0,
        command_changed: false,
    };
    for (index, (a, b)) in original.iter().zip(adjusted).enumerate() {
        let duration = a.duration.as_millis();
        if a.duration != b.duration {
            return Err(AuditError::DurationChanged { index });
        }
        if duration > MAX_AUTHORED_STEP_MS {
            return Err(AuditError::StepDuration { index });
        }

        let command_changed = command_bits(*a) != command_bits(*b);
        if index == changed_index {
            result.start_ms = time;
            result.command_changed = command_changed;
        } else if command_changed {
            return Err(AuditError::UnexpectedCommandChange { index });
        }
        time = time
            .checked_add(duration)
            .filter(|&elapsed| elapsed <= MAX_AUTHORED_DURATION_MS)
            .ok_or(AuditError::DurationBudget { index })?;
    }
    Ok(result)
}

fn command_bits(step: BoundaryStep) -> (u64, u64) {
    (
        step.airway.get().to_bits(),
        step.hydraulic_inflow.get().to_bits(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        arterial_reservoir::FlowMlPerS, respiratory_mechanics::HeldAirwayPressure, units::StepMs,
    };

    fn step(ms: u64, pressure: f64, inflow: f64) -> BoundaryStep {
        BoundaryStep {
            duration: StepMs::from_millis(ms).unwrap(),
            airway: HeldAirwayPressure::from_cmh2o(pressure).unwrap(),
            hydraulic_inflow: FlowMlPerS::new(inflow).unwrap(),
        }
    }

    fn program() -> [BoundaryStep; 3] {
        [
            step(250, 1.0, 0.0),
            step(725, 0.0, 2.0),
            step(1000, -0.5, 0.0),
        ]
    }

    #[test]
    fn exact_start_at_any_boundary_and_selected_identity_is_classified() {
        let original = program();
        for (index, start) in [0, 250, 975].into_iter().enumerate() {
            assert_eq!(
                audit_adjusted_program(&original, &original, index),
                Ok(AdjustmentAudit {
                    changed_index: index,
                    start_ms: start,
                    command_changed: false,
                })
            );
            let mut adjusted = original;
            adjusted[index] = step(adjusted[index].duration.as_millis(), -0.75, 4.0);
            assert_eq!(
                audit_adjusted_program(&original, &adjusted, index),
                Ok(AdjustmentAudit {
                    changed_index: index,
                    start_ms: start,
                    command_changed: true,
                })
            );
        }
        let mut adjusted = original;
        adjusted[1] = step(725, -0.0, 2.0);
        assert_eq!(original, adjusted);
        assert!(
            audit_adjusted_program(&original, &adjusted, 1)
                .unwrap()
                .command_changed
        );
        assert_eq!(
            audit_adjusted_program(&original, &adjusted, 2),
            Err(AuditError::UnexpectedCommandChange { index: 1 })
        );
    }

    #[test]
    fn rejects_second_edits_before_or_after_and_any_selected_duration_change() {
        let original = program();
        let mut selected = original;
        selected[1] = step(725, 0.75, 2.0);
        for index in [0, 2] {
            let mut malformed = selected;
            malformed[index].hydraulic_inflow = FlowMlPerS::new(1.0).unwrap();
            assert_eq!(
                audit_adjusted_program(&original, &malformed, 1),
                Err(AuditError::UnexpectedCommandChange { index })
            );
        }
        for index in 0..3 {
            let mut malformed = selected;
            malformed[index].duration = StepMs::from_millis(142).unwrap();
            assert_eq!(
                audit_adjusted_program(&original, &malformed, 1),
                Err(AuditError::DurationChanged { index })
            );
        }
    }

    #[test]
    fn shared_budgets_are_validated_across_the_complete_timeline() {
        assert_eq!(audit_adjusted_program(&[], &[], 0), Err(AuditError::Empty));
        let original = program();
        assert_eq!(
            audit_adjusted_program(&original, &original[..2], 0),
            Err(AuditError::LengthMismatch)
        );
        assert_eq!(
            audit_adjusted_program(&original, &original, 3),
            Err(AuditError::ChangedIndex)
        );

        let max_count = [step(1, 0.0, 0.0); MAX_AUTHORED_STEPS];
        assert_eq!(
            audit_adjusted_program(&max_count, &max_count, 127)
                .unwrap()
                .start_ms,
            127
        );
        let too_many = [step(1, 0.0, 0.0); MAX_AUTHORED_STEPS + 1];
        assert_eq!(
            audit_adjusted_program(&too_many, &too_many, 0),
            Err(AuditError::TooManySteps)
        );

        let exact_budget = [step(MAX_AUTHORED_STEP_MS, 0.0, 0.0); 10];
        assert_eq!(
            audit_adjusted_program(&exact_budget, &exact_budget, 9)
                .unwrap()
                .start_ms,
            540_000
        );
        let over = [step(u64::MAX, 0.0, 0.0)];
        assert_eq!(
            audit_adjusted_program(&over, &over, 0),
            Err(AuditError::StepDuration { index: 0 })
        );
        let mut over = exact_budget.to_vec();
        over.push(step(1, 0.0, 0.0));
        assert_eq!(
            audit_adjusted_program(&over, &over, 0),
            Err(AuditError::DurationBudget { index: 10 })
        );
    }
}
