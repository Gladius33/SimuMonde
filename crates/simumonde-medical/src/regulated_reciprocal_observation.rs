//! An explicit read-only observation boundary for a fictional trial.
//!
//! Only selected post-commit mathematical outputs are exposed. A signed
//! integrated volume over the last phase is not an instantaneous flow.
//! Unavailable outputs are not inferred from held commands, gate state,
//! hidden stocks, or other internal values.

use crate::{
    authored_reciprocal_regulated::RegulatedReciprocalFrame, synthetic_observation::Availability,
};

/// Stable selectable committed outputs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReciprocalObservationChannel {
    TotalAirExcursion,
    WallGaugePressure,
    NetLiquidTransfer,
    OxygenSaturation,
}

impl ReciprocalObservationChannel {
    /// Canonical case-sensitive ID.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TotalAirExcursion => "total-air-excursion",
            Self::WallGaugePressure => "wall-gauge-pressure",
            Self::NetLiquidTransfer => "net-liquid-transfer",
            Self::OxygenSaturation => "oxygen-saturation",
        }
    }

    /// Parse only an exact canonical identifier, even if it is unavailable.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "total-air-excursion" => Some(Self::TotalAirExcursion),
            "wall-gauge-pressure" => Some(Self::WallGaugePressure),
            "net-liquid-transfer" => Some(Self::NetLiquidTransfer),
            "oxygen-saturation" => Some(Self::OxygenSaturation),
            _ => None,
        }
    }

    /// Unit of the selected output, not a sensor or measurement claim.
    #[must_use]
    pub const fn unit(self) -> &'static str {
        match self {
            Self::TotalAirExcursion => "L",
            Self::WallGaugePressure => "cmH2O",
            Self::NetLiquidTransfer => "mL",
            Self::OxygenSaturation => "%",
        }
    }
}

/// A selected reading from one committed time, or a known unavailable output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegulatedReciprocalReading {
    pub source_ms: u64,
    pub availability: Availability,
}

/// Shape or mathematical validity of a supplied observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegulatedReciprocalObservationError {
    Frontier,
    NonFinite,
}

