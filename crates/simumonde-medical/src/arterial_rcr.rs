//! An optional series resistance on the existing fictional RC reservoir.
//!
//! The input is an explicitly held nonnegative flow `Q_in` in mL/s. The
//! old reservoir still integrates exactly the same input; the added series
//! term `Z` (mmHg·s/mL) changes only the inlet-pressure observation:
//! `P_in = P_reservoir + Z * Q_in`, in mmHg on the reservoir's upstream
//! reference. Both endpoint observations use the current interval's flow.
//! At a new interval the reservoir state is continuous but inlet pressure
//! can jump when the held flow changes. This is a fixed-input lumped
//! arithmetic model, not a distributed waveform, calibration, or clinical
//! application. Impedance may be zero; nonfinite results are rejected.
//!
//! Topology context only: [Westerhof, Elzinga and Sipkema (1971)](
//! https://doi.org/10.1152/jappl.1971.31.5.776). No fixture data, model
//! parameters or implementation are taken from the paper.

use crate::{
    arterial_reservoir::{
        ArterialReservoir, ComplianceMlPerMmhg, FlowMlPerS, PressureMmhg, ReservoirError,
        ReservoirState, ReservoirStep, ResistanceMmhgSPerMl, VolumeMl,
    },
    units::{ElapsedMs, StepMs},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArterialRcrError {
    InvalidImpedance,
    Reservoir(ReservoirError),
    InletPressureRange,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArterialRcrStep {
    pub reservoir: ReservoirStep,
    /// Start pressure evaluated at the current interval's held flow.
    pub inlet_begin: PressureMmhg,
    /// End pressure evaluated at the same held flow.
    pub inlet_end: PressureMmhg,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArterialRcr {
    reservoir: ArterialReservoir,
    proximal_impedance_mmhg_s_per_ml: f64,
}

impl ArterialRcr {
    pub fn new(
        reservoir: ArterialReservoir,
        proximal_impedance_mmhg_s_per_ml: f64,
    ) -> Result<Self, ArterialRcrError> {
        if !proximal_impedance_mmhg_s_per_ml.is_finite() || proximal_impedance_mmhg_s_per_ml < 0.0 {
            return Err(ArterialRcrError::InvalidImpedance);
        }
        Ok(Self {
            reservoir,
            proximal_impedance_mmhg_s_per_ml,
        })
    }

    /// The unmodified underlying reservoir and shared simulation frontier.
    pub const fn reservoir_state(&self) -> ReservoirState {
        self.reservoir.state()
    }

    /// Canonical snapshot order: downstream, compliance, resistance, volume, impedance.
    pub(crate) fn checkpoint_values(&self) -> [f64; 5] {
        let (downstream, compliance, resistance) = self.reservoir.checkpoint_configuration();
        [
            downstream.get(),
            compliance.get(),
            resistance.get(),
            self.reservoir.state().excess_volume.get(),
            self.proximal_impedance_mmhg_s_per_ml,
        ]
    }

    pub(crate) fn from_checkpoint_values(
        elapsed: ElapsedMs,
        values: [f64; 5],
    ) -> Result<Self, ArterialRcrError> {
        let [downstream, compliance, resistance, volume, impedance] = values;
        let invalid = ArterialRcrError::Reservoir;
        let reservoir = ArterialReservoir::new(
            PressureMmhg::new(downstream).map_err(invalid)?,
            ComplianceMlPerMmhg::new(compliance).map_err(invalid)?,
            ResistanceMmhgSPerMl::new(resistance).map_err(invalid)?,
            VolumeMl::new(volume).map_err(invalid)?,
        )
        .map_err(invalid)?
        .with_checkpoint_elapsed(elapsed);
        Self::new(reservoir, impedance)
    }

    /// Advance the original reservoir and both inlet observations atomically.
    pub fn advance(
        &mut self,
        step: StepMs,
        inflow: FlowMlPerS,
    ) -> Result<ArterialRcrStep, ArterialRcrError> {
        let inlet = |pressure: PressureMmhg| {
            if self.proximal_impedance_mmhg_s_per_ml == 0.0 || inflow.get() == 0.0 {
                // In the zero series-drop cases, return the original typed
                // observation without additional floating-point operations.
                return Ok(pressure);
            }
            PressureMmhg::new(
                self.proximal_impedance_mmhg_s_per_ml
                    .mul_add(inflow.get(), pressure.get()),
            )
            .map_err(|_| ArterialRcrError::InletPressureRange)
        };

        let inlet_begin = inlet(self.reservoir.state().upstream_pressure)?;
        let mut staged = self.reservoir;
        let reservoir = staged
            .advance(step, inflow)
            .map_err(ArterialRcrError::Reservoir)?;
        let inlet_end = inlet(reservoir.end.upstream_pressure)?;

        self.reservoir = staged;
        Ok(ArterialRcrStep {
            reservoir,
            inlet_begin,
            inlet_end,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::LN_2;

    fn reservoir(
        reference: f64,
        compliance: f64,
        resistance: f64,
        volume: f64,
    ) -> ArterialReservoir {
        ArterialReservoir::new(
            PressureMmhg::new(reference).unwrap(),
            ComplianceMlPerMmhg::new(compliance).unwrap(),
            ResistanceMmhgSPerMl::new(resistance).unwrap(),
            VolumeMl::new(volume).unwrap(),
        )
        .unwrap()
    }

    fn half_life() -> ArterialReservoir {
        reservoir(1.0, 2.0, 1.0 / (2.0 * LN_2), 4.0)
    }

    fn ms(value: u64) -> StepMs {
        StepMs::from_millis(value).unwrap()
    }

    fn flow(amount: f64) -> FlowMlPerS {
        FlowMlPerS::new(amount).unwrap()
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() <= 1e-12, "{actual} != {expected}");
    }

    #[test]
    fn zero_series_element_is_bit_exact_compatibility_with_rc() {
        let mut rc = half_life();
        let mut wrapped = ArterialRcr::new(rc, 0.0).unwrap();
        for (elapsed, inflow) in [(25, 0.0), (1000, 0.75), (800, 4.0)] {
            let beginning = rc.state().upstream_pressure;
            let source = rc.advance(ms(elapsed), flow(inflow)).unwrap();
            let step = wrapped.advance(ms(elapsed), flow(inflow)).unwrap();
            assert_eq!(step.reservoir, source);
            assert_eq!(step.inlet_begin.get().to_bits(), beginning.get().to_bits());
            assert_eq!(
                step.inlet_end.get().to_bits(),
                source.end.upstream_pressure.get().to_bits()
            );
            assert_eq!(wrapped.reservoir_state(), rc.state());
        }
    }

    #[test]
    fn single_held_flow_adds_series_pressure_and_boundary_jump_without_changing_storage() {
        let mut model = ArterialRcr::new(half_life(), 2.0).unwrap();
        let held = 8.0 * LN_2;
        let up = model.advance(ms(1000), flow(held)).unwrap();
        let previous_pressure = up.reservoir.end.upstream_pressure.get();
        close(up.reservoir.end.excess_volume.get(), 6.0);
        close(up.inlet_begin.get(), 3.0 + 2.0 * held);
        close(up.inlet_end.get(), 4.0 + 2.0 * held);
        let down = model.advance(ms(1000), flow(0.0)).unwrap();
        close(down.inlet_begin.get(), previous_pressure);
        close(up.inlet_end.get() - down.inlet_begin.get(), 2.0 * held);
        close(down.reservoir.end.excess_volume.get(), 3.0);
        close(down.inlet_end.get(), 2.5);
        assert_eq!(down.reservoir.end.elapsed.as_millis(), 2000);
    }

    #[test]
    fn invalid_impedance_and_late_pressure_overflow_are_atomic() {
        for bad in [-0.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                ArterialRcr::new(half_life(), bad),
                Err(ArterialRcrError::InvalidImpedance)
            );
        }
        // Numerical stress case using abstract magnitudes, not a fixture
        // parameter recommendation. RC and the first inlet calculation are
        // finite; only the second inlet-pressure result overflows.
        let mut rc = reservoir(1e308, 1e-100, 1e100, 0.0);
        let mut model = ArterialRcr::new(rc, 4e99).unwrap();
        let before = model;
        let held = flow(1e208);
        assert!(
            4e99_f64
                .mul_add(held.get(), rc.state().upstream_pressure.get())
                .is_finite()
        );
        let evolved_rc = rc.advance(ms(1000), held).unwrap();
        assert!(evolved_rc.end.upstream_pressure.get().is_finite());
        assert_eq!(
            model.advance(ms(1000), held),
            Err(ArterialRcrError::InletPressureRange)
        );
        assert_eq!(model, before);
        assert_eq!(
            model
                .advance(ms(1000), flow(0.0))
                .unwrap()
                .reservoir
                .end
                .elapsed
                .as_millis(),
            1000
        );
    }

    #[test]
    fn reservoir_error_remains_distinct_and_rolls_back() {
        let mut model = ArterialRcr::new(half_life(), 0.0).unwrap();
        let before = model;
        assert_eq!(
            model.advance(ms(u64::MAX), flow(f64::MAX)),
            Err(ArterialRcrError::Reservoir(ReservoirError::NumericRange))
        );
        assert_eq!(model, before);
    }
    #[test]
    fn restoring_the_exact_configuration_and_time_matches_future_dynamics() {
        let duration = StepMs::from_millis(321).unwrap();
        let held = FlowMlPerS::new(0.75).unwrap();
        let mut original = ArterialRcr::new(reservoir(1.0, 2.0, 3.0, 8.0), -0.0).unwrap();
        original.advance(duration, held).unwrap();
        let values = original.checkpoint_values();
        let elapsed = original.reservoir_state().elapsed;
        let mut decoded = ArterialRcr::from_checkpoint_values(elapsed, values).unwrap();
        assert_eq!(
            decoded.checkpoint_values().map(f64::to_bits),
            values.map(f64::to_bits)
        );
        assert_eq!(decoded.reservoir_state(), original.reservoir_state());
        assert_eq!(
            decoded.advance(duration, held),
            original.advance(duration, held)
        );
        for i in 0..5 {
            let mut malformed = values;
            malformed[i] = f64::NAN;
            assert!(ArterialRcr::from_checkpoint_values(elapsed, malformed).is_err());
        }
        assert!(
            ArterialRcr::from_checkpoint_values(elapsed, [0.0, f64::MAX, 2.0, 0.0, 0.0]).is_err()
        );
        assert_eq!(
            ArterialRcr::from_checkpoint_values(elapsed, [0.0, 1.0, 1.0, 0.0, -1.0]),
            Err(ArterialRcrError::InvalidImpedance)
        );
    }
}
