//! Passive single-compartment R/C mechanics for a fictional simulation.
//!
//! All pressures are relative to one fixed baseline and measured in cmH₂O.
//! Volume excursion `V` from the baseline is in L; it is not absolute volume.
//! Resistance `R` is in cmH₂O·s/L and compliance `C` in L/cmH₂O. With
//! constant input airway pressure `P_aw` over `dt` simulation seconds,
//! alveolar relative pressure is `P_alv = V/C`. Instantaneous signed flow is
//! `Q = (P_aw - P_alv)/R = dV/dt`; positive is into the compartment.
//! The exact held-input update is
//! `V_next = V + (C * P_aw - V) * (1 - exp(-dt / (R*C)))`.
//! Signed displacement over the interval is `V_next - V`; interval-average
//! flow and final instantaneous flow are distinct observables.
//!
//! This linear analogy omits spontaneous effort, nonlinear tissue, airway
//! collapse, gas exchange, and anatomy. It is not a physiological reference
//! or device model and does not provide diagnostic or treatment guidance.

use crate::units::StepMs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MechanicsError {
    Resistance,
    Compliance,
    TimeConstant,
    InitialVolume,
    AirwayPressure,
    NonFiniteTransition,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassiveRc {
    resistance: f64,
    compliance: f64,
    time_constant: f64,
}

impl PassiveRc {
    pub fn new(
        resistance_cmh2o_s_per_l: f64,
        compliance_l_per_cmh2o: f64,
    ) -> Result<Self, MechanicsError> {
        if !resistance_cmh2o_s_per_l.is_finite() || resistance_cmh2o_s_per_l <= 0.0 {
            return Err(MechanicsError::Resistance);
        }
        if !compliance_l_per_cmh2o.is_finite() || compliance_l_per_cmh2o <= 0.0 {
            return Err(MechanicsError::Compliance);
        }
        let time_constant = resistance_cmh2o_s_per_l * compliance_l_per_cmh2o;
        if !time_constant.is_finite() || time_constant <= 0.0 {
            return Err(MechanicsError::TimeConstant);
        }
        Ok(Self {
            resistance: resistance_cmh2o_s_per_l,
            compliance: compliance_l_per_cmh2o,
            time_constant,
        })
    }

    pub const fn time_constant_seconds(self) -> f64 {
        self.time_constant
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldAirwayPressure(f64);

impl HeldAirwayPressure {
    /// Relative airway pressure in cmH₂O.
    pub const fn get(self) -> f64 {
        self.0
    }

    pub fn from_cmh2o(relative: f64) -> Result<Self, MechanicsError> {
        relative
            .is_finite()
            .then_some(Self(relative))
            .ok_or(MechanicsError::AirwayPressure)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassiveCompartment {
    parameters: PassiveRc,
    volume_l: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassiveStep {
    pub volume_excursion_l: f64,
    pub alveolar_pressure_cmh2o: f64,
    pub displacement_l: f64,
    pub average_flow_l_per_s: f64,
    pub final_flow_l_per_s: f64,
}

impl PassiveCompartment {
    pub fn new(parameters: PassiveRc, volume_excursion_l: f64) -> Result<Self, MechanicsError> {
        if !volume_excursion_l.is_finite()
            || !(volume_excursion_l / parameters.compliance).is_finite()
        {
            return Err(MechanicsError::InitialVolume);
        }
        Ok(Self {
            parameters,
            volume_l: volume_excursion_l,
        })
    }

    pub const fn volume_excursion_l(self) -> f64 {
        self.volume_l
    }

    pub(crate) const fn checkpoint_configuration(self) -> (f64, f64) {
        (self.parameters.resistance, self.parameters.compliance)
    }

    pub fn alveolar_pressure_cmh2o(self) -> f64 {
        self.volume_l / self.parameters.compliance
    }

    /// Hold the provided relative pressure for one exact positive time step.
    /// Reject unrepresentable dynamics before publishing any change.
    pub fn step(
        &mut self,
        elapsed: StepMs,
        airway: HeldAirwayPressure,
    ) -> Result<PassiveStep, MechanicsError> {
        let p = self.parameters;
        let seconds = (elapsed.as_millis() as f64) / 1000.0;
        let target = p.compliance * airway.0;
        let difference = target - self.volume_l;
        let initial_flow = (airway.0 - self.alveolar_pressure_cmh2o()) / p.resistance;
        if !target.is_finite() || !difference.is_finite() || !initial_flow.is_finite() {
            return Err(MechanicsError::NonFiniteTransition);
        }

        // Tiny steps retain precision through exp_m1; a negative infinite
        // exponent simply means the finite equilibrium is reached to rounding.
        let fraction = -(-seconds / p.time_constant).exp_m1();
        let next = if fraction == 1.0 {
            target
        } else {
            difference
                .mul_add(fraction, self.volume_l)
                .clamp(self.volume_l.min(target), self.volume_l.max(target))
        };
        let pressure = next / p.compliance;
        let displacement = next - self.volume_l;
        let average = displacement / seconds;
        let final_flow = (airway.0 - pressure) / p.resistance;
        if ![next, pressure, displacement, average, final_flow]
            .into_iter()
            .all(f64::is_finite)
        {
            return Err(MechanicsError::NonFiniteTransition);
        }
        self.volume_l = next;
        Ok(PassiveStep {
            volume_excursion_l: next,
            alveolar_pressure_cmh2o: pressure,
            displacement_l: displacement,
            average_flow_l_per_s: average,
            final_flow_l_per_s: final_flow,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> StepMs {
        StepMs::from_millis(value).unwrap()
    }

    fn airway(value: f64) -> HeldAirwayPressure {
        HeldAirwayPressure::from_cmh2o(value).unwrap()
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() <= 1e-12, "{actual} != {expected}");
    }

    #[test]
    fn held_equilibrium_has_zero_displacement_and_flow() {
        let rc = PassiveRc::new(7.0, 3.0).unwrap();
        let mut compartment = PassiveCompartment::new(rc, 12.0).unwrap();
        let report = compartment.step(ms(1173), airway(4.0)).unwrap();
        assert_eq!(report.volume_excursion_l, 12.0);
        assert_eq!(compartment.volume_excursion_l(), report.volume_excursion_l);
        assert_eq!(report.alveolar_pressure_cmh2o, 4.0);
        assert_eq!(report.displacement_l, 0.0);
        assert_eq!(report.average_flow_l_per_s, 0.0);
        assert_eq!(report.final_flow_l_per_s, 0.0);
    }

    #[test]
    fn synthetic_half_life_proves_magnitudes_and_both_flow_signs() {
        // Mathematical coefficients chosen so the held solution halves its
        // distance to equilibrium each 1,000 ms; not organism parameters.
        let rc = PassiveRc::new(1.0 / (2.0 * core::f64::consts::LN_2), 2.0).unwrap();
        close(rc.time_constant_seconds(), 1.0 / core::f64::consts::LN_2);
        let mut compartment = PassiveCompartment::new(rc, 0.0).unwrap();
        let up = compartment.step(ms(1000), airway(10.0)).unwrap();
        close(up.volume_excursion_l, 10.0);
        close(up.alveolar_pressure_cmh2o, 5.0);
        close(up.displacement_l, 10.0);
        close(up.average_flow_l_per_s, 10.0);
        close(up.final_flow_l_per_s, 10.0 * core::f64::consts::LN_2);

        let down = compartment.step(ms(1000), airway(0.0)).unwrap();
        close(down.volume_excursion_l, 5.0);
        close(down.alveolar_pressure_cmh2o, 2.5);
        close(down.displacement_l, -5.0);
        close(down.average_flow_l_per_s, -5.0);
        close(down.final_flow_l_per_s, -5.0 * core::f64::consts::LN_2);
    }

    #[test]
    fn fixed_input_is_partition_invariant_and_bounds_volume() {
        let rc = PassiveRc::new(3.0, 2.0).unwrap();
        let mut one = PassiveCompartment::new(rc, 6.0).unwrap();
        let mut split = one;
        let direct = one.step(ms(3456), airway(-3.0)).unwrap();
        let a = split.step(ms(1000), airway(-3.0)).unwrap();
        let b = split.step(ms(2456), airway(-3.0)).unwrap();
        close(direct.volume_excursion_l, b.volume_excursion_l);
        close(direct.final_flow_l_per_s, b.final_flow_l_per_s);
        close(direct.displacement_l, a.displacement_l + b.displacement_l);
        close(
            one.step(ms(u64::MAX), airway(-3.0))
                .unwrap()
                .volume_excursion_l,
            -6.0,
        );
    }

    #[test]
    fn invalid_numbers_and_overflow_leave_state_unchanged() {
        for invalid in [f64::NAN, f64::NEG_INFINITY, f64::INFINITY] {
            assert_eq!(
                PassiveRc::new(invalid, 2.0),
                Err(MechanicsError::Resistance)
            );
            assert_eq!(
                PassiveRc::new(2.0, invalid),
                Err(MechanicsError::Compliance)
            );
            assert_eq!(
                HeldAirwayPressure::from_cmh2o(invalid),
                Err(MechanicsError::AirwayPressure)
            );
        }
        assert_eq!(PassiveRc::new(0.0, 2.0), Err(MechanicsError::Resistance));
        assert_eq!(PassiveRc::new(2.0, -1.0), Err(MechanicsError::Compliance));
        assert_eq!(
            PassiveRc::new(f64::MAX, 2.0),
            Err(MechanicsError::TimeConstant)
        );
        assert_eq!(
            PassiveRc::new(f64::MIN_POSITIVE, f64::MIN_POSITIVE),
            Err(MechanicsError::TimeConstant)
        );
        let rc = PassiveRc::new(7.0, 2.0).unwrap();
        assert_eq!(
            PassiveCompartment::new(rc, f64::NAN),
            Err(MechanicsError::InitialVolume)
        );
        let mut active = PassiveCompartment::new(rc, 12.0).unwrap();
        let before = active;
        assert_eq!(
            active.step(ms(150), airway(f64::MAX)),
            Err(MechanicsError::NonFiniteTransition)
        );
        assert_eq!(active, before);
    }
}
