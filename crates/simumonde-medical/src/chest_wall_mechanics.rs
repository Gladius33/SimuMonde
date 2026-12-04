//! A fictional shared compliant boundary over two passive air stores.
//!
//! The boundary pressure is `P_pl = P_muscle + (V0 + V1) / C_wall` and
//! an optional held liquid displacement enters the same sum in L, and
//! each signed excursion solves `dVi/dt = (P_air - P_pl - Vi/Ci) / Ri`.
//! A held step uses simultaneous backward Euler for both regions. This
//! discrete update is not the exact continuous trajectory; subdividing a
//! step can change the result. It is an isolated mechanical exercise,
//! not a clinical model, diagnosis, device setting, or treatment rule.

use crate::{
    respiratory_mechanics::HeldAirwayPressure,
    units::{ElapsedMs, StepMs},
};

/// Bounds of the synthetic numeric domain (not typical regional values).
pub const MIN_CHEST_WALL_COEFFICIENT: f64 = 1e-12;
pub const MAX_CHEST_WALL_COEFFICIENT: f64 = 1e12;
pub const MAX_CHEST_WALL_EXCURSION_L: f64 = 1e12;
pub const MAX_CHEST_WALL_DRIVE_CMH2O: f64 = 1e12;
/// Individual bound on held fictional liquid occupancy or its reference.
pub const MAX_HELD_LIQUID_OCCUPANCY_ML: f64 = 1e15;

/// Invalid coefficient, observation, or unrepresentable transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChestWallError {
    Resistance { region: usize },
    Compliance { region: usize },
    WallCompliance,
    LiquidOccupancy,
    Excursion { region: usize },
    DriveRange,
    ClockOverflow,
    NumericRange,
}

/// Held liquid displacement relative to an explicit occupancy reference.
///
/// This supplies a signed volume to the cavity equation, not an
/// inferred feedback gain or a model of tissue or a real organ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldLiquidOccupancy {
    displacement_l: f64,
}

impl HeldLiquidOccupancy {
    /// Validate both held volumes in mL before converting the difference.
    pub fn new(actual_ml: f64, reference_ml: f64) -> Result<Self, ChestWallError> {
        let limits = 0.0..=MAX_HELD_LIQUID_OCCUPANCY_ML;
        if !limits.contains(&actual_ml) || !limits.contains(&reference_ml) {
            return Err(ChestWallError::LiquidOccupancy);
        }
        let displacement_l = (actual_ml - reference_ml) / 1000.0;
        Ok(Self {
            displacement_l: if displacement_l == 0.0 {
                0.0
            } else {
                displacement_l
            },
        })
    }

    /// The signed occupancy difference in L.
    #[must_use]
    pub const fn displacement_l(self) -> f64 {
        self.displacement_l
    }
}

/// Both committed excursions and shared boundary pressures for one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChestWallStep {
    pub elapsed_ms: u64,
    pub volumes_l: [f64; 2],
    pub pleural_start_cmh2o: f64,
    pub pleural_end_cmh2o: f64,
}

/// Two regional resistances and compliances with one shared wall compliance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChestWallMechanics {
    resistance: [f64; 2],
    compliance: [f64; 2],
    wall_compliance: f64,
    volumes_l: [f64; 2],
    elapsed: ElapsedMs,
}

impl ChestWallMechanics {
    /// Construct a validated independent zero-time synthetic state.
    pub fn new(
        resistance: [f64; 2],
        compliance: [f64; 2],
        chestwall_compliance: f64,
        volumes: [f64; 2],
    ) -> Result<Self, ChestWallError> {
        let limits = MIN_CHEST_WALL_COEFFICIENT..=MAX_CHEST_WALL_COEFFICIENT;
        for region in 0..2 {
            if !limits.contains(&resistance[region]) {
                return Err(ChestWallError::Resistance { region });
            }
            if !limits.contains(&compliance[region]) {
                return Err(ChestWallError::Compliance { region });
            }
            if !valid_excursion(volumes[region]) {
                return Err(ChestWallError::Excursion { region });
            }
        }
        if !limits.contains(&chestwall_compliance) {
            return Err(ChestWallError::WallCompliance);
        }
        Ok(Self {
            resistance,
            compliance,
            wall_compliance: chestwall_compliance,
            volumes_l: volumes,
            elapsed: ElapsedMs::ZERO,
        })
    }

