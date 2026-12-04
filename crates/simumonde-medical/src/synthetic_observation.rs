//! Read-only outputs of the fictional passive mechanics demonstration.
//!
//! The observation boundary exposes only explicitly selected mechanical
//! outputs from an already committed step. It does not expose held inputs,
//! hidden exchange inventories, or infer values for missing capabilities.
//! Units describe software quantities here, not measurements from a sensor
//! or information for diagnostic or clinical use.

use crate::{coupled_passive::CoupledPassiveStep, units::ElapsedMs};

/// A stable selectable synthetic output.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObservationChannel {
    AirAlveolarPressureCmh2o,
    FluidRelativePressureMmhg,
    AirStepAverageFlowLPerS,
    FluidOutletFlowMlPerS,
    /// Reserved known capability: there is no saturation output in this model.
    OxygenSaturation,
}

impl ObservationChannel {
    /// Stable, case-sensitive channel identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AirAlveolarPressureCmh2o => "air-alveolar-pressure",
            Self::FluidRelativePressureMmhg => "fluid-relative-pressure",
            Self::AirStepAverageFlowLPerS => "air-step-average-flow",
            Self::FluidOutletFlowMlPerS => "fluid-outlet-flow",
            Self::OxygenSaturation => "oxygen-saturation",
        }
    }

    /// Parse only a known exact identifier, including known unavailable ones.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "air-alveolar-pressure" => Some(Self::AirAlveolarPressureCmh2o),
            "fluid-relative-pressure" => Some(Self::FluidRelativePressureMmhg),
            "air-step-average-flow" => Some(Self::AirStepAverageFlowLPerS),
            "fluid-outlet-flow" => Some(Self::FluidOutletFlowMlPerS),
            "oxygen-saturation" => Some(Self::OxygenSaturation),
            _ => None,
        }
    }

    /// Explicit unit associated with the selection.
    #[must_use]
    pub const fn unit(self) -> ObservationUnit {
        match self {
            Self::AirAlveolarPressureCmh2o => ObservationUnit::Cmh2o,
            Self::FluidRelativePressureMmhg => ObservationUnit::Mmhg,
            Self::AirStepAverageFlowLPerS => ObservationUnit::LPerS,
            Self::FluidOutletFlowMlPerS => ObservationUnit::MlPerS,
            Self::OxygenSaturation => ObservationUnit::Percent,
        }
    }
}

/// Units of the public output boundary, not interchangeable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObservationUnit {
    Cmh2o,
    Mmhg,
    LPerS,
    MlPerS,
    Percent,
}

impl ObservationUnit {
    /// Stable concise unit label for machine-readable output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cmh2o => "cmH2O",
            Self::Mmhg => "mmHg",
            Self::LPerS => "L/s",
            Self::MlPerS => "mL/s",
            Self::Percent => "%",
        }
    }
}

/// Availability distinguishes an actual zero from a missing output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Availability {
    Available(f64),
    Unavailable,
}

/// One selected output at the committed simulation time frontier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub channel: ObservationChannel,
    pub unit: ObservationUnit,
    pub elapsed: ElapsedMs,
    pub availability: Availability,
}

impl Reading {
    /// Return the quantity if the selected output is present.
    #[must_use]
    pub const fn value(self) -> Option<f64> {
        match self.availability {
            Availability::Available(value) => Some(value),
            Availability::Unavailable => None,
        }
    }
}

/// Read exactly one selected public output without changing the model.
#[must_use]
pub const fn observe(step: &CoupledPassiveStep, channel: ObservationChannel) -> Reading {
    use Availability::{Available, Unavailable};
    let availability = match channel {
        ObservationChannel::AirAlveolarPressureCmh2o => {
            Available(step.respiratory.alveolar_pressure_cmh2o)
        }
        ObservationChannel::FluidRelativePressureMmhg => {
            Available(step.hydraulic.end.relative_pressure.get())
        }
        ObservationChannel::AirStepAverageFlowLPerS => {
            Available(step.respiratory.average_flow_l_per_s)
        }
        ObservationChannel::FluidOutletFlowMlPerS => Available(step.hydraulic.end.outflow.get()),
        ObservationChannel::OxygenSaturation => Unavailable,
    };
    Reading {
        channel,
        unit: channel.unit(),
        elapsed: step.elapsed,
        availability,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::passive_scenario::passive_scenario;
    use ObservationChannel::*;

    #[test]
    fn exact_public_ids_are_invertible_and_units_are_not_interchangeable() {
        for (channel, id, unit) in [
            (AirAlveolarPressureCmh2o, "air-alveolar-pressure", "cmH2O"),
            (FluidRelativePressureMmhg, "fluid-relative-pressure", "mmHg"),
            (AirStepAverageFlowLPerS, "air-step-average-flow", "L/s"),
            (FluidOutletFlowMlPerS, "fluid-outlet-flow", "mL/s"),
            (OxygenSaturation, "oxygen-saturation", "%"),
        ] {
            assert_eq!(channel.as_str(), id);
            assert_eq!(ObservationChannel::from_id(id), Some(channel));
            assert_eq!(channel.unit().as_str(), unit);
        }
        for unknown in [
            "",
            "Air-step-average-flow",
            "air-step-average-flow ",
            "air-nmol",
        ] {
            assert_eq!(ObservationChannel::from_id(unknown), None);
        }
    }

    #[test]
    fn explicitly_projects_committed_values_and_never_uses_hidden_inventory() {
        let scenario = passive_scenario().unwrap();
        let step = scenario.observations[1].result;
        let before = step;
        assert_ne!(
            step.hydraulic.end.relative_pressure,
            step.hydraulic.end.upstream_pressure
        );
        assert_ne!(
            step.respiratory.average_flow_l_per_s,
            step.respiratory.final_flow_l_per_s
        );
        for (channel, value) in [
            (
                AirAlveolarPressureCmh2o,
                step.respiratory.alveolar_pressure_cmh2o,
            ),
            (
                FluidRelativePressureMmhg,
                step.hydraulic.end.relative_pressure.get(),
            ),
            (
                AirStepAverageFlowLPerS,
                step.respiratory.average_flow_l_per_s,
            ),
            (FluidOutletFlowMlPerS, step.hydraulic.end.outflow.get()),
        ] {
            let reading = observe(&step, channel);
            assert_eq!(reading.channel, channel);
            assert_eq!(reading.elapsed, step.elapsed);
            assert_eq!(reading.unit, channel.unit());
            assert_eq!(reading.value(), Some(value));
        }
        assert!(step.exchange.air().get() > 0);
        let unavailable = observe(&step, OxygenSaturation);
        assert_eq!(unavailable.value(), None);
        assert_eq!(unavailable.availability, Availability::Unavailable);
        let equilibrium = scenario.observations[0].result;
        assert_eq!(
            observe(&equilibrium, AirStepAverageFlowLPerS).value(),
            Some(0.0)
        );
        assert_eq!(step, before);
    }
}
