//! Causal projection of committed fictional observations to a uniform grid.

use crate::{
    authored_reciprocal_regulated::RegulatedReciprocalFrame,
    regulated_reciprocal_observation::{
        ReciprocalObservationChannel, RegulatedReciprocalObservationError,
        RegulatedReciprocalReading, observe_regulated_reciprocal,
    },
    synthetic_sampling::{MAX_SOURCE_ROWS, SamplingError, sample_indices},
};

#[derive(Clone, Debug, PartialEq)]
pub struct RegulatedReciprocalSample {
    pub sampled_ms: u64,
    /// No source is distinct from an unavailable channel on a known source.
    pub reading: Option<RegulatedReciprocalReading>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegulatedReciprocalSampleError {
    Sampling(SamplingError),
    Frontier {
        index: usize,
    },
    Observation {
        index: usize,
        source: RegulatedReciprocalObservationError,
    },
}

/// Tick origin is zero, even for an accepted contiguous suffix. A reading
/// cannot be selected until its source step has committed at its endpoint.
pub fn sample_regulated_reciprocal(
    frames: &[RegulatedReciprocalFrame],
    period_ms: u64,
    channel: ReciprocalObservationChannel,
) -> Result<Vec<RegulatedReciprocalSample>, RegulatedReciprocalSampleError> {
    use RegulatedReciprocalSampleError as Error;
    if frames.len() > MAX_SOURCE_ROWS {
        return Err(Error::Sampling(SamplingError::TooManySourceRows));
    }
    let endpoints: Vec<_> = frames.iter().map(|frame| frame.end_ms).collect();
    let mut previous_end = None;
    for (index, frame) in frames.iter().enumerate() {
        if previous_end.is_some_and(|end| end != frame.start_ms)
            || frame
                .start_ms
                .checked_add(frame.authored.duration.as_millis())
                != Some(frame.end_ms)
            || [
                frame.observation.air.elapsed_ms,
                frame.observation.liquid.state.elapsed_ms,
            ] != [frame.end_ms; 2]
        {
            return Err(Error::Frontier { index });
        }
        previous_end = Some(frame.end_ms);
    }
    let indices = sample_indices(&endpoints, period_ms).map_err(Error::Sampling)?;
    let readings = frames
        .iter()
        .enumerate()
        .map(|(index, frame)| {
            observe_regulated_reciprocal(frame, channel)
                .map_err(|source| Error::Observation { index, source })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(indices
        .into_iter()
        .map(|sample| RegulatedReciprocalSample {
            sampled_ms: sample.elapsed_ms,
            reading: sample.source_index.map(|index| readings[index]),
        })
        .collect())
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
        synthetic_observation::Availability,
    };

    fn trace() -> Vec<RegulatedReciprocalFrame> {
        let p = AuthoredReciprocalProgram::parse(
            concat!(
                "p01-reciprocal-program-v1\n",
                "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
                "300\t0\t0\t0\t0\n800\t1\t0\t0\t0\n400\t1\t0\t0\t0\n",
            )
            .as_bytes(),
        )
        .unwrap();
        let mut model = ChestWallReciprocalPair::new(
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap(),
            ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, 0.5).unwrap(),
            100.0,
        )
        .unwrap();
        let gate = ReciprocalVolumeGate::new(0.24, 0.55, 0.9).unwrap();
        run_regulated_reciprocal(&mut model, &mut GateState::Idle, gate, &p).unwrap()
    }

    #[test]
    fn causal_irregular_timeline_distinguishes_zero_unknown_and_unavailable() {
        let frames = trace();
        let volumes = sample_regulated_reciprocal(
            &frames,
            250,
            ReciprocalObservationChannel::TotalAirExcursion,
        )
        .unwrap();
        assert_eq!(
            volumes.iter().map(|r| r.sampled_ms).collect::<Vec<_>>(),
            [250, 500, 750, 1000, 1250, 1500]
        );
        assert_eq!(
            volumes
                .iter()
                .map(|r| r.reading.map(|v| v.source_ms))
                .collect::<Vec<_>>(),
            [
                None,
                Some(300),
                Some(300),
                Some(300),
                Some(1100),
                Some(1500)
            ],
        );
        assert_eq!(
            volumes[1].reading.unwrap().availability,
            Availability::Available(0.0)
        );
        assert!(
            matches!(volumes[4].reading.unwrap().availability, Availability::Available(x) if x>0.0)
        );
        let oxygen = sample_regulated_reciprocal(
            &frames[1..],
            250,
            ReciprocalObservationChannel::OxygenSaturation,
        )
        .unwrap();
        assert!(oxygen[..4].iter().all(|row| row.reading.is_none()));
        assert_eq!(
            oxygen[4].reading.unwrap().availability,
            Availability::Unavailable
        );
    }

    #[test]
    fn rejects_discontinuities_or_unbounded_grid_even_for_unavailable_channel() {
        let mut frames = trace();
        let selected = ReciprocalObservationChannel::OxygenSaturation;
        assert_eq!(
            sample_regulated_reciprocal(&frames, 1, selected),
            Err(RegulatedReciprocalSampleError::Sampling(
                SamplingError::TooManySampledRows
            )),
        );
        frames[1].start_ms += 1;
        assert_eq!(
            sample_regulated_reciprocal(&frames, 2000, selected),
            Err(RegulatedReciprocalSampleError::Frontier { index: 1 }),
        );
    }
}
