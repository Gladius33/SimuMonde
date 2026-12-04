//! One causal event in a bounded synthetic compartment scenario. This is a
//! mathematical demonstration, not a medical threshold or recommendation.

use core::fmt;

use crate::{
    authored_adjustment::{AdjustmentError, BoundaryAdjustment, apply_adjustment},
    authored_adjustment_audit::{AdjustmentAudit, AuditError, audit_adjusted_program},
    authored_program::AuthoredProgramError,
    authored_restart::authored_boundaries,
    authored_runner::{AuthoredRun, AuthoredRunError, BoundaryStep, run_authored},
    authored_trace_compare::{TraceCompareError, TraceComparison, compare_adjusted},
    authored_trigger_select::{TriggerError, TriggerPoint, select_trigger},
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError},
};

#[derive(Debug)]
pub enum TriggerFixtureError {
    Program(AuthoredProgramError),
    Run(AuthoredRunError),
    Trigger(TriggerError),
    Mechanics(MechanicsError),
    Adjustment(AdjustmentError),
    Audit(AuditError),
    Comparison(TraceCompareError),
}

#[derive(Debug)]
pub struct CausalEvent {
    pub trigger: TriggerPoint,
    pub audit: AdjustmentAudit,
    pub comparison: TraceComparison,
}

#[derive(Debug)]
pub struct TriggerFixture {
    pub threshold: f64,
    pub event: Option<CausalEvent>,
}

/// A validated synthetic selection and the exact boundary commands it yields.
#[derive(Debug)]
pub struct TriggerPlan {
    pub baseline: AuthoredRun,
    pub effective: Vec<BoundaryStep>,
    pub selection: Option<(TriggerPoint, AdjustmentAudit)>,
}

/// Run the authored baseline, select a causal next step, and audit the edit.
///
/// When no trigger is selected, the effective program is the original
/// typed program. Planning does not execute the adjusted branch; a caller
/// must still check its execution, including any later model error.
pub fn prepare_trigger(source: &[u8], threshold: f64) -> Result<TriggerPlan, TriggerFixtureError> {
    let boundaries = authored_boundaries(source).map_err(TriggerFixtureError::Program)?;
    let baseline = run_authored(&boundaries).map_err(TriggerFixtureError::Run)?;
    let Some(trigger) =
        select_trigger(&baseline, threshold).map_err(TriggerFixtureError::Trigger)?
    else {
        return Ok(TriggerPlan {
            baseline,
            effective: boundaries,
            selection: None,
        });
    };
    let replacement = BoundaryAdjustment {
        start_ms: trigger.start_ms,
        airway: HeldAirwayPressure::from_cmh2o(0.0).map_err(TriggerFixtureError::Mechanics)?,
        hydraulic_inflow: boundaries[trigger.trigger_index].hydraulic_inflow,
    };
    let patched =
        apply_adjustment(&boundaries, replacement).map_err(TriggerFixtureError::Adjustment)?;
    let audit = audit_adjusted_program(&boundaries, &patched.steps, patched.changed_index)
        .map_err(TriggerFixtureError::Audit)?;
    Ok(TriggerPlan {
        baseline,
        effective: patched.steps,
        selection: Some((trigger, audit)),
    })
}

pub fn trigger_program(
    source: &[u8],
    threshold: f64,
) -> Result<TriggerFixture, TriggerFixtureError> {
    let plan = prepare_trigger(source, threshold)?;
    let Some((trigger, audit)) = plan.selection else {
        return Ok(TriggerFixture {
            threshold,
            event: None,
        });
    };
    let adjusted = run_authored(&plan.effective).map_err(TriggerFixtureError::Run)?;
    let comparison = compare_adjusted(&plan.baseline, &adjusted, audit.changed_index)
        .map_err(TriggerFixtureError::Comparison)?;
    Ok(TriggerFixture {
        threshold,
        event: Some(CausalEvent {
            trigger,
            audit,
            comparison,
        }),
    })
}

impl fmt::Display for TriggerFixture {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(out, "schema=1")?;
        writeln!(out, "fixture=authored-trigger")?;
        writeln!(out, "intended_use=fictional-simulation")?;
        writeln!(out, "threshold_cmh2o={}", self.threshold)?;
        if let Some(event) = &self.event {
            writeln!(out, "trigger=selected")?;
            writeln!(out, "source_ms={}", event.trigger.start_ms)?;
            writeln!(out, "observed_cmh2o={}", event.trigger.observed_cmh2o)?;
            writeln!(out, "selected_next_index={}", event.audit.changed_index)?;
            writeln!(out, "command_changed={}", event.audit.command_changed)?;
            if let Some(index) = event.comparison.first_divergence {
                writeln!(out, "first_divergence_index={index}")
            } else {
                writeln!(out, "first_divergence_index=none")
            }
        } else {
            writeln!(out, "trigger=none")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &[u8] = concat!(
        "p01-boundary-program-v1\nduration_ms\tairway_cmh2o\tinflow_ml_per_s\n",
        "1000\t0\t5.545177444479562\n",
        "1000\t-0.5\t5.545177444479562\n",
        "1000\t0.5\t5.545177444479562\n",
        "500\t-0\t0\n",
    )
    .as_bytes();

    #[test]
    fn effective_plan_preserves_exact_schedule_and_nonselected_input_bits() {
        let baseline = authored_boundaries(PROGRAM).unwrap();
        let plan = prepare_trigger(PROGRAM, 0.1).unwrap();
        let (trigger, audit) = plan.selection.unwrap();
        assert_eq!(trigger.start_ms, 2000);
        assert_eq!(trigger.trigger_index, 2);
        assert_eq!(trigger.observed_cmh2o, -0.25);
        assert_eq!(audit.changed_index, trigger.trigger_index);
        assert!(audit.command_changed);
        let fixture_event = trigger_program(PROGRAM, 0.1).unwrap().event.unwrap();
        assert_eq!(fixture_event.trigger, trigger);
        assert_eq!(fixture_event.audit, audit);
        assert_eq!(plan.baseline, run_authored(&baseline).unwrap());
        for (index, (original, patched)) in baseline.iter().zip(&plan.effective).enumerate() {
            assert_eq!(original.duration, patched.duration);
            assert_eq!(
                original.hydraulic_inflow.get().to_bits(),
                patched.hydraulic_inflow.get().to_bits()
            );
            if index == audit.changed_index {
                assert_eq!(patched.airway.get().to_bits(), 0.0_f64.to_bits());
            } else {
                assert_eq!(
                    original.airway.get().to_bits(),
                    patched.airway.get().to_bits()
                );
            }
        }
        let completed = run_authored(&plan.effective).unwrap();
        assert_eq!(completed.observations.len(), baseline.len());
    }

    #[test]
    fn no_trigger_retains_program_and_prior_output_contract() {
        let baseline = authored_boundaries(PROGRAM).unwrap();
        let plan = prepare_trigger(PROGRAM, 10.0).unwrap();
        assert!(plan.selection.is_none());
        assert_eq!(plan.effective, baseline);
        assert_eq!(
            plan.effective.last().unwrap().airway.get().to_bits(),
            (-0.0_f64).to_bits()
        );
        assert!(
            trigger_program(PROGRAM, 10.0)
                .unwrap()
                .to_string()
                .ends_with("\ntrigger=none\n")
        );
        assert!(matches!(
            prepare_trigger(PROGRAM, 0.0),
            Err(TriggerFixtureError::Trigger(TriggerError::Threshold))
        ));
    }
}