    /// Replace the synthetic coefficients at the current committed frontier.
    ///
    /// The elapsed time and both signed volume excursions are unchanged,
    /// including their bits. Derived pressure can change immediately; no
    /// energy continuity is implied. Invalid coefficients leave this state
    /// unchanged.
    pub fn reconfigure(
        &mut self,
        resistance: [f64; 2],
        compliance: [f64; 2],
        chestwall_compliance: f64,
    ) -> Result<(), ChestWallError> {
        let mut candidate =
            Self::new(resistance, compliance, chestwall_compliance, self.volumes_l)?;
        candidate.elapsed = self.elapsed;
        *self = candidate;
        Ok(())
    }

    /// The current committed signed excursions (L).
    #[must_use]
    pub const fn volume_excursions_l(&self) -> [f64; 2] {
        self.volumes_l
    }

    /// The current exact simulation frontier.
    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed.as_millis()
    }

    /// Authoritative coefficient and excursion words in stable field order.
    pub(crate) const fn checkpoint_values(&self) -> [f64; 7] {
        [
            self.resistance[0],
            self.resistance[1],
            self.compliance[0],
            self.compliance[1],
            self.wall_compliance,
            self.volumes_l[0],
            self.volumes_l[1],
        ]
    }

    /// Restore and revalidate the authoritative state, including its exact time.
    pub(crate) fn from_checkpoint_values(
        elapsed: ElapsedMs,
        values: [f64; 7],
    ) -> Result<Self, ChestWallError> {
        let [r0, r1, c0, c1, wall, v0, v1] = values;
        let mut mechanics = Self::new([r0, r1], [c0, c1], wall, [v0, v1])?;
        mechanics.elapsed = elapsed;
        Ok(mechanics)
    }

    /// Current shared pressure referenced to the same gauge as the held input.
    pub fn pleural_airway_reference(
        &self,
        muscle: HeldAirwayPressure,
    ) -> Result<HeldAirwayPressure, ChestWallError> {
        let muscle = validate_drive(muscle)?;
        self.pleural_pressure(self.volumes_l, muscle, 0.0)
    }

    /// Current shared pressure with a separately held liquid displacement.
    pub fn pleural_airway_reference_with_occupancy(
        &self,
        muscle: HeldAirwayPressure,
        occupancy: HeldLiquidOccupancy,
    ) -> Result<HeldAirwayPressure, ChestWallError> {
        let muscle = validate_drive(muscle)?;
        self.pleural_pressure(self.volumes_l, muscle, occupancy.displacement_l())
    }

    fn pleural_pressure(
        &self,
        volumes: [f64; 2],
        muscle_cmh2o: f64,
        displacement_l: f64,
    ) -> Result<HeldAirwayPressure, ChestWallError> {
        let occupied = cavity_volume(volumes, displacement_l);
        let shared = muscle_cmh2o + occupied / self.wall_compliance;
        HeldAirwayPressure::from_cmh2o(shared).map_err(|_| ChestWallError::NumericRange)
    }

    /// Solve the coupled implicit step, publishing nothing on failure.
    pub fn advance(
        &mut self,
        step: StepMs,
        airway: HeldAirwayPressure,
        muscle: HeldAirwayPressure,
    ) -> Result<ChestWallStep, ChestWallError> {
        self.advance_held(step, airway, muscle, 0.0)
    }

    /// Solve the same coupled step with an explicitly held liquid occupancy.
    ///
    /// The displacement is held throughout the step and is added to the
    /// signed air excursions before dividing by the wall compliance.
    pub fn advance_with_occupancy(
        &mut self,
        step: StepMs,
        airway: HeldAirwayPressure,
        muscle: HeldAirwayPressure,
        occupancy: HeldLiquidOccupancy,
    ) -> Result<ChestWallStep, ChestWallError> {
        self.advance_held(step, airway, muscle, occupancy.displacement_l())
    }

    fn advance_held(
        &mut self,
        step: StepMs,
        airway: HeldAirwayPressure,
        muscle: HeldAirwayPressure,
        displacement_l: f64,
    ) -> Result<ChestWallStep, ChestWallError> {
        let elapsed = self
            .elapsed
            .checked_advance(step)
            .ok_or(ChestWallError::ClockOverflow)?;
        let airway = validate_drive(airway)?;
        let muscle = validate_drive(muscle)?;
        let pleural_start = self
            .pleural_pressure(self.volumes_l, muscle, displacement_l)?
            .get();
        let dt = step.as_millis() as f64 / 1000.0;

        // For each region, let alpha = (1 + dt / (Ri Ci))^-1 and
        // beta = Ci (1 - alpha). The implicit system is
        // Vi' = alpha_i Vi + beta_i (P_air - P_muscle - (sum(V')+V_liquid)/Cwall).
        // Eliminating sum(V') gives the common relative drive below
        // without a determinant or a cancellation between two large diagonals.
        let mut retained = [0.0; 2];
        let mut beta = [0.0; 2];
        for i in 0..2 {
            let ratio = dt / (self.resistance[i] * self.compliance[i]);
            let divisor = 1.0 + ratio;
            retained[i] = self.volumes_l[i] / divisor;
            beta[i] = self.compliance[i] * (ratio / divisor);
        }
        let denominator = self.wall_compliance + beta[0] + beta[1];
        let common = self
            .wall_compliance
            .mul_add(airway - muscle, -cavity_volume(retained, displacement_l))
            / denominator;
        let volumes_l = core::array::from_fn(|i| beta[i].mul_add(common, retained[i]));
        for (region, volume) in volumes_l.into_iter().enumerate() {
            if !valid_excursion(volume) {
                return Err(ChestWallError::Excursion { region });
            }
        }
        let pleural_end = self
            .pleural_pressure(volumes_l, muscle, displacement_l)?
            .get();
        self.volumes_l = volumes_l;
        self.elapsed = elapsed;
        Ok(ChestWallStep {
            elapsed_ms: elapsed.as_millis(),
            volumes_l,
            pleural_start_cmh2o: pleural_start,
            pleural_end_cmh2o: pleural_end,
        })
    }
}

