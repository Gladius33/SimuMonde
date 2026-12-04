//! A fictional shared compliant boundary over two passive air stores.
//!
//! The boundary pressure is `P_pl = P_muscle + (V0 + V1) / C_wall` and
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

/// Invalid coefficient, observation, or unrepresentable transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChestWallError {
    Resistance { region: usize },
    Compliance { region: usize },
    WallCompliance,
    Excursion { region: usize },
    DriveRange,
    ClockOverflow,
    NumericRange,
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

    /// Current shared pressure referenced to the same gauge as the held input.
    pub fn pleural_airway_reference(
        &self,
        muscle: HeldAirwayPressure,
    ) -> Result<HeldAirwayPressure, ChestWallError> {
        let muscle = validate_drive(muscle)?;
        self.pleural_pressure(self.volumes_l, muscle)
    }

    fn pleural_pressure(
        &self,
        volumes: [f64; 2],
        muscle_cmh2o: f64,
    ) -> Result<HeldAirwayPressure, ChestWallError> {
        let shared = muscle_cmh2o + (volumes[0] + volumes[1]) / self.wall_compliance;
        HeldAirwayPressure::from_cmh2o(shared).map_err(|_| ChestWallError::NumericRange)
    }

    /// Solve the coupled implicit step, publishing nothing on failure.
    pub fn advance(
        &mut self,
        step: StepMs,
        airway: HeldAirwayPressure,
        muscle: HeldAirwayPressure,
    ) -> Result<ChestWallStep, ChestWallError> {
        let elapsed = self
            .elapsed
            .checked_advance(step)
            .ok_or(ChestWallError::ClockOverflow)?;
        let airway = validate_drive(airway)?;
        let muscle = validate_drive(muscle)?;
        let pleural_start = self.pleural_pressure(self.volumes_l, muscle)?.get();
        let dt = step.as_millis() as f64 / 1000.0;

        // For each region, let alpha = (1 + dt / (Ri Ci))^-1 and
        // beta = Ci (1 - alpha). The implicit system is
        // Vi' = alpha_i Vi + beta_i (P_air - P_muscle - sum(V')/Cwall).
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
            .mul_add(airway - muscle, -(retained[0] + retained[1]))
            / denominator;
        let volumes_l = core::array::from_fn(|i| beta[i].mul_add(common, retained[i]));
        for (region, volume) in volumes_l.into_iter().enumerate() {
            if !valid_excursion(volume) {
                return Err(ChestWallError::Excursion { region });
            }
        }
        let pleural_end = self.pleural_pressure(volumes_l, muscle)?.get();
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
}
