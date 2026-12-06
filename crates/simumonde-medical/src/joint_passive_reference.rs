//! Optional simultaneous linear mathematical reference. Not the default
//! sampled model, a pumped system, or a physiological calibration.
use crate::{
    chest_wall_closed_system::{ChestWallClosedError, HeldChestWallPhase},
    chest_wall_mechanics::ChestWallMechanics,
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    closed_compliant_pair::ClosedCompliantPair,
    units::{ElapsedMs, StepMs},
};

pub(crate) const PA_PER_CMH2O: f64 = 98.0665;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointPassiveFrame {
    pub elapsed_ms: u64,
    pub air_excursion_l: [f64; 2],
    pub liquid_ml: [f64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointPassiveError {
    Model(ChestWallClosedError),
    OutsideStorage,
    Drive,
    ClockOverflow,
    UnresolvedForce { coordinate: usize },
    UnresolvedWork,
    NumericRange,
}

#[derive(Clone, Copy)]
pub(crate) struct Prepared {
    pub resistance: [f64; 3],
    pub stiffness: [f64; 3],
    pub wall: f64,
    pub occupancy_l: f64,
    pub baseline_gradient: [f64; 3],
    pub prescribed: [f64; 3],
}

impl Prepared {
    pub(crate) fn new(
        model: &ChestWallReciprocalPair,
        held: HeldChestWallPhase,
    ) -> Result<Self, JointPassiveError> {
        let (air, liquid, reference_ml) = model.checkpoint_parts();
        let [r0, r1, c0, c1, wall, v0, v1] = air.checkpoint_values();
        let [total, a, ia, ib, conductance] = liquid.checkpoint_values();
        let b = total - a;
        let occupancy_l = (a - reference_ml) / 1000.0;
        let muscular = held.muscle.get();
        let driving = held.airway.get();
        let exterior = held.external_b.pascals();
        if muscular.abs() > crate::chest_wall_mechanics::MAX_CHEST_WALL_DRIVE_CMH2O
            || driving.abs() > crate::chest_wall_mechanics::MAX_CHEST_WALL_DRIVE_CMH2O
            || exterior.abs() > crate::closed_compliant_pair::MAX_PAIR_GAUGE_ABS_PA
        {
            return Err(JointPassiveError::Drive);
        }
        let wall_load = (v0 + v1 + occupancy_l) / wall;
        Ok(Self {
            resistance: [r0, r1, 1000.0 / (PA_PER_CMH2O * conductance)],
            stiffness: [1.0 / c0, 1.0 / c1, (ia + ib) * (1000.0 / PA_PER_CMH2O)],
            wall,
            occupancy_l,
            baseline_gradient: [
                v0 / c0 + wall_load,
                v1 / c1 + wall_load,
                (a * ia - b * ib) / PA_PER_CMH2O + wall_load,
            ],
            prescribed: [
                driving - muscular,
                driving - muscular,
                exterior / PA_PER_CMH2O - muscular,
            ],
        })
    }

    fn solve(&self, inverse_dt: f64) -> [f64; 3] {
        let weights: [f64; 3] =
            core::array::from_fn(|i| (self.resistance[i] * inverse_dt + self.stiffness[i]).recip());
        let force: [f64; 3] =
            core::array::from_fn(|i| self.prescribed[i] - self.baseline_gradient[i]);
        let common = weights.iter().zip(force).map(|(w, x)| w * x).sum::<f64>()
            / (self.wall + weights.iter().sum::<f64>());
        core::array::from_fn(|i| weights[i] * (force[i] - common))
    }
}

/// Evolve one optional simultaneous backward Euler step with three increments
/// obtained from one shared wall term. The ordinary sampled step is unchanged.
/// Both finite storage and a supported held equilibrium are required.
pub fn advance_joint_passive_reference(
    model: &mut ChestWallReciprocalPair,
    dt: StepMs,
    held: HeldChestWallPhase,
) -> Result<JointPassiveFrame, JointPassiveError> {
    use JointPassiveError as E;
    let (air, liquid, reference) = model.checkpoint_parts();
    let mut air_words = air.checkpoint_values();
    let mut liquid_words = liquid.checkpoint_values();
    let frontier = ElapsedMs::from_millis(model.elapsed_ms())
        .checked_advance(dt)
        .ok_or(E::ClockOverflow)?;
    let system = Prepared::new(model, held)?;
    let equilibrium_a = system.solve(0.0)[2].mul_add(1000.0, liquid_words[1]);
    if !(0.0..=liquid_words[0]).contains(&equilibrium_a) {
        return Err(E::OutsideStorage);
    }
    let h = dt.as_millis() as f64 / 1000.0;
    let delta = system.solve(h.recip());
    let initial_air = [air_words[5], air_words[6]];
    let initial_a = liquid_words[1];
    air_words[5] += delta[0];
    air_words[6] += delta[1];
    liquid_words[1] = delta[2].mul_add(1000.0, initial_a);
    if !(0.0..=liquid_words[0]).contains(&liquid_words[1]) {
        return Err(E::OutsideStorage);
    }
    let committed = [
        air_words[5] - initial_air[0],
        air_words[6] - initial_air[1],
        (liquid_words[1] - initial_a) / 1000.0,
    ];
    let wall_shift = committed.iter().sum::<f64>() / system.wall;
    for (i, &delta_i) in committed.iter().enumerate() {
        let terms = [
            system.prescribed[i],
            system.baseline_gradient[i],
            system.resistance[i] * delta_i / h,
            system.stiffness[i] * delta_i,
            wall_shift,
        ];
        let scale = terms.iter().map(|x| x.abs()).sum::<f64>();
        let difference = terms[0] - terms[1] - terms[2] - terms[3] - terms[4];
        if !scale.is_finite() || !difference.is_finite() {
            return Err(E::NumericRange);
        }
        if difference.abs() > 1024.0 * f64::EPSILON * scale || (delta_i == 0.0 && delta[i] != 0.0) {
            return Err(E::UnresolvedForce { coordinate: i });
        }
    }
    let air = ChestWallMechanics::from_checkpoint_values(frontier, air_words)
        .map_err(|error| E::Model(ChestWallClosedError::Air(error)))?;
    let liquid = ClosedCompliantPair::from_checkpoint_values(frontier, liquid_words)
        .map_err(|error| E::Model(ChestWallClosedError::Liquid(error)))?;
    let frame = JointPassiveFrame {
        elapsed_ms: frontier.as_millis(),
        air_excursion_l: air.volume_excursions_l(),
        liquid_ml: liquid.amounts_ml(),
    };
    *model = ChestWallReciprocalPair::new(air, liquid, reference).map_err(E::Model)?;
    Ok(frame)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        respiratory_mechanics::HeldAirwayPressure, shared_gauge_pressure::GaugePressurePa,
    };

    pub(crate) fn held(a: f64, m: f64, b: f64) -> HeldChestWallPhase {
        HeldChestWallPhase {
            airway: HeldAirwayPressure::from_cmh2o(a).unwrap(),
            muscle: HeldAirwayPressure::from_cmh2o(m).unwrap(),
            external_b: GaugePressurePa::from_pa(b).unwrap(),
        }
    }

    pub(crate) fn initial() -> ChestWallReciprocalPair {
        let c = 1000.0 / PA_PER_CMH2O;
        let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
        let liquid = ClosedCompliantPair::new(1000.0, 1000.0, c, c, c).unwrap();
        ChestWallReciprocalPair::new(air, liquid, 1000.0).unwrap()
    }

    #[test]
    fn simultaneous_wall_step_matches_a_hand_reduced_dense_system() {
        let mut model = initial();
        let dt = StepMs::from_millis(1000).unwrap();
        let zero = advance_joint_passive_reference(&mut model, dt, held(0.0, 0.0, 0.0)).unwrap();
        assert_eq!(zero.air_excursion_l, [0.0; 2]);
        assert_eq!(zero.liquid_ml, [1000.0; 2]);
        let frame = advance_joint_passive_reference(&mut model, dt, held(1.0, 0.0, 0.0)).unwrap();
        // Symmetry: 3 x + z/2 = 1, x + (7/2) z = 0.
        assert!((frame.air_excursion_l[0] - 0.35).abs() <= 1e-14);
        assert_eq!(frame.air_excursion_l[0], frame.air_excursion_l[1]);
        assert_eq!(frame.liquid_ml, [900.0, 1100.0]);
        assert_eq!(frame.elapsed_ms, 2000);
    }

    #[test]
    fn unsupported_held_equilibrium_does_not_change_any_owner() {
        let mut model = initial();
        let before = model;
        let result = advance_joint_passive_reference(
            &mut model,
            StepMs::from_millis(1).unwrap(),
            held(0.0, 0.0, 9000.0),
        );
        assert_eq!(result, Err(JointPassiveError::OutsideStorage));
        assert_eq!(model, before);
    }
}