fn cavity_volume(air_l: [f64; 2], displacement_l: f64) -> f64 {
    let dry = air_l[0] + air_l[1];
    // Do not change the existing arithmetic or signed-zero encoding
    // when the optional occupancy contributes exactly zero.
    if displacement_l == 0.0 {
        dry
    } else {
        dry + displacement_l
    }
}

fn valid_excursion(volume: f64) -> bool {
    volume.is_finite() && volume.abs() <= MAX_CHEST_WALL_EXCURSION_L
}

fn validate_drive(input: HeldAirwayPressure) -> Result<f64, ChestWallError> {
    let value = input.get();
    if value.abs() > MAX_CHEST_WALL_DRIVE_CMH2O {
        return Err(ChestWallError::DriveRange);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(cmh2o: f64) -> HeldAirwayPressure {
        HeldAirwayPressure::from_cmh2o(cmh2o).unwrap()
    }

    fn step(ms: u64) -> StepMs {
        StepMs::from_millis(ms).unwrap()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 2e-14, "{a} vs {b}");
    }

    #[test]
    fn symmetric_backward_euler_matches_independent_scalar_recurrence() {
        let mut mechanics = ChestWallMechanics::new([1.0; 2], [2.0; 2], 2.0, [0.0; 2]).unwrap();
        let mut previous = 0.0;
        for second in 1..=4 {
            let frame = mechanics
                .advance(step(1000), input(6.0), input(1.0))
                .unwrap();
            let expected = (previous + 5.0) / 2.5;
            assert_eq!(frame.elapsed_ms, second * 1000);
            near(frame.volumes_l[0], expected);
            near(frame.volumes_l[1], expected);
            near(frame.pleural_start_cmh2o, 1.0 + previous);
            near(frame.pleural_end_cmh2o, 1.0 + expected);
            near(
                mechanics
                    .pleural_airway_reference(input(1.0))
                    .unwrap()
                    .get(),
                1.0 + expected,
            );
            previous = expected;
        }
    }

    #[test]
    fn a_changed_second_region_drives_the_first_via_the_shared_wall() {
        let mut with = ChestWallMechanics::new([1.0; 2], [1.0; 2], 1.0, [0.0, 1.0]).unwrap();
        let mut without = ChestWallMechanics::new([1.0; 2], [1.0; 2], 1.0, [0.0, 0.0]).unwrap();
        let row = with.advance(step(1000), input(0.0), input(0.0)).unwrap();
        let idle = without.advance(step(1000), input(0.0), input(0.0)).unwrap();
        assert_eq!(idle.volumes_l, [0.0, 0.0]);
        // The implicit equations reduce to 3A + B = 0, A + 3B = 1.
        near(row.volumes_l[0], -0.125);
        near(row.volumes_l[1], 0.375);
        near(row.pleural_end_cmh2o, 0.25);
    }

    #[test]
    fn bad_parameters_drive_and_late_excursion_leave_the_state_unmodified() {
        type Error = ChestWallError;
        assert_eq!(
            ChestWallMechanics::new([1.0, f64::NAN], [1.0; 2], 1.0, [0.0; 2]),
            Err(Error::Resistance { region: 1 })
        );
        assert_eq!(
            ChestWallMechanics::new([1.0; 2], [1.0, 0.0], 1.0, [0.0; 2]),
            Err(Error::Compliance { region: 1 })
        );
        assert_eq!(
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 0.0, [0.0; 2]),
            Err(Error::WallCompliance)
        );
        let mut m = ChestWallMechanics::new([1e-12; 2], [1e12; 2], 1e12, [0.0; 2]).unwrap();
        let before = m;
        assert_eq!(
            m.advance(step(1000), input(f64::MAX), input(0.0)),
            Err(Error::DriveRange)
        );
        assert_eq!(
            m.advance(step(1000), input(1e12), input(0.0)),
            Err(Error::Excursion { region: 0 })
        );
        assert_eq!(m, before);
        m.advance(step(u64::MAX), input(0.0), input(0.0)).unwrap();
        let before = m;
        assert_eq!(
            m.advance(step(1), input(0.0), input(0.0)),
            Err(Error::ClockOverflow)
        );
        assert_eq!(m, before);
    }

    #[test]
    fn held_liquid_displacement_is_signed_and_changes_both_regions() {
        for (actual, reference, sign) in [(3000.0, 1000.0, 1.0), (1000.0, 3000.0, -1.0)] {
            let liquid = HeldLiquidOccupancy::new(actual, reference).unwrap();
            assert_eq!(liquid.displacement_l(), sign * 2.0);
            let mut wall = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
            near(
                wall.pleural_airway_reference_with_occupancy(input(0.0), liquid)
                    .unwrap()
                    .get(),
                sign,
            );
            let row = wall
                .advance_with_occupancy(step(1000), input(0.0), input(0.0), liquid)
                .unwrap();
            // The identical regions obey V' = (-delta_liquid / Cwall) / (1 + 1/C + 2/Cwall).
            near(row.volumes_l[0], -sign / 3.0);
            near(row.volumes_l[1], -sign / 3.0);
            near(row.pleural_start_cmh2o, sign);
            near(row.pleural_end_cmh2o, sign * 2.0 / 3.0);
        }
    }

    #[test]
    fn zero_liquid_displacement_follows_the_original_path_exactly() {
        let mut dry = ChestWallMechanics::new([1.0, 2.0], [1.0, 2.0], 1.0, [-0.0; 2]).unwrap();
        let mut occupied = dry;
        let zero = HeldLiquidOccupancy::new(4.0, 4.0).unwrap();
        for (dt, airway, muscle) in [(333, -0.0, -0.0), (500, 2.0, 2.0), (42, -1.0, 0.0)] {
            let plain_ref = dry.pleural_airway_reference(input(muscle)).unwrap();
            let held_ref = occupied
                .pleural_airway_reference_with_occupancy(input(muscle), zero)
                .unwrap();
            assert_eq!(plain_ref.get().to_bits(), held_ref.get().to_bits());
            let plain = dry.advance(step(dt), input(airway), input(muscle)).unwrap();
            let held = occupied
                .advance_with_occupancy(step(dt), input(airway), input(muscle), zero)
                .unwrap();
            assert_eq!(plain, held);
            assert_eq!(
                plain.volumes_l.map(f64::to_bits),
                held.volumes_l.map(f64::to_bits)
            );
            assert_eq!(
                plain.pleural_end_cmh2o.to_bits(),
                held.pleural_end_cmh2o.to_bits()
            );
        }
        assert_eq!(dry, occupied);
    }

    #[test]
    fn occupancy_inputs_are_bounded_and_late_failure_has_no_state_effect() {
        for value in [
            f64::NAN,
            f64::INFINITY,
            -1.0,
            MAX_HELD_LIQUID_OCCUPANCY_ML + 1.0,
        ] {
            assert_eq!(
                HeldLiquidOccupancy::new(value, 0.0),
                Err(ChestWallError::LiquidOccupancy)
            );
            assert_eq!(
                HeldLiquidOccupancy::new(0.0, value),
                Err(ChestWallError::LiquidOccupancy)
            );
        }
        let liquid = HeldLiquidOccupancy::new(MAX_HELD_LIQUID_OCCUPANCY_ML, 0.0).unwrap();
        let mut wall = ChestWallMechanics::new([1e-12; 2], [1e12; 2], 1e12, [0.0; 2]).unwrap();
        let before = wall;
        assert_eq!(
            wall.advance_with_occupancy(step(1000), input(1e12), input(0.0), liquid),
            Err(ChestWallError::Excursion { region: 0 })
        );
        assert_eq!(wall, before);
    }

    #[test]
    fn exact_checkpoint_words_restore_and_continue_with_held_occupancy() {
        let mut original =
            ChestWallMechanics::new([1.0, 2.0], [3.0, 4.0], 5.0, [-0.0, -0.75]).unwrap();
        let initial_words = original.checkpoint_values();
        assert_eq!(
            initial_words.map(f64::to_bits),
            [1.0_f64, 2.0, 3.0, 4.0, 5.0, -0.0, -0.75].map(f64::to_bits)
        );
        let cold =
            ChestWallMechanics::from_checkpoint_values(ElapsedMs::ZERO, initial_words).unwrap();
        assert_eq!(
            cold.checkpoint_values().map(f64::to_bits),
            initial_words.map(f64::to_bits)
        );

        let occupancy = HeldLiquidOccupancy::new(700.0, 500.0).unwrap();
        original
            .advance_with_occupancy(step(125), input(0.75), input(0.5), occupancy)
            .unwrap();
        let mut restored = ChestWallMechanics::from_checkpoint_values(
            ElapsedMs::from_millis(125),
            original.checkpoint_values(),
        )
        .unwrap();
        assert_eq!(restored.elapsed_ms(), 125);
        for (dt, air, external, actual, reference) in [
            (25, -0.0, 0.125, 600.0, 400.0),
            (600, -0.5, 0.0, 400.0, 750.0),
        ] {
            let held = HeldLiquidOccupancy::new(actual, reference).unwrap();
            let first = original
                .advance_with_occupancy(step(dt), input(air), input(external), held)
                .unwrap();
            let second = restored
                .advance_with_occupancy(step(dt), input(air), input(external), held)
                .unwrap();
            assert_eq!(first, second);
            assert_eq!(
                first.volumes_l.map(f64::to_bits),
                second.volumes_l.map(f64::to_bits)
            );
            assert_eq!(
                restored.checkpoint_values().map(f64::to_bits),
                original.checkpoint_values().map(f64::to_bits)
            );
        }
    }

    #[test]
    fn checkpoint_revalidates_inputs_and_preserves_checked_frontier() {
        let initial = [1.0, 2.0, 3.0, 4.0, 5.0, -0.0, -0.75];
        for (index, replacement, expected) in [
            (0, f64::NAN, ChestWallError::Resistance { region: 0 }),
            (3, 0.0, ChestWallError::Compliance { region: 1 }),
            (4, f64::INFINITY, ChestWallError::WallCompliance),
            (6, -f64::MAX, ChestWallError::Excursion { region: 1 }),
        ] {
            let mut values = initial;
            values[index] = replacement;
            assert_eq!(
                ChestWallMechanics::from_checkpoint_values(ElapsedMs::ZERO, values),
                Err(expected)
            );
        }
        let mut restored =
            ChestWallMechanics::from_checkpoint_values(ElapsedMs::from_millis(u64::MAX), initial)
                .unwrap();
        assert_eq!(
            restored.advance(step(1), input(0.0), input(0.0)),
            Err(ChestWallError::ClockOverflow)
        );
        assert_eq!(restored.elapsed_ms(), u64::MAX);
        assert_eq!(
            restored.checkpoint_values().map(f64::to_bits),
            initial.map(f64::to_bits)
        );
    }

    #[test]
    fn reconfigure_preserves_state_words_and_changes_next_response() {
        let mut control = ChestWallMechanics::from_checkpoint_values(
            ElapsedMs::from_millis(725),
            [1.0, 1.0, 1.0, 1.0, 2.0, -0.0, -0.75],
        )
        .unwrap();
        let mut adjusted = control;
        let volumes = adjusted.volume_excursions_l().map(f64::to_bits);
        adjusted.reconfigure([2.0, 3.0], [4.0, 5.0], 4.0).unwrap();
        assert_eq!(adjusted.elapsed_ms(), 725);
        assert_eq!(adjusted.volume_excursions_l().map(f64::to_bits), volumes);
        assert_eq!(
            adjusted.checkpoint_values().map(f64::to_bits),
            [2.0, 3.0, 4.0, 5.0, 4.0, -0.0, -0.75].map(f64::to_bits)
        );
        let changed = adjusted.advance(step(100), input(1.0), input(0.0)).unwrap();
        let unchanged = control.advance(step(100), input(1.0), input(0.0)).unwrap();
        assert_eq!(changed.elapsed_ms, unchanged.elapsed_ms);
        assert_eq!(changed.elapsed_ms, 825);
        near(changed.pleural_start_cmh2o, -0.1875);
        near(unchanged.pleural_start_cmh2o, -0.375);
        assert_ne!(changed.volumes_l, unchanged.volumes_l);
    }

    #[test]
    fn reconfigure_invalid_last_coefficient_rolls_back() {
        let mut mechanics = ChestWallMechanics::from_checkpoint_values(
            ElapsedMs::from_millis(91),
            [1.0, 2.0, 3.0, 4.0, 5.0, -0.0, 0.75],
        )
        .unwrap();
        let before = mechanics.checkpoint_values().map(f64::to_bits);
        assert_eq!(
            mechanics.reconfigure([2.0, 2.0], [3.0, 3.0], f64::NAN),
            Err(ChestWallError::WallCompliance)
        );
        assert_eq!(mechanics.elapsed_ms(), 91);
        assert_eq!(mechanics.checkpoint_values().map(f64::to_bits), before);
    }
}
