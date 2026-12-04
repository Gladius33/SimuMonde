//! Bounded two-grid acceptance for a fictional held joint phase.
//!
//! The same held command is evaluated from the same committed initial
//! state on N and 2N exact integer-millisecond subdivisions. The two
//! terminal states are compared on explicitly named coordinates and units.
//! Agreement is a two-grid observation, not an error bound, proof of
//! convergence, or clinical validation. Only the finer state can commit.

use crate::{
    chest_wall_closed_system::{
        ChestWallClosedError, ChestWallClosedStep, ChestWallClosedSystem, HeldChestWallPhase,
    },
    units::StepMs,
};

/// At most 64 coarse or 128 fine substeps in one held comparison.
pub const MAX_COARSE_CHEST_WALL_SUBSTEPS: usize = 64;

/// Strictly positive absolute tolerances in the given coordinate units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefinementTolerance {
    pub air_l: f64,
    pub liquid_a_ml: f64,
    pub pleural_cmh2o: f64,
}

/// Absolute differences of the two discretized terminal states.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefinementDeltas {
    pub air_l: [f64; 2],
    pub liquid_a_ml: f64,
    pub pleural_cmh2o: f64,
}

/// A successful fine commit and its paired coarse/fine evidence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefinedChestWallPhase {
    pub start_ms: u64,
    pub end_ms: u64,
    pub coarse_substeps: usize,
    pub fine_substeps: usize,
    /// Last coarse *substep* record, not a phase integral.
    pub coarse: ChestWallClosedStep,
    /// Last fine *substep* record, not a phase integral.
    pub fine: ChestWallClosedStep,
    pub deltas: RefinementDeltas,
}

/// Grid where a staged native advance failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefinementGrid {
    Coarse,
    Fine,
}

/// Invalid comparison inputs, failed native phase, or disagreement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChestWallRefinementError {
    SubstepCount,
    InexactPartition,
    Tolerance,
    ClockOverflow,
    Step {
        grid: RefinementGrid,
        index: usize,
        source: ChestWallClosedError,
    },
    Frontier,
    Disagreement(RefinementDeltas),
}

/// Compare one held phase on both grids, then publish only agreement.
pub fn compare_held_phase(
    model: &mut ChestWallClosedSystem,
    duration: StepMs,
    held: HeldChestWallPhase,
    coarse_substeps: usize,
    tolerance: RefinementTolerance,
) -> Result<RefinedChestWallPhase, ChestWallRefinementError> {
    use ChestWallRefinementError as Error;

    if !(1..=MAX_COARSE_CHEST_WALL_SUBSTEPS).contains(&coarse_substeps) {
        return Err(Error::SubstepCount);
    }
    if ![
        tolerance.air_l,
        tolerance.liquid_a_ml,
        tolerance.pleural_cmh2o,
    ]
    .into_iter()
    .all(|value| value.is_finite() && value > 0.0)
    {
        return Err(Error::Tolerance);
    }
    let fine_substeps = 2 * coarse_substeps;
    let fine_count = fine_substeps as u64;
    let duration_ms = duration.as_millis();
    if duration_ms % fine_count != 0 {
        return Err(Error::InexactPartition);
    }
    let fine_ms = duration_ms / fine_count;
    let duration_fine = StepMs::from_millis(fine_ms).ok_or(Error::InexactPartition)?;
    let duration_coarse = StepMs::from_millis(2 * fine_ms).ok_or(Error::InexactPartition)?;
    let start_ms = model.elapsed_ms();
    let end_ms = start_ms
        .checked_add(duration_ms)
        .ok_or(Error::ClockOverflow)?;

    let (coarse, _) = run_grid(
        *model,
        duration_coarse,
        held,
        coarse_substeps,
        RefinementGrid::Coarse,
    )?;
    let (fine, candidate) = run_grid(
        *model,
        duration_fine,
        held,
        fine_substeps,
        RefinementGrid::Fine,
    )?;
    if [
        coarse.air.elapsed_ms,
        coarse.liquid.elapsed_ms,
        fine.air.elapsed_ms,
        fine.liquid.elapsed_ms,
        candidate.elapsed_ms(),
    ]
    .into_iter()
    .any(|time| time != end_ms)
    {
        return Err(Error::Frontier);
    }
    let deltas = RefinementDeltas {
        air_l: core::array::from_fn(|i| (coarse.air.volumes_l[i] - fine.air.volumes_l[i]).abs()),
        liquid_a_ml: (coarse.liquid.a_ml - fine.liquid.a_ml).abs(),
        pleural_cmh2o: (coarse.air.pleural_end_cmh2o - fine.air.pleural_end_cmh2o).abs(),
    };
    if !(deltas
        .air_l
        .into_iter()
        .all(|delta| delta <= tolerance.air_l)
        && deltas.liquid_a_ml <= tolerance.liquid_a_ml
        && deltas.pleural_cmh2o <= tolerance.pleural_cmh2o)
    {
        return Err(Error::Disagreement(deltas));
    }

    *model = candidate;
    Ok(RefinedChestWallPhase {
        start_ms,
        end_ms,
        coarse_substeps,
        fine_substeps,
        coarse,
        fine,
        deltas,
    })
}

