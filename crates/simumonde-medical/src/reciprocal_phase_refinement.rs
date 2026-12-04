//! Two exact time subdivisions for a held fictional reciprocal phase.
//!
//! The coarse and fine calculations start from the same boundary. Only a
//! successful fine comparison advances the model. The observed difference
//! between two grids is not a general error bound or clinical validation.

use crate::{
    authored_reciprocal_program::AuthoredReciprocalPhase,
    chest_wall_closed_system::ChestWallClosedError,
    chest_wall_phase_refinement::{
        MAX_COARSE_CHEST_WALL_SUBSTEPS, RefinementDeltas, RefinementGrid, RefinementTolerance,
    },
    chest_wall_reciprocal_pair::{ChestWallReciprocalPair, ChestWallReciprocalStep},
    units::StepMs,
};

/// Endpoints plus whole-phase integrated transfers from the committed fine grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefinedReciprocalPhase {
    pub start_ms: u64,
    pub end_ms: u64,
    pub coarse_substeps: usize,
    pub fine_substeps: usize,
    /// Last coarse *substep* with its local integrated fields.
    pub coarse: ChestWallReciprocalStep,
    /// Last fine *substep* with its local integrated fields.
    pub fine: ChestWallReciprocalStep,
    pub deltas: RefinementDeltas,
    pub passive_transferred_a_to_b_ml: f64,
    pub returned_b_to_a_ml: f64,
    pub net_transferred_a_to_b_ml: f64,
}

/// Numerical disagreement is distinct from an invalid or unrepresentable run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ReciprocalRefinementError {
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
    NumericRange,
    Disagreement(RefinementDeltas),
}

/// Compare N and 2N exact held substeps and commit only the accepted fine state.
pub fn compare_reciprocal_phase(
    model: &mut ChestWallReciprocalPair,
    phase: AuthoredReciprocalPhase,
    coarse_substeps: usize,
    tolerance: RefinementTolerance,
) -> Result<RefinedReciprocalPhase, ReciprocalRefinementError> {
    use ReciprocalRefinementError as Error;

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
    let duration_ms = phase.duration.as_millis();
    if duration_ms % fine_count != 0 {
        return Err(Error::InexactPartition);
    }
    let fine_ms = duration_ms / fine_count;
    let fine_duration = StepMs::from_millis(fine_ms).ok_or(Error::InexactPartition)?;
    let coarse_duration = StepMs::from_millis(fine_ms * 2).ok_or(Error::InexactPartition)?;
    let start_ms = model.elapsed_ms();
    let end_ms = start_ms
        .checked_add(duration_ms)
        .ok_or(Error::ClockOverflow)?;

    let coarse = run_grid(
        *model,
        phase,
        coarse_duration,
        coarse_substeps,
        RefinementGrid::Coarse,
    )?;
    let fine = run_grid(
        *model,
        phase,
        fine_duration,
        fine_substeps,
        RefinementGrid::Fine,
    )?;
    if coarse.endpoint.air.elapsed_ms != end_ms || fine.endpoint.air.elapsed_ms != end_ms {
        return Err(Error::Frontier);
    }
    let deltas = RefinementDeltas {
        air_l: core::array::from_fn(|i| {
            (coarse.endpoint.air.volumes_l[i] - fine.endpoint.air.volumes_l[i]).abs()
        }),
        liquid_a_ml: (coarse.endpoint.liquid.state.a_ml - fine.endpoint.liquid.state.a_ml).abs(),
        pleural_cmh2o: (coarse.endpoint.air.pleural_end_cmh2o
            - fine.endpoint.air.pleural_end_cmh2o)
            .abs(),
    };
    if !deltas
        .air_l
        .into_iter()
        .chain([deltas.liquid_a_ml, deltas.pleural_cmh2o])
        .all(f64::is_finite)
    {
        return Err(Error::NumericRange);
    }
    if !(deltas
        .air_l
        .into_iter()
        .all(|delta| delta <= tolerance.air_l)
        && deltas.liquid_a_ml <= tolerance.liquid_a_ml
        && deltas.pleural_cmh2o <= tolerance.pleural_cmh2o)
    {
        return Err(Error::Disagreement(deltas));
    }

    *model = fine.model;
    let [passive, returned, net] = fine.integrals;
    Ok(RefinedReciprocalPhase {
        start_ms,
        end_ms,
        coarse_substeps,
        fine_substeps,
        coarse: coarse.endpoint,
        fine: fine.endpoint,
        deltas,
        passive_transferred_a_to_b_ml: passive,
        returned_b_to_a_ml: returned,
        net_transferred_a_to_b_ml: net,
    })
}

struct GridResult {
    model: ChestWallReciprocalPair,
    endpoint: ChestWallReciprocalStep,
    integrals: [f64; 3],
}

