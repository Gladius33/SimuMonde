//! Compare two complete authored traces of the fixed fictional P01 model.
//!
//! The caller identifies the zero-based boundary whose command can change.
//! Before that boundary the drives and actual outputs must be bit-exact;
//! afterward the comparison reports the first actual output change, not the
//! first command change. This audits deterministic observations and exact
//! inventory totals. It makes no claim about real-world or clinical behavior.

use crate::{
    authored_runner::{
        AUTHORED_RUN_SCHEMA, AuthoredObservation, AuthoredRun, MAX_AUTHORED_DURATION_MS,
        MAX_AUTHORED_STEP_MS, MAX_AUTHORED_STEPS,
    },
    coupled_passive::CalculatedPassiveStep,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TraceComparison {
    pub changed_index: usize,
    /// Zero-based index of the first differing actual output.
    pub first_divergence: Option<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TraceCompareError {
    Schema,
    Subject,
    LengthMismatch,
    RowCount,
    ChangedIndex,
    Index { index: usize },
    Timeline { index: usize },
    NonFinite { index: usize },
    Inventory { index: usize },
    Prefix { index: usize },
}

/// Compare complete traces on the same validated, positive, exact time grid.
pub fn compare_adjusted(
    baseline: &AuthoredRun,
    adjusted: &AuthoredRun,
    changed_index: usize,
) -> Result<TraceComparison, TraceCompareError> {
    if baseline.schema != AUTHORED_RUN_SCHEMA || adjusted.schema != baseline.schema {
        return Err(TraceCompareError::Schema);
    }
    if baseline.subject != adjusted.subject {
        return Err(TraceCompareError::Subject);
    }
    let len = baseline.observations.len();
    if len != adjusted.observations.len() {
        return Err(TraceCompareError::LengthMismatch);
    }
    if !(1..=MAX_AUTHORED_STEPS).contains(&len) {
        return Err(TraceCompareError::RowCount);
    }
    if changed_index >= len {
        return Err(TraceCompareError::ChangedIndex);
    }

    let mut time = 0_u64;
    let mut first_divergence = None;
    for (index, (a, b)) in baseline
        .observations
        .iter()
        .zip(&adjusted.observations)
        .enumerate()
    {
        if a.index != index || b.index != index {
            return Err(TraceCompareError::Index { index });
        }
        let duration = a.drive.duration.as_millis();
        if duration > MAX_AUTHORED_STEP_MS || a.drive.duration != b.drive.duration {
            return Err(TraceCompareError::Timeline { index });
        }
        time = time
            .checked_add(duration)
            .filter(|&value| value <= MAX_AUTHORED_DURATION_MS)
            .ok_or(TraceCompareError::Timeline { index })?;
        for row in [a, b] {
            let committed = row.result.committed;
            if committed.elapsed.as_millis() != time
                || committed.hydraulic.end.elapsed != committed.elapsed
            {
                return Err(TraceCompareError::Timeline { index });
            }
            if !output_scalars(&row.result).into_iter().all(f64::is_finite) {
                return Err(TraceCompareError::NonFinite { index });
            }
            if committed.exchange.total_nanomoles() != 100 {
                return Err(TraceCompareError::Inventory { index });
            }
        }
        let same_outcome = same_output(&a.result, &b.result);
        if index < changed_index {
            if !same_outcome || a.result.proposal != b.result.proposal || !same_drive(a, b) {
                return Err(TraceCompareError::Prefix { index });
            }
        } else if !same_outcome && first_divergence.is_none() {
            first_divergence = Some(index);
        }
    }

    Ok(TraceComparison {
        changed_index,
        first_divergence,
    })
}

fn same_drive(a: &AuthoredObservation, b: &AuthoredObservation) -> bool {
    a.drive.airway.get().to_bits() == b.drive.airway.get().to_bits()
        && a.drive.hydraulic_inflow.get().to_bits() == b.drive.hydraulic_inflow.get().to_bits()
}

fn output_scalars(result: &CalculatedPassiveStep) -> [f64; 11] {
    let water = result.committed.hydraulic;
    let air = result.committed.respiratory;
    [
        water.entered.get(),
        water.exited.get(),
        water.end.excess_volume.get(),
        water.end.relative_pressure.get(),
        water.end.upstream_pressure.get(),
        water.end.outflow.get(),
        air.volume_excursion_l,
        air.alveolar_pressure_cmh2o,
        air.displacement_l,
        air.average_flow_l_per_s,
        air.final_flow_l_per_s,
    ]
}

fn same_output(a: &CalculatedPassiveStep, b: &CalculatedPassiveStep) -> bool {
    let same_transfer =
        a.proposal == b.proposal || (a.proposal.amount.get() == 0 && b.proposal.amount.get() == 0);
    same_transfer
        && a.committed.exchange == b.committed.exchange
        && output_scalars(a).map(f64::to_bits) == output_scalars(b).map(f64::to_bits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        arterial_reservoir::FlowMlPerS,
        authored_runner::{BoundaryStep, run_authored},
        exchange_contract::{ExchangeStores, Nanomoles},
        respiratory_mechanics::HeldAirwayPressure,
        units::{ElapsedMs, StepMs},
    };

    fn neutral() -> [BoundaryStep; 3] {
        [BoundaryStep {
            duration: StepMs::from_millis(1000).unwrap(),
            airway: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
            hydraulic_inflow: FlowMlPerS::new(0.0).unwrap(),
        }; 3]
    }

    #[test]
    fn actual_runs_diverge_at_changed_boundary_and_preserve_inventories() {
        let baseline = run_authored(&neutral()).unwrap();
        let mut changed = neutral();
        changed[1].airway = HeldAirwayPressure::from_cmh2o(0.5).unwrap();
        let adjusted = run_authored(&changed).unwrap();
        assert_eq!(
            compare_adjusted(&baseline, &adjusted, 1),
            Ok(TraceComparison {
                changed_index: 1,
                first_divergence: Some(1)
            })
        );
        assert_eq!(
            compare_adjusted(&baseline, &adjusted, 2),
            Err(TraceCompareError::Prefix { index: 1 })
        );
        let mut bad_late = adjusted;
        bad_late.observations[2].result.committed.exchange =
            ExchangeStores::new(Nanomoles::new(40), Nanomoles::new(59));
        assert_eq!(
            compare_adjusted(&baseline, &bad_late, 1),
            Err(TraceCompareError::Inventory { index: 2 })
        );
    }

    #[test]
    fn changed_input_alone_is_not_state_divergence_but_prefix_is_bit_exact() {
        // Real commands differ at index 1. The subnormal change rounds
        // away against the nonzero excursion inherited from the first step.
        let mut inputs = neutral();
        inputs[0].airway = HeldAirwayPressure::from_cmh2o(0.5).unwrap();
        let baseline = run_authored(&inputs).unwrap();
        inputs[1].airway = HeldAirwayPressure::from_cmh2o(f64::from_bits(1)).unwrap();
        let changed = run_authored(&inputs).unwrap();
        assert_ne!(
            baseline.observations[1].drive,
            changed.observations[1].drive
        );
        assert_eq!(
            compare_adjusted(&baseline, &changed, 1),
            Ok(TraceComparison {
                changed_index: 1,
                first_divergence: None
            })
        );

        let baseline = run_authored(&neutral()).unwrap();
        let mut bit_changed = baseline.clone();
        let value = &mut bit_changed.observations[0]
            .result
            .committed
            .respiratory
            .volume_excursion_l;
        assert_eq!(*value, 0.0);
        *value = f64::from_bits(value.to_bits() ^ (1 << 63));
        assert_eq!(baseline, bit_changed);
        assert_eq!(
            compare_adjusted(&baseline, &bit_changed, 1),
            Err(TraceCompareError::Prefix { index: 0 })
        );
    }

    #[test]
    fn validates_schema_subject_causal_clock_and_shared_timeline() {
        let baseline = run_authored(&neutral()).unwrap();
        assert_eq!(
            compare_adjusted(&baseline, &baseline, 3),
            Err(TraceCompareError::ChangedIndex)
        );
        let mut changed = baseline.clone();
        changed.schema += 1;
        assert_eq!(
            compare_adjusted(&baseline, &changed, 1),
            Err(TraceCompareError::Schema)
        );
        changed = baseline.clone();
        changed.subject = crate::subject::SyntheticSubjectId::parse("sim-other").unwrap();
        assert_eq!(
            compare_adjusted(&baseline, &changed, 1),
            Err(TraceCompareError::Subject)
        );
        changed = baseline.clone();
        changed.observations[1].index = 0;
        assert_eq!(
            compare_adjusted(&baseline, &changed, 1),
            Err(TraceCompareError::Index { index: 1 })
        );
        changed = baseline.clone();
        changed.observations[1].result.committed.elapsed = ElapsedMs::from_millis(1000);
        assert_eq!(
            compare_adjusted(&changed, &changed, 1),
            Err(TraceCompareError::Timeline { index: 1 })
        );
        changed = baseline.clone();
        changed.observations[2]
            .result
            .committed
            .respiratory
            .final_flow_l_per_s = f64::NAN;
        assert_eq!(
            compare_adjusted(&baseline, &changed, 1),
            Err(TraceCompareError::NonFinite { index: 2 })
        );
        changed = baseline.clone();
        changed.observations.pop();
        assert_eq!(
            compare_adjusted(&baseline, &changed, 1),
            Err(TraceCompareError::LengthMismatch)
        );
    }
}
