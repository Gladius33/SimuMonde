//! Bounded agreement check for an artificial inert phase. Agreement between
//! two nested numerical grids is not a bound against exact dynamics.

use crate::{
    authored_inert_subdivision::{
        InertSubdividedPhase, InertSubdivisionError, MAX_INERT_SUBSTEPS, advance_inert_subdivided,
    },
    authored_reciprocal_program::AuthoredReciprocalPhase,
    reciprocal_inert_trial::{ReciprocalInertTrial, ReciprocalInertTrialError},
    steady_inert_circulation::SteadyInertCirculationError,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertRefinementTolerance {
    pub air_l: f64,
    pub liquid_a_ml: f64,
    pub tracer_a: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertRefinementDeltas {
    pub air_l: [f64; 2],
    pub liquid_a_ml: f64,
    pub tracer_a: f64,
}

#[derive(Debug)]
pub struct InertRefinementResult {
    pub coarse: InertSubdividedPhase,
    pub fine: InertSubdividedPhase,
    pub deltas: InertRefinementDeltas,
}

#[derive(Debug)]
pub enum InertRefinementError {
    InvalidMaximum,
    InvalidTolerance,
    NumericRange,
    Grid {
        substeps: usize,
        source: InertSubdivisionError,
    },
    Unresolved {
        last_tried: usize,
        last_deltas: Option<InertRefinementDeltas>,
    },
}

/// Compare consecutive feasible powers of two starting at the same state.
/// A donor budget failure can call for a smaller held substep; other errors
/// are returned without guessing an alternate interpretation.
pub fn refine_inert_phase(
    model: &mut ReciprocalInertTrial,
    phase: AuthoredReciprocalPhase,
    max_substeps: usize,
    tolerance: InertRefinementTolerance,
) -> Result<InertRefinementResult, InertRefinementError> {
    use InertRefinementError as Error;
    if !(2..=MAX_INERT_SUBSTEPS).contains(&max_substeps) {
        return Err(Error::InvalidMaximum);
    }
    if ![tolerance.air_l, tolerance.liquid_a_ml, tolerance.tracer_a]
        .into_iter()
        .all(|v| v.is_finite() && v > 0.0)
    {
        return Err(Error::InvalidTolerance);
    }
    let mut previous: Option<InertSubdividedPhase> = None;
    let mut last_deltas = None;
    let mut last_tried = 0;
    let mut substeps = 1;
    while substeps <= max_substeps && (substeps as u64) <= phase.duration.as_millis() {
        last_tried = substeps;
        let mut candidate = *model;
        let fine = match advance_inert_subdivided(&mut candidate, phase, substeps) {
            Ok(row) => row,
            Err(InertSubdivisionError::Step {
                source:
                    ReciprocalInertTrialError::Tracer(SteadyInertCirculationError::ExcessTransfer {
                        ..
                    }),
                ..
            }) => {
                previous = None;
                last_deltas = None;
                substeps *= 2;
                continue;
            }
            Err(source) => return Err(Error::Grid { substeps, source }),
        };
        if let Some(coarse) = previous.take() {
            let before = &coarse.final_step;
            let after = &fine.final_step;
            let [ca, cb] = before.mechanics.air.volumes_l;
            let [fa, fb] = after.mechanics.air.volumes_l;
            let deltas = InertRefinementDeltas {
                air_l: [(fa - ca).abs(), (fb - cb).abs()],
                liquid_a_ml: (after.mechanics.liquid.liquid.state.a_ml
                    - before.mechanics.liquid.liquid.state.a_ml)
                    .abs(),
                tracer_a: (after.tracer.state.a_amount - before.tracer.state.a_amount).abs(),
            };
            if ![
                deltas.air_l[0],
                deltas.air_l[1],
                deltas.liquid_a_ml,
                deltas.tracer_a,
            ]
            .into_iter()
            .all(f64::is_finite)
            {
                return Err(Error::NumericRange);
            }
            if deltas.air_l.into_iter().all(|d| d <= tolerance.air_l)
                && deltas.liquid_a_ml <= tolerance.liquid_a_ml
                && deltas.tracer_a <= tolerance.tracer_a
            {
                *model = candidate;
                return Ok(InertRefinementResult {
                    coarse,
                    fine,
                    deltas,
                });
            }
            last_deltas = Some(deltas);
        }
        previous = Some(fine);
        substeps *= 2;
    }
    Err(Error::Unresolved {
        last_tried,
        last_deltas,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_closed_system::HeldChestWallPhase, chest_wall_mechanics::ChestWallMechanics,
        chest_wall_reciprocal_pair::ChestWallReciprocalPair,
        closed_compliant_pair::ClosedCompliantPair, respiratory_mechanics::HeldAirwayPressure,
        shared_gauge_pressure::GaugePressurePa, steady_inert_circulation::SteadyInertCirculation,
        units::StepMs,
    };

    fn trial() -> ReciprocalInertTrial {
        let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
        let liquid = ClosedCompliantPair::new(120.0, 80.0, 1.0, 1.0, 0.5).unwrap();
        let pair = ChestWallReciprocalPair::new(air, liquid, 120.0).unwrap();
        ReciprocalInertTrial::new(pair, SteadyInertCirculation::new(100.0, 0.0).unwrap()).unwrap()
    }

    fn phase(ms: u64, external_b_pa: f64) -> AuthoredReciprocalPhase {
        AuthoredReciprocalPhase {
            duration: StepMs::from_millis(ms).unwrap(),
            held: HeldChestWallPhase {
                airway: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
                muscle: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
                external_b: GaugePressurePa::from_pa(external_b_pa).unwrap(),
            },
            return_ml_per_s: 20.0,
        }
    }

    const WIDE: InertRefinementTolerance = InertRefinementTolerance {
        air_l: 1.0,
        liquid_a_ml: 1.0,
        tracer_a: 100.0,
    };

    #[test]
    fn only_consecutive_feasible_grids_commit_after_rate_budget_rejection() {
        let mut model = trial();
        let before = model;
        let p = phase(10000, 0.0);
        assert!(matches!(
            refine_inert_phase(&mut model, p, 4, WIDE),
            Err(InertRefinementError::Unresolved {
                last_tried: 4,
                last_deltas: None
            })
        ));
        assert_eq!(model, before);
        let same = refine_inert_phase(&mut model, p, 8, WIDE).unwrap();
        assert_eq!((same.coarse.substeps, same.fine.substeps), (4, 8));
        assert_eq!(same.fine.returned_b_to_a_ml, 200.0);
        let mut direct = before;
        assert_eq!(
            advance_inert_subdivided(&mut direct, p, 8).unwrap(),
            same.fine
        );
        assert_eq!(model, direct);
    }

    #[test]
    fn invalid_physical_equilibrium_is_not_retried_and_no_second_grid_stays_unresolved() {
        let mut model = trial();
        let before = model;
        assert!(matches!(
            refine_inert_phase(&mut model, phase(1000, -1000.0), 64, WIDE),
            Err(InertRefinementError::Grid { substeps: 1, .. })
        ));
        assert!(matches!(
            refine_inert_phase(&mut model, phase(1, 0.0), 64, WIDE),
            Err(InertRefinementError::Unresolved { last_tried: 1, .. })
        ));
        assert_eq!(model, before);
    }
}
