//! One causal event in a bounded synthetic compartment scenario. This is a
//! mathematical demonstration, not a medical threshold or recommendation.

use core::fmt;

use crate::{
    authored_adjustment::{AdjustmentError, BoundaryAdjustment, apply_adjustment},
    authored_adjustment_audit::{AdjustmentAudit, AuditError, audit_adjusted_program},
    authored_program::AuthoredProgramError,
    authored_restart::authored_boundaries,
    authored_runner::{AuthoredRunError, run_authored},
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

pub fn trigger_program(
    source: &[u8],
    threshold: f64,
) -> Result<TriggerFixture, TriggerFixtureError> {
    let boundaries = authored_boundaries(source).map_err(TriggerFixtureError::Program)?;
    let baseline = run_authored(&boundaries).map_err(TriggerFixtureError::Run)?;
    let Some(trigger) =
        select_trigger(&baseline, threshold).map_err(TriggerFixtureError::Trigger)?
    else {
        return Ok(TriggerFixture {
            threshold,
            event: None,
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
    let adjusted = run_authored(&patched.steps).map_err(TriggerFixtureError::Run)?;
    let comparison = compare_adjusted(&baseline, &adjusted, audit.changed_index)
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
