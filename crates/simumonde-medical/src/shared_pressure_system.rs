//! Two passive systems share one externally imposed gauge boundary. The
//! surrounding pressure changes both the air column's driving difference
//! and the pressure across the liquid chamber wall; there is no invented
//! gain from volume to flow. The common boundary is not inferred from
//! respiration. This is a reduced mechanical demonstrator, not a model
//! of the circulation or an estimate of pressure in a person.
//!
//! Mechanical context: [Albanese et al. (2016)](
//! https://pubmed.ncbi.nlm.nih.gov/26683899/), which uses extravascular
//! pressure as a reference for intrathoracic compartments. No clinical
//! parameters, validation conclusions or source code are borrowed.

use crate::{
    parallel_respiration::{
        ParallelRespiration, ParallelRespirationError, ParallelRespirationStep,
    },
    pressure_driven_liquid::{
        LiquidGaugeBoundaries, LiquidGaugeStep, PressureDrivenLiquid, PressureDrivenLiquidError,
    },
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    units::StepMs,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldSharedPressure {
    pub external: GaugePressurePa,
    pub airway: GaugePressurePa,
    pub liquid_source: GaugePressurePa,
    pub liquid_sink: GaugePressurePa,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SharedPressureStep {
    pub airway_minus_external_cmh2o: f64,
    pub respiratory: ParallelRespirationStep,
    pub liquid: LiquidGaugeStep,
    /// Signed residual (entered − exited) − change of storage, in mL.
    pub liquid_balance_error_ml: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedPressureError {
    ClockMismatch,
    LiquidBalance,
    Gauge(GaugeError),
    Respiratory(ParallelRespirationError),
    Liquid(PressureDrivenLiquidError),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SharedPressureSystem {
    respiratory: ParallelRespiration,
    liquid: PressureDrivenLiquid,
}

impl SharedPressureSystem {
    pub fn new(
        respiratory: ParallelRespiration,
        liquid: PressureDrivenLiquid,
    ) -> Result<Self, SharedPressureError> {
        if respiratory.elapsed_ms() != liquid.elapsed_ms() {
            return Err(SharedPressureError::ClockMismatch);
        }
        Ok(Self {
            respiratory,
            liquid,
        })
    }

    pub const fn elapsed_ms(&self) -> u64 {
        self.respiratory.elapsed_ms()
    }

    /// The common pressure is part of the held input, not a feedback
    /// signal. On any failure both states and the shared clock are unchanged.
    pub fn advance(
        &mut self,
        duration: StepMs,
        held: HeldSharedPressure,
    ) -> Result<SharedPressureStep, SharedPressureError> {
        let pressure = held
            .airway
            .airway_relative_to(held.external)
            .map_err(SharedPressureError::Gauge)?;
        let mut staged = *self;
        let respiratory = staged
            .respiratory
            .advance(duration, pressure)
            .map_err(SharedPressureError::Respiratory)?;
        let liquid = staged
            .liquid
            .advance(
                duration,
                LiquidGaugeBoundaries {
                    external: held.external,
                    source: held.liquid_source,
                    sink: held.liquid_sink,
                },
            )
            .map_err(SharedPressureError::Liquid)?;
        if respiratory.elapsed_ms != liquid.elapsed_ms {
            return Err(SharedPressureError::ClockMismatch);
        }
        let liquid_balance_error_ml = checked_liquid_balance(self.liquid.volume_ml(), liquid)?;
        *self = staged;
        Ok(SharedPressureStep {
            airway_minus_external_cmh2o: pressure.get(),
            respiratory,
            liquid,
            liquid_balance_error_ml,
        })
    }
}

fn checked_liquid_balance(
    initial: f64,
    liquid: LiquidGaugeStep,
) -> Result<f64, SharedPressureError> {
    let residual = (liquid.entered_ml - liquid.exited_ml) - (liquid.volume_ml - initial);
    let scale = initial
        .max(liquid.volume_ml)
        .max(liquid.entered_ml.abs())
        .max(liquid.exited_ml.abs());
    // Bound roundoff by a relative scale of the actual quantities, not any
    // fixed mL accuracy or an assertion about a physical apparatus.
    let budget = 128.0 * f64::EPSILON * scale + 128.0 * f64::from_bits(1);
    if !residual.is_finite() || residual.abs() > budget {
        return Err(SharedPressureError::LiquidBalance);
    }
    Ok(residual)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SharedPressureFixtureError {
    Duration,
    Gauge(GaugeError),
    Mechanics(crate::respiratory_mechanics::MechanicsError),
    Liquid(PressureDrivenLiquidError),
    System(SharedPressureError),
}

/// Start with the fictional passive parameters shipped with the CLI.
pub fn demo_shared_pressure_state() -> Result<SharedPressureSystem, SharedPressureFixtureError> {
    use crate::respiratory_mechanics::{PassiveCompartment, PassiveRc};
    use SharedPressureFixtureError as Error;
    use std::f64::consts::LN_2;

    let region = PassiveCompartment::new(
        PassiveRc::new(1.0 / LN_2, 1.0).map_err(Error::Mechanics)?,
        0.0,
    )
    .map_err(Error::Mechanics)?;
    let liquid =
        PressureDrivenLiquid::new(1.0, LN_2 / 2.0, LN_2 / 2.0, 300.0).map_err(Error::Liquid)?;
    SharedPressureSystem::new(ParallelRespiration::new([region; 2]), liquid).map_err(Error::System)
}

/// Two branches have the same air/source/sink fixture. Only the imposed
/// shared pressure differs. These are engineering proof values, not a
/// parameterization or device setting.
pub fn run_shared_pressure_fixture() -> Result<String, SharedPressureFixtureError> {
    use SharedPressureFixtureError as Error;
    use std::fmt::Write as _;

    let start = demo_shared_pressure_state()?;
    let phase = HeldSharedPressure {
        external: GaugePressurePa::from_pa(0.0).map_err(Error::Gauge)?,
        airway: GaugePressurePa::from_cmh2o(4.0).map_err(Error::Gauge)?,
        liquid_source: GaugePressurePa::from_pa(400.0).map_err(Error::Gauge)?,
        liquid_sink: GaugePressurePa::from_pa(200.0).map_err(Error::Gauge)?,
    };
    let duration = StepMs::from_millis(1000).ok_or(Error::Duration)?;
    let mut report = String::from(concat!(
        "schema=1\nmodel=shared-pressure-fixture\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "branch\telapsed_ms\texternal_pa\tdrive_cmh2o\tregion_0_l\tregion_1_l\tliquid_ml\tliquid_pressure_pa\n"
    ));
    for (branch, external) in [
        ("reference", phase.external),
        (
            "loaded",
            GaugePressurePa::from_cmh2o(1.0).map_err(Error::Gauge)?,
        ),
    ] {
        let mut branch_model = start;
        let row = branch_model
            .advance(duration, HeldSharedPressure { external, ..phase })
            .map_err(Error::System)?;
        writeln!(
            report,
            "{branch}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.liquid.elapsed_ms,
            external.pascals(),
            row.airway_minus_external_cmh2o,
            row.respiratory.regions[0].volume_excursion_l,
            row.respiratory.regions[1].volume_excursion_l,
            row.liquid.volume_ml,
            row.liquid.chamber.pascals(),
        )
        .expect("writing to a String is infallible");
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::respiratory_mechanics::{PassiveCompartment, PassiveRc};
    use std::f64::consts::LN_2;

    fn start() -> SharedPressureSystem {
        let region =
            PassiveCompartment::new(PassiveRc::new(1.0 / LN_2, 1.0).unwrap(), 0.0).unwrap();
        SharedPressureSystem::new(
            ParallelRespiration::new([region; 2]),
            PressureDrivenLiquid::new(1.0, LN_2 / 2.0, LN_2 / 2.0, 300.0).unwrap(),
        )
        .unwrap()
    }

    fn input(external_pa: f64, shift_pa: f64) -> HeldSharedPressure {
        let val = |value| GaugePressurePa::from_pa(value + shift_pa).unwrap();
        HeldSharedPressure {
            external: val(external_pa),
            airway: val(4.0 * 98.0665),
            liquid_source: val(400.0),
            liquid_sink: val(200.0),
        }
    }

    fn close(got: f64, want: f64) {
        assert!((got - want).abs() <= 1e-12, "{got} vs {want}");
    }

    #[test]
    fn one_imposed_boundary_moves_both_models_without_a_conversion_gain() {
        let mut reference = start();
        let mut exposed = reference;
        let mut shifted = reference;
        let d = StepMs::from_millis(1000).unwrap();
        let plain = reference.advance(d, input(0.0, 0.0)).unwrap();
        let changed = exposed.advance(d, input(98.0665, 0.0)).unwrap();
        let datum_shifted = shifted.advance(d, input(98.0665, 1024.0)).unwrap();
        assert_eq!(changed.liquid.elapsed_ms, 1000);
        close(plain.respiratory.regions[0].volume_excursion_l, 2.0);
        close(changed.respiratory.regions[0].volume_excursion_l, 1.5);
        close(plain.liquid.volume_ml, 300.0);
        close(plain.liquid_balance_error_ml, 0.0);
        close(changed.liquid_balance_error_ml, 0.0);
        let mut bad = changed.liquid;
        bad.exited_ml += 0.125;
        assert_eq!(
            checked_liquid_balance(300.0, bad),
            Err(SharedPressureError::LiquidBalance)
        );
        close(changed.liquid.volume_ml, 300.0 - 98.0665 / 2.0);
        close(changed.liquid.volume_ml, datum_shifted.liquid.volume_ml);
        close(
            datum_shifted.liquid.chamber.pascals() - changed.liquid.chamber.pascals(),
            1024.0,
        );
        close(
            changed.airway_minus_external_cmh2o,
            datum_shifted.airway_minus_external_cmh2o,
        );
    }

    #[test]
    fn unsupported_liquid_equilibrium_rolls_back_the_already_computed_air_phase() {
        let mut candidate = start();
        let before = candidate;
        let d = StepMs::from_millis(1000).unwrap();
        assert!(matches!(
            candidate.advance(d, input(500.0, 0.0)),
            Err(SharedPressureError::Liquid(_))
        ));
        assert_eq!(candidate, before);
    }
}