/// Project only the selected mathematical output from a valid frontier.
pub fn observe_regulated_reciprocal(
    frame: &RegulatedReciprocalFrame,
    channel: ReciprocalObservationChannel,
) -> Result<RegulatedReciprocalReading, RegulatedReciprocalObservationError> {
    use RegulatedReciprocalObservationError as Error;

    let committed = frame.observation;
    if frame
        .start_ms
        .checked_add(frame.authored.duration.as_millis())
        != Some(frame.end_ms)
        || committed.air.elapsed_ms != frame.end_ms
        || committed.liquid.state.elapsed_ms != frame.end_ms
    {
        return Err(Error::Frontier);
    }
    let selected = match channel {
        ReciprocalObservationChannel::OxygenSaturation => None,
        ReciprocalObservationChannel::TotalAirExcursion => {
            let [first, second] = committed.air.volumes_l;
            Some(first + second)
        }
        ReciprocalObservationChannel::WallGaugePressure => Some(committed.air.pleural_end_cmh2o),
        ReciprocalObservationChannel::NetLiquidTransfer => {
            Some(committed.liquid.net_transferred_a_to_b_ml)
        }
    };
    let availability = match selected {
        Some(value) if value.is_finite() => Availability::Available(value),
        Some(_) => return Err(Error::NonFinite),
        None => Availability::Unavailable,
    };
    Ok(RegulatedReciprocalReading {
        source_ms: frame.end_ms,
        availability,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_reciprocal_program::AuthoredReciprocalProgram,
        authored_reciprocal_regulated::run_regulated_reciprocal,
        chest_wall_mechanics::ChestWallMechanics,
        chest_wall_reciprocal_pair::ChestWallReciprocalPair,
        closed_compliant_pair::ClosedCompliantPair,
        reciprocal_volume_gate::{GateState, ReciprocalVolumeGate},
    };
    use ReciprocalObservationChannel::*;

    fn source() -> Vec<RegulatedReciprocalFrame> {
        let mut pair = ChestWallReciprocalPair::new(
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap(),
            ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, 0.5).unwrap(),
            100.0,
        )
        .unwrap();
        let program = AuthoredReciprocalProgram::parse(
            concat!(
                "p01-reciprocal-program-v1\n",
                "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
                "500\t1\t0\t0\t0\n250\t0.5\t0\t0\t3"
            )
            .as_bytes(),
        )
        .unwrap();
        let mut state = GateState::Idle;
        let gate = ReciprocalVolumeGate::new(0.1, 0.2, 0.125).unwrap();
        run_regulated_reciprocal(&mut pair, &mut state, gate, &program).unwrap()
    }

    #[test]
    fn exact_public_identifiers_and_units_are_stable() {
        for (channel, id, unit) in [
            (TotalAirExcursion, "total-air-excursion", "L"),
            (WallGaugePressure, "wall-gauge-pressure", "cmH2O"),
            (NetLiquidTransfer, "net-liquid-transfer", "mL"),
            (OxygenSaturation, "oxygen-saturation", "%"),
        ] {
            assert_eq!(channel.as_str(), id);
            assert_eq!(channel.unit(), unit);
            assert_eq!(ReciprocalObservationChannel::from_id(id), Some(channel));
        }
        for hidden in [
            "",
            "Airway",
            "liquid-stock",
            "gate-before",
            "oxygen-saturation ",
        ] {
            assert_eq!(ReciprocalObservationChannel::from_id(hidden), None);
        }
    }

    #[test]
    fn exposes_committed_values_instead_of_inputs_or_unavailable_inference() {
        let frames = source();
        assert_eq!(
            observe_regulated_reciprocal(&frames[0], NetLiquidTransfer)
                .unwrap()
                .availability,
            Availability::Available(0.0)
        );
        let frame = &frames[1];
        let step = frame.observation;
        let total = step.air.volumes_l.iter().sum::<f64>();
        assert_ne!(total, frame.observed_total_air_l);
        assert_ne!(
            step.liquid.net_transferred_a_to_b_ml,
            step.liquid.state.terminal_flow_a_to_b_ml_per_s
        );
        assert_ne!(
            step.air.pleural_end_cmh2o,
            step.applied_external_a.pascals()
        );
        for (channel, expected) in [
            (TotalAirExcursion, total),
            (WallGaugePressure, step.air.pleural_end_cmh2o),
            (NetLiquidTransfer, step.liquid.net_transferred_a_to_b_ml),
        ] {
            assert_eq!(
                observe_regulated_reciprocal(frame, channel).unwrap(),
                RegulatedReciprocalReading {
                    source_ms: 750,
                    availability: Availability::Available(expected)
                }
            );
        }
        assert_eq!(
            observe_regulated_reciprocal(frame, OxygenSaturation)
                .unwrap()
                .availability,
            Availability::Unavailable
        );
    }

    #[test]
    fn rejects_wrong_interval_clocks_and_nonfinite_selected_math() {
        use RegulatedReciprocalObservationError as Error;
        let mut frames = source();
        let mut frame = frames.pop().unwrap();
        frame.start_ms += 1;
        assert_eq!(
            observe_regulated_reciprocal(&frame, OxygenSaturation),
            Err(Error::Frontier)
        );
        frame.start_ms -= 1;
        frame.observation.liquid.state.elapsed_ms -= 1;
        assert_eq!(
            observe_regulated_reciprocal(&frame, TotalAirExcursion),
            Err(Error::Frontier)
        );
        frame.observation.liquid.state.elapsed_ms += 1;
        frame.observation.air.volumes_l = [f64::MAX; 2];
        assert_eq!(
            observe_regulated_reciprocal(&frame, TotalAirExcursion),
            Err(Error::NonFinite)
        );
        frame.observation.air.pleural_end_cmh2o = f64::NAN;
        assert_eq!(
            observe_regulated_reciprocal(&frame, WallGaugePressure),
            Err(Error::NonFinite)
        );
        assert_eq!(
            observe_regulated_reciprocal(&frame, OxygenSaturation)
                .unwrap()
                .availability,
            Availability::Unavailable
        );
    }
}