fn run_grid(
    mut model: ChestWallReciprocalPair,
    phase: AuthoredReciprocalPhase,
    duration: StepMs,
    count: usize,
    grid: RefinementGrid,
) -> Result<GridResult, ReciprocalRefinementError> {
    use ReciprocalRefinementError as Error;

    let mut time = model.elapsed_ms();
    let mut last = None;
    let mut integrals = [0.0; 3];
    for index in 0..count {
        time = time
            .checked_add(duration.as_millis())
            .ok_or(Error::ClockOverflow)?;
        let result = model
            .advance(duration, phase.held, phase.return_ml_per_s)
            .map_err(|source| Error::Step {
                grid,
                index,
                source,
            })?;
        if [
            model.elapsed_ms(),
            result.air.elapsed_ms,
            result.liquid.state.elapsed_ms,
        ] != [time; 3]
        {
            return Err(Error::Frontier);
        }
        let row = [
            result.liquid.state.transferred_a_to_b_ml,
            result.liquid.returned_b_to_a_ml,
            result.liquid.net_transferred_a_to_b_ml,
        ];
        for (total, value) in integrals.iter_mut().zip(row) {
            *total += value;
            if !total.is_finite() {
                return Err(Error::NumericRange);
            }
        }
        last = Some(result);
    }
    Ok(GridResult {
        model,
        endpoint: last.ok_or(Error::SubstepCount)?,
        integrals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_closed_system::HeldChestWallPhase, chest_wall_mechanics::ChestWallMechanics,
        closed_compliant_pair::ClosedCompliantPair, respiratory_mechanics::HeldAirwayPressure,
        shared_gauge_pressure::GaugePressurePa,
    };

    fn model(amount: f64) -> ChestWallReciprocalPair {
        let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
        let liquid = ClosedCompliantPair::new(amount, amount, 1.0, 1.0, 0.5).unwrap();
        ChestWallReciprocalPair::new(air, liquid, amount).unwrap()
    }

    fn phase(ms: u64, returned: f64) -> AuthoredReciprocalPhase {
        AuthoredReciprocalPhase {
            duration: StepMs::from_millis(ms).unwrap(),
            held: HeldChestWallPhase {
                airway: HeldAirwayPressure::from_cmh2o(1.0).unwrap(),
                muscle: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
                external_b: GaugePressurePa::from_pa(0.0).unwrap(),
            },
            return_ml_per_s: returned,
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
    fn exact_fine_commit_and_whole_phase_integrals_from_nonzero_frontier() {
        let mut actual = model(100.0);
        let init = phase(100, 0.0);
        let initial_a = actual
            .advance(init.duration, init.held, init.return_ml_per_s)
            .unwrap()
            .liquid
            .state
            .a_ml;
        let mut expected = actual;
        let mut coarse = actual;
        let coarse_phase = phase(1000, 2.0);
        let coarse_terminal = coarse
            .advance(coarse_phase.duration, coarse_phase.held, 2.0)
            .unwrap();
        let fine_phase = phase(500, 2.0);
        let first = expected
            .advance(fine_phase.duration, fine_phase.held, 2.0)
            .unwrap();
        let last = expected
            .advance(fine_phase.duration, fine_phase.held, 2.0)
            .unwrap();
        let report = compare_reciprocal_phase(&mut actual, coarse_phase, 1, tolerance()).unwrap();
        assert_eq!((report.start_ms, report.end_ms), (100, 1100));
        assert_eq!((report.coarse_substeps, report.fine_substeps), (1, 2));
        assert_eq!(report.coarse, coarse_terminal);
        assert_eq!(report.fine, last);
        assert_eq!(actual, expected);
        assert_eq!(report.returned_b_to_a_ml, 2.0);
        assert_eq!(last.liquid.returned_b_to_a_ml, 1.0);
        assert_eq!(
            report.passive_transferred_a_to_b_ml,
            first.liquid.state.transferred_a_to_b_ml + last.liquid.state.transferred_a_to_b_ml
        );
        assert_eq!(
            report.net_transferred_a_to_b_ml,
            first.liquid.net_transferred_a_to_b_ml + last.liquid.net_transferred_a_to_b_ml
        );
        assert!(
            (initial_a - report.net_transferred_a_to_b_ml - last.liquid.state.a_ml).abs() < 2e-13
        );
    }

    #[test]
    fn rejects_disagreement_invalid_grid_and_late_native_failure_atomically() {
        use ReciprocalRefinementError as Error;
        let mut actual = model(100.0);
        let before = actual;
        let tiny = RefinementTolerance {
            air_l: 1e-14,
            liquid_a_ml: 1e-14,
            pleural_cmh2o: 1e-14,
        };
        assert!(matches!(
            compare_reciprocal_phase(&mut actual, phase(1000, 0.0), 1, tiny),
            Err(Error::Disagreement(_))
        ));
        assert_eq!(
            compare_reciprocal_phase(&mut actual, phase(1001, 0.0), 1, tolerance()),
            Err(Error::InexactPartition)
        );
        assert_eq!(
            compare_reciprocal_phase(&mut actual, phase(1000, 0.0), 0, tolerance()),
            Err(Error::SubstepCount)
        );
        let bad = RefinementTolerance {
            air_l: f64::INFINITY,
            ..tolerance()
        };
        assert_eq!(
            compare_reciprocal_phase(&mut actual, phase(1000, 0.0), 1, bad),
            Err(Error::Tolerance)
        );
        assert_eq!(actual, before);
        let mut small = model(1.0);
        let before = small;
        assert!(matches!(
            compare_reciprocal_phase(&mut small, phase(1000, 0.0), 1, tolerance()),
            Err(Error::Step {
                grid: RefinementGrid::Fine,
                index: 1,
                ..
            })
        ));
        assert_eq!(small, before);
    }
}
