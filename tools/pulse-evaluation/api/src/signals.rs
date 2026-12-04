//! An operator-selected observation contract. Values originate in the linked
//! provider, not in a simulation implemented by this adapter.
use crate::{ProviderCapabilities, SimulationError, SimulationRequest, validate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    HeartRate,
    RespirationRate,
    MeanArterialPressure,
    TidalVolume,
}

impl Signal {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "heart-rate" => Some(Self::HeartRate),
            "respiration-rate" => Some(Self::RespirationRate),
            "mean-arterial-pressure" => Some(Self::MeanArterialPressure),
            "tidal-volume" => Some(Self::TidalVolume),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::HeartRate => "heart-rate",
            Self::RespirationRate => "respiration-rate",
            Self::MeanArterialPressure => "mean-arterial-pressure",
            Self::TidalVolume => "tidal-volume",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::HeartRate | Self::RespirationRate => "1/min",
            Self::MeanArterialPressure => "mmHg",
            Self::TidalVolume => "mL",
        }
    }
}

pub const SHARED_SIGNALS: &[Signal] = &[
    Signal::HeartRate,
    Signal::RespirationRate,
    Signal::MeanArterialPressure,
    Signal::TidalVolume,
];

#[derive(Clone, Copy, Debug)]
pub struct SignalSelection<'a>(&'a [Signal]);

impl<'a> SignalSelection<'a> {
    pub fn new(signals: &'a [Signal]) -> Result<Self, SimulationError> {
        if signals.is_empty()
            || signals.len() > SHARED_SIGNALS.len()
            || signals
                .iter()
                .enumerate()
                .any(|(i, signal)| signals[..i].contains(signal))
        {
            return Err(SimulationError::InvalidSignalSelection);
        }
        Ok(Self(signals))
    }

    pub fn selected(self) -> &'a [Signal] {
        self.0
    }

    pub fn validate(
        self,
        request: SimulationRequest<'_>,
        caps: &ProviderCapabilities,
    ) -> Result<(), SimulationError> {
        validate(request, caps)?;
        if !self
            .0
            .iter()
            .all(|signal| caps.selectable_signals.contains(signal))
        {
            return Err(SimulationError::UnsupportedSignal);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignalValue {
    pub signal: Signal,
    pub before: f64,
    pub after: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SignalTrace {
    pub before_seconds: f64,
    pub after_seconds: f64,
    pub values: Vec<SignalValue>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, Pulse440, SexModel, SyntheticProfile};

    #[test]
    fn selectable_observations_are_unique_ordered_and_bound_to_explicit_units() {
        let selection = [Signal::TidalVolume, Signal::MeanArterialPressure];
        let ordered = SignalSelection::new(&selection).unwrap();
        assert_eq!(ordered.selected(), &selection);
        assert_eq!(ordered.selected()[0].unit(), "mL");
        assert_eq!(ordered.selected()[1].unit(), "mmHg");
        assert_eq!(Signal::from_id("oxygen-saturation"), None);
        assert!(SignalSelection::new(&[Signal::TidalVolume; 2]).is_err());
        assert!(SignalSelection::new(&[]).is_err());
        let caps = ProviderCapabilities {
            selectable_signals: &[Signal::TidalVolume],
            ..*Pulse440::declared_capabilities()
        };
        let request = SimulationRequest {
            profile: SyntheticProfile {
                sex_model: SexModel::Female,
                age_years: 53.0,
                height_m: 1.70,
                weight_kg: 66.0,
            },
            action: Action {
                id: "none",
                normalized_level: 0.0,
            },
            duration_ms: 1000,
        };
        assert!(matches!(
            ordered.validate(request, &caps),
            Err(SimulationError::UnsupportedSignal)
        ));
        assert!(
            ordered
                .validate(request, Pulse440::declared_capabilities())
                .is_ok()
        );
    }
}
