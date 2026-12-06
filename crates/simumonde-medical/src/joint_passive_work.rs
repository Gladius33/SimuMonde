//! Discrete mechanical work for the optional simultaneous reference. No
//! interface reset or sample-defect compensation appears in this ledger.
use crate::{
    chest_wall_closed_system::HeldChestWallPhase,
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    joint_passive_reference::{
        JointPassiveError, JointPassiveFrame, PA_PER_CMH2O, Prepared,
        advance_joint_passive_reference,
    },
    units::StepMs,
};
const TO_JOULES: f64 = PA_PER_CMH2O * 0.001;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointPassiveWork {
    pub frame: JointPassiveFrame,
    pub external_work_j: f64,
    pub stored_change_j: f64,
    pub physical_loss_j: f64,
    pub implicit_loss_j: f64,
    pub uncorrected_residual_j: f64,
    pub bound_j: f64,
}

/// Verify independent signed storage and physical/numeric losses before
/// publishing the jointly committed mathematical state.
pub fn advance_joint_passive_work(
    model: &mut ChestWallReciprocalPair,
    dt: StepMs,
    held: HeldChestWallPhase,
) -> Result<JointPassiveWork, JointPassiveError> {
    use JointPassiveError as E;
    let prepared = Prepared::new(model, held)?;
    let (a, l, _) = model.checkpoint_parts();
    let initial_air = a.volume_excursions_l();
    let initial_liquid = l.amounts_ml();
    let [_, _, inv_a, inv_b, _] = l.checkpoint_values();
    let elapsed = dt.as_millis() as f64 / 1000.0;
    let mut staged = *model;
    let frame = advance_joint_passive_reference(&mut staged, dt, held)?;
    let endpoint = frame.air_excursion_l;
    let delta = [
        endpoint[0] - initial_air[0],
        endpoint[1] - initial_air[1],
        (frame.liquid_ml[0] - initial_liquid[0]) / 1000.0,
    ];
    let wall_delta = delta.iter().sum::<f64>();
    let original_wall = initial_air.iter().sum::<f64>() + prepared.occupancy_l;
    // Evaluate the physical storage difference from coordinate midpoints,
    // including the derived liquid chamber B, not the solver's force vector.
    let balanced_storage = [
        0.5 * delta[0] * (endpoint[0] + initial_air[0]) * prepared.stiffness[0],
        0.5 * delta[1] * (endpoint[1] + initial_air[1]) * prepared.stiffness[1],
        0.5 * wall_delta * (2.0 * original_wall + wall_delta) / prepared.wall,
        0.5 * delta[2] * inv_a * (initial_liquid[0] + frame.liquid_ml[0]) / PA_PER_CMH2O,
        -0.5 * delta[2] * inv_b * (initial_liquid[1] + frame.liquid_ml[1]) / PA_PER_CMH2O,
    ];
    let exterior: [f64; 3] = core::array::from_fn(|i| delta[i] * prepared.prescribed[i]);
    let physical = |i: usize| prepared.resistance[i] * delta[i] * delta[i] / elapsed;
    let numerical = |i: usize| prepared.stiffness[i] * delta[i] * delta[i] / 2.0;
    let external_work_j = exterior.iter().sum::<f64>() * TO_JOULES;
    let stored_change_j = balanced_storage.iter().sum::<f64>() * TO_JOULES;
    let physical_loss_j = (0..3).map(physical).sum::<f64>() * TO_JOULES;
    let implicit_loss_j = ((0..3).map(numerical).sum::<f64>()
        + 0.5 * wall_delta * wall_delta / prepared.wall)
        * TO_JOULES;
    let uncorrected_residual_j =
        external_work_j - stored_change_j - physical_loss_j - implicit_loss_j;
    let scale = (exterior
        .iter()
        .chain(&balanced_storage)
        .map(|x| x.abs())
        .sum::<f64>()
        * TO_JOULES)
        + physical_loss_j
        + implicit_loss_j;
    let bound_j = 2048.0 * f64::EPSILON * scale;
    if !uncorrected_residual_j.is_finite() || !bound_j.is_finite() {
        return Err(E::NumericRange);
    }
    if uncorrected_residual_j.abs() > bound_j {
        return Err(E::UnresolvedWork);
    }
    *model = staged;
    Ok(JointPassiveWork {
        frame,
        external_work_j,
        stored_change_j,
        physical_loss_j,
        implicit_loss_j,
        uncorrected_residual_j,
        bound_j,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::joint_passive_reference::tests::{held, initial};

    #[test]
    fn joint_ledger_closes_without_an_interface_reset_or_added_work() {
        let mut model = initial();
        let phase = advance_joint_passive_work(
            &mut model,
            StepMs::from_millis(1000).unwrap(),
            held(1.0, 0.0, 0.0),
        )
        .unwrap();
        for (x, y) in [
            (phase.external_work_j, 0.7),
            (phase.stored_change_j, 0.2225),
            (phase.physical_loss_j, 0.255),
            (phase.implicit_loss_j, 0.2225),
        ] {
            assert!((x - y * TO_JOULES).abs() <= 2e-15, "{x} vs {y}");
        }
        assert!(phase.uncorrected_residual_j.abs() <= phase.bound_j);
    }

    #[test]
    fn directed_external_gauge_and_prescribed_muscle_are_accounted_on_all_coordinates() {
        let mut audited = initial();
        let mut plain = audited;
        let dt = StepMs::from_millis(350).unwrap();
        let spec = held(0.8, 0.15, 5.0);
        let work = advance_joint_passive_work(&mut audited, dt, spec).unwrap();
        assert_eq!(
            work.frame,
            advance_joint_passive_reference(&mut plain, dt, spec).unwrap()
        );
        assert_eq!(audited, plain);
        let predicted = (0.65 * work.frame.air_excursion_l.iter().sum::<f64>()
            + (5.0 / PA_PER_CMH2O - 0.15) * (work.frame.liquid_ml[0] - 1000.0) / 1000.0)
            * TO_JOULES;
        assert!((work.external_work_j - predicted).abs() <= 1e-14);
        assert!(work.uncorrected_residual_j.abs() <= work.bound_j);
    }
}
