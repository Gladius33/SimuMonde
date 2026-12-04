//! Bounded causal observations from the fictional reciprocal transport trial.

use crate::{
    authored_reciprocal_inert::AuthoredReciprocalInertFrame,
    synthetic_observation::Availability,
    synthetic_sampling::{MAX_SOURCE_ROWS, SamplingError, sample_indices},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InertTrialChannel {
    AirExcursion,
    WallGauge,
    LiquidNetTransfer,
    InertNetTransfer,
    OxygenSaturation,
}

impl InertTrialChannel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AirExcursion => "total-air-excursion",
            Self::WallGauge => "wall-gauge-pressure",
            Self::LiquidNetTransfer => "net-liquid-transfer",
            Self::InertNetTransfer => "net-inert-transfer",
            Self::OxygenSaturation => "oxygen-saturation",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        [
            Self::AirExcursion,
            Self::WallGauge,
            Self::LiquidNetTransfer,
            Self::InertNetTransfer,
            Self::OxygenSaturation,
        ]
        .into_iter()
        .find(|channel| channel.as_str() == id)
    }

    pub const fn unit(self) -> &'static str {
        match self {
            Self::AirExcursion => "L",
            Self::WallGauge => "cmH2O",
            Self::LiquidNetTransfer => "mL",
            Self::InertNetTransfer => "arbitrary",
            Self::OxygenSaturation => "%",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertTrialReading {
    pub source_ms: u64,
    pub availability: Availability,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertTrialSample {
    pub sampled_ms: u64,
    pub reading: Option<InertTrialReading>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InertTrialSampleError {
    Sampling(SamplingError),
    Frontier { index: usize },
    NumericRange { index: usize },
}

pub(crate) fn project_inert_frame(
    frame: &AuthoredReciprocalInertFrame,
    previous_end: Option<u64>,
    index: usize,
    channel: InertTrialChannel,
) -> Result<InertTrialReading, InertTrialSampleError> {
    use InertTrialSampleError as Error;
    let observed = &frame.observation;
    let mechanical = &observed.mechanics;
    let end = frame.end_ms;
    if previous_end.is_some_and(|prior| prior != frame.start_ms)
        || frame.start_ms.checked_add(frame.phase.duration.as_millis()) != Some(end)
        || [
            mechanical.air.elapsed_ms,
            mechanical.liquid.liquid.state.elapsed_ms,
            observed.tracer.state.elapsed_ms,
        ] != [end; 3]
    {
        return Err(Error::Frontier { index });
    }
    let value = match channel {
        InertTrialChannel::AirExcursion => Some(mechanical.air.volumes_l.into_iter().sum::<f64>()),
        InertTrialChannel::WallGauge => Some(mechanical.air.pleural_end_cmh2o),
        InertTrialChannel::LiquidNetTransfer => {
            Some(mechanical.liquid.liquid.net_transferred_a_to_b_ml)
        }
        InertTrialChannel::InertNetTransfer => {
            Some(observed.tracer.moved_a_to_b_amount - observed.tracer.moved_b_to_a_amount)
        }
        InertTrialChannel::OxygenSaturation => None,
    };
    if value.is_some_and(|v| !v.is_finite()) {
        return Err(Error::NumericRange { index });
    }
    Ok(InertTrialReading {
        source_ms: end,
        availability: value.map_or(Availability::Unavailable, Availability::Available),
    })
}

/// Tick origin is zero. Only committed endpoints at or before each tick may
/// supply a value. Per-phase transfers are held reports, not rates or sums.
pub fn sample_authored_reciprocal_inert(
    frames: &[AuthoredReciprocalInertFrame],
    period_ms: u64,
    channel: InertTrialChannel,
) -> Result<Vec<InertTrialSample>, InertTrialSampleError> {
    use InertTrialSampleError as Error;
    if frames.len() > MAX_SOURCE_ROWS {
        return Err(Error::Sampling(SamplingError::TooManySourceRows));
    }
    let mut previous_end = None;
    let mut endpoints = Vec::with_capacity(frames.len());
    let mut readings = Vec::with_capacity(frames.len());
    for (index, frame) in frames.iter().enumerate() {
        let reading = project_inert_frame(frame, previous_end, index, channel)?;
        endpoints.push(reading.source_ms);
        previous_end = Some(reading.source_ms);
        readings.push(reading);
    }
    Ok(sample_indices(&endpoints, period_ms)
        .map_err(Error::Sampling)?
        .into_iter()
        .map(|sample| InertTrialSample {
            sampled_ms: sample.elapsed_ms,
            reading: sample.source_index.map(|index| readings[index]),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_reciprocal_inert::run_authored_reciprocal_inert,
        authored_reciprocal_program::AuthoredReciprocalProgram,
        reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
    };

    const SOURCE: &[u8] = concat!(
        "p01-reciprocal-program-v1\n",
        "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
        "1000\t0\t0\t0\t1\n",
        "1000\t1\t0\t0\t0\n",
    )
    .as_bytes();

    fn trace() -> Vec<AuthoredReciprocalInertFrame> {
        let mut trial = new_reciprocal_inert_fixture_trial().unwrap();
        let program = AuthoredReciprocalProgram::parse(SOURCE).unwrap();
        run_authored_reciprocal_inert(&mut trial, &program).unwrap()
    }

    #[test]
    fn causal_projection_distinguishes_zero_availability_and_absence() {
        let rows = trace();
        let air =
            sample_authored_reciprocal_inert(&rows, 500, InertTrialChannel::AirExcursion).unwrap();
        assert_eq!(air[0].reading, None);
        assert_eq!(
            air[1].reading.unwrap().availability,
            Availability::Available(0.0)
        );
        assert_eq!(air[2].reading, air[1].reading);
        assert_eq!(air[3].reading.unwrap().source_ms, 2000);
        let oxygen =
            sample_authored_reciprocal_inert(&rows, 500, InertTrialChannel::OxygenSaturation)
                .unwrap();
        assert_eq!(oxygen[0].reading, None);
        assert_eq!(
            oxygen[1].reading.unwrap().availability,
            Availability::Unavailable
        );
        let tracer =
            sample_authored_reciprocal_inert(&rows, 500, InertTrialChannel::InertNetTransfer)
                .unwrap();
        let phase = rows[0].observation.tracer;
        assert_eq!(
            tracer[1].reading.unwrap().availability,
            Availability::Available(phase.moved_a_to_b_amount - phase.moved_b_to_a_amount)
        );
        assert_eq!(InertTrialChannel::from_id("InertNetTransfer"), None);
    }

    #[test]
    fn rejects_either_clock_or_selected_numeric_errors_without_partial_output() {
        let mut rows = trace();
        rows[1].observation.tracer.state.elapsed_ms -= 1;
        assert_eq!(
            sample_authored_reciprocal_inert(&rows, 500, InertTrialChannel::OxygenSaturation),
            Err(InertTrialSampleError::Frontier { index: 1 }),
        );
        let mut rows = trace();
        rows[1].observation.tracer.moved_b_to_a_amount = f64::NAN;
        assert_eq!(
            sample_authored_reciprocal_inert(&rows, 500, InertTrialChannel::InertNetTransfer),
            Err(InertTrialSampleError::NumericRange { index: 1 }),
        );
    }
}