fn run_grid(
    mut model: ChestWallClosedSystem,
    duration: StepMs,
    held: HeldChestWallPhase,
    steps: usize,
    grid: RefinementGrid,
) -> Result<(ChestWallClosedStep, ChestWallClosedSystem), ChestWallRefinementError> {
    let mut last = None;
    for index in 0..steps {
        last = Some(model.advance(duration, held).map_err(|source| {
            ChestWallRefinementError::Step {
                grid,
                index,
                source,
            }
        })?);
    }
    Ok((last.ok_or(ChestWallRefinementError::SubstepCount)?, model))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_mechanics::ChestWallMechanics, closed_compliant_pair::ClosedCompliantPair,
        respiratory_mechanics::HeldAirwayPressure, shared_gauge_pressure::GaugePressurePa,
    };

    fn model(amount: f64) -> ChestWallClosedSystem {
        let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
        let liquid = ClosedCompliantPair::new(amount, amount, 1.0, 1.0, 0.5).unwrap();
        ChestWallClosedSystem::new(air, liquid).unwrap()
    }

    fn duration(ms: u64) -> StepMs {
        StepMs::from_millis(ms).unwrap()
    }

    fn held() -> HeldChestWallPhase {
        HeldChestWallPhase {
            airway: HeldAirwayPressure::from_cmh2o(1.0).unwrap(),
            muscle: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
            external_b: GaugePressurePa::from_pa(0.0).unwrap(),
        }
    }

    fn tolerance() -> RefinementTolerance {
        RefinementTolerance {
            air_l: 1.0,
            liquid_a_ml: 100.0,
            pleural_cmh2o: 1.0,
        }
    }

    #[test]
    fn commits_exact_fine_state_from_nonzero_frontier() {
        let phase = held();
        let mut actual = model(100.0);
        actual.advance(duration(125), phase).unwrap();
        let mut expected = actual;
        let mut coarse = actual;
        let coarse_endpoint = coarse.advance(duration(1000), phase).unwrap();
        expected.advance(duration(500), phase).unwrap();
        let fine_endpoint = expected.advance(duration(500), phase).unwrap();

        let report =
            compare_held_phase(&mut actual, duration(1000), phase, 1, tolerance()).unwrap();
        assert_eq!((report.start_ms, report.end_ms), (125, 1125));
        assert_eq!((report.coarse_substeps, report.fine_substeps), (1, 2));
        assert_eq!(report.coarse, coarse_endpoint);
        assert_eq!(report.fine, fine_endpoint);
        assert_eq!(actual, expected);
        assert_ne!(actual, coarse);
        assert!(report.deltas.liquid_a_ml > 0.0);
        assert!(report.deltas.pleural_cmh2o > 0.0);
        assert!(report.deltas.air_l.into_iter().all(|delta| delta > 0.0));
    }

    #[test]
    fn disagreement_and_bad_partitions_never_publish() {
        use ChestWallRefinementError as Error;
        let mut actual = model(100.0);
        let before = actual;
        let tiny = RefinementTolerance {
            air_l: 1e-14,
            liquid_a_ml: 1e-14,
            pleural_cmh2o: 1e-14,
        };
        assert!(matches!(
            compare_held_phase(&mut actual, duration(1000), held(), 1, tiny),
            Err(Error::Disagreement(_))
        ));
        assert_eq!(
            compare_held_phase(&mut actual, duration(1001), held(), 1, tolerance()),
            Err(Error::InexactPartition)
        );
        for count in [0, MAX_COARSE_CHEST_WALL_SUBSTEPS + 1, usize::MAX] {
            assert_eq!(
                compare_held_phase(&mut actual, duration(1000), held(), count, tolerance()),
                Err(Error::SubstepCount)
            );
        }
        let invalid = RefinementTolerance {
            air_l: 0.0,
            ..tolerance()
        };
        assert_eq!(
            compare_held_phase(&mut actual, duration(1000), held(), 1, invalid),
            Err(Error::Tolerance)
        );
        assert_eq!(actual, before);
    }

    #[test]
    fn only_a_late_fine_step_fails_without_exposing_either_grid() {
        let mut actual = model(1.0);
        let before = actual;
        let mut only_coarse = before;
        only_coarse.advance(duration(1000), held()).unwrap();
        assert!(matches!(
            compare_held_phase(&mut actual, duration(1000), held(), 1, tolerance()),
            Err(ChestWallRefinementError::Step {
                grid: RefinementGrid::Fine,
                index: 1,
                ..
            })
        ));
        assert_eq!(actual, before);
    }
}
