//! Compare two complete runs of one synthetic model program, changing only
//! one boundary drive. This is a mathematical counterfactual, not a medical
//! action, device or treatment protocol.

use core::fmt;

use crate::{
    authored_adjustment::{AdjustmentError, BoundaryAdjustment, apply_adjustment},
    authored_program::AuthoredProgramError,
    authored_restart::authored_boundaries,
    authored_runner::{AuthoredRun, AuthoredRunError, run_authored},
    authored_trace_compare::{TraceCompareError, TraceComparison, compare_adjusted},
};

#[derive(Debug)]
pub enum AdjustmentFixtureError {
    Program(AuthoredProgramError),
    Adjustment(AdjustmentError),
    Baseline(AuthoredRunError),
    Adjusted(AuthoredRunError),
    Comparison(TraceCompareError),
}

#[derive(Debug)]
pub struct AdjustmentFixture {
    pub start_ms: u64,
    pub baseline: AuthoredRun,
    pub adjusted: AuthoredRun,
    pub comparison: TraceComparison,
}

pub fn compare_program(
    source: &[u8],
    adjustment: BoundaryAdjustment,
) -> Result<AdjustmentFixture, AdjustmentFixtureError> {
    let boundaries = authored_boundaries(source).map_err(AdjustmentFixtureError::Program)?;
    let patched =
        apply_adjustment(&boundaries, adjustment).map_err(AdjustmentFixtureError::Adjustment)?;
    let baseline = run_authored(&boundaries).map_err(AdjustmentFixtureError::Baseline)?;
    let adjusted = run_authored(&patched.steps).map_err(AdjustmentFixtureError::Adjusted)?;
    let comparison = compare_adjusted(&baseline, &adjusted, patched.changed_index)
        .map_err(AdjustmentFixtureError::Comparison)?;
    Ok(AdjustmentFixture {
        start_ms: adjustment.start_ms,
        baseline,
        adjusted,
        comparison,
    })
}

impl fmt::Display for AdjustmentFixture {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(out, "schema=1")?;
        writeln!(out, "fixture=authored-adjustment")?;
        writeln!(out, "intended_use=fictional-simulation")?;
        writeln!(out, "subject={}", self.baseline.subject)?;
        writeln!(out, "changed_start_ms={}", self.start_ms)?;
        writeln!(out, "changed_index={}", self.comparison.changed_index)?;
        match self.comparison.first_divergence {
            Some(index) => writeln!(out, "first_divergence_index={index}")?,
            None => writeln!(out, "first_divergence_index=none")?,
        }
        writeln!(
            out,
            concat!(
                "index\telapsed_ms\tboundary_edit\tbaseline_airway_cmh2o\tadjusted_airway_cmh2o\t",
                "baseline_inflow_ml_per_s\tadjusted_inflow_ml_per_s\tbaseline_excursion_l\tadjusted_excursion_l\t",
                "baseline_total_nmol\tadjusted_total_nmol"
            )
        )?;
        for (before, after) in self
            .baseline
            .observations
            .iter()
            .zip(&self.adjusted.observations)
        {
            let a = before.result.committed;
            let b = after.result.committed;
            let edit = if before.index == self.comparison.changed_index {
                "selected"
            } else {
                "none"
            };
            writeln!(
                out,
                "{}\t{}\t{edit}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                before.index,
                a.elapsed.as_millis(),
                before.drive.airway.get(),
                after.drive.airway.get(),
                before.drive.hydraulic_inflow.get(),
                after.drive.hydraulic_inflow.get(),
                a.respiratory.volume_excursion_l,
                b.respiratory.volume_excursion_l,
                a.exchange.total_nanomoles(),
                b.exchange.total_nanomoles(),
            )?;
        }
        Ok(())
    }
}
