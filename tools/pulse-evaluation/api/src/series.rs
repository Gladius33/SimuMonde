//! A bounded, relative sample grid. A single native owner, not repeated initializations,
//! must produce all observations of a run.
use crate::{Observation, ProviderCapabilities, SimulationError, SimulationRequest, validate};

pub const MAX_SAMPLE_OFFSETS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeriesError {
    EmptyOrTooMany,
    BadGrid,
    HorizonMismatch,
    CountMismatch,
    InvalidSample,
    ClockMismatch,
}

#[derive(Clone, Copy, Debug)]
pub struct SampleGrid<'a> {
    offsets_ms: &'a [u32],
}

impl<'a> SampleGrid<'a> {
    /// Offsets are relative to the engine's first committed observation. The zero
    /// record is implicit. No sorting, deduplication, or interpolation is performed.
    pub fn new(offsets_ms: &'a [u32]) -> Result<Self, SeriesError> {
        if offsets_ms.is_empty() || offsets_ms.len() > MAX_SAMPLE_OFFSETS {
            return Err(SeriesError::EmptyOrTooMany);
        }
        if offsets_ms[0] == 0 || !offsets_ms.windows(2).all(|p| p[0] < p[1]) {
            return Err(SeriesError::BadGrid);
        }
        Ok(Self { offsets_ms })
    }

    pub fn offsets_ms(&self) -> &'a [u32] {
        self.offsets_ms
    }

    pub fn horizon_ms(&self) -> u32 {
        self.offsets_ms[self.offsets_ms.len() - 1]
    }

    pub fn validate_request(
        &self,
        request: SimulationRequest<'_>,
        caps: &ProviderCapabilities,
    ) -> Result<(), SimulationError> {
        validate(request, caps)?;
        if self.horizon_ms() != request.duration_ms {
            return Err(SimulationError::InvalidSeries(SeriesError::HorizonMismatch));
        }
        Ok(())
    }

    /// Check the provider's actual clock against the requested relative offsets.
    /// This does not reconstruct missing points or translate clocks across engines.
    pub fn check_observations(&self, samples: &[Observation]) -> Result<(), SeriesError> {
        if samples.len() != self.offsets_ms.len() + 1 {
            return Err(SeriesError::CountMismatch);
        }
        let start = samples[0].simulation_seconds;
        for (i, sample) in samples.iter().enumerate() {
            if !sample.simulation_seconds.is_finite()
                || sample.simulation_seconds < 0.0
                || !sample.heart_rate_per_min.is_finite()
                || sample.heart_rate_per_min <= 0.0
                || !sample.breaths_per_min.is_finite()
                || sample.breaths_per_min <= 0.0
            {
                return Err(SeriesError::InvalidSample);
            }
            if i > 0
                && (sample.simulation_seconds <= samples[i - 1].simulation_seconds
                    || ((sample.simulation_seconds - start)
                        - f64::from(self.offsets_ms[i - 1]) / 1000.0)
                        .abs()
                        > 1e-8)
            {
                return Err(SeriesError::ClockMismatch);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, Pulse440, SexModel, SyntheticProfile};

    #[test]
    fn sample_grid_requires_ordered_offsets_and_actual_engine_clock() {
        assert!(matches!(
            SampleGrid::new(&[]),
            Err(SeriesError::EmptyOrTooMany)
        ));
        assert!(matches!(
            SampleGrid::new(&[100; 33]),
            Err(SeriesError::EmptyOrTooMany)
        ));
        for bad in [&[0, 100][..], &[200, 200][..], &[500, 300][..]] {
            assert!(matches!(SampleGrid::new(bad), Err(SeriesError::BadGrid)));
        }
        let grid = SampleGrid::new(&[200, 1000, 1400]).unwrap();
        let base = Observation {
            simulation_seconds: 24.0,
            heart_rate_per_min: 70.0,
            breaths_per_min: 15.0,
        };
        let samples = [
            base,
            Observation {
                simulation_seconds: 24.2,
                ..base
            },
            Observation {
                simulation_seconds: 25.0,
                ..base
            },
            Observation {
                simulation_seconds: 25.4,
                ..base
            },
        ];
        assert!(grid.check_observations(&samples).is_ok());
        let mut wrong = samples;
        wrong[2].simulation_seconds += 0.02;
        assert_eq!(
            grid.check_observations(&wrong),
            Err(SeriesError::ClockMismatch)
        );
        wrong = samples;
        wrong[1].breaths_per_min = f64::NAN;
        assert_eq!(
            grid.check_observations(&wrong),
            Err(SeriesError::InvalidSample)
        );
        assert_eq!(
            grid.check_observations(&samples[..3]),
            Err(SeriesError::CountMismatch)
        );
        let request = SimulationRequest {
            profile: SyntheticProfile {
                sex_model: SexModel::Female,
                age_years: 39.0,
                height_m: 1.66,
                weight_kg: 63.0,
            },
            action: Action {
                id: "none",
                normalized_level: 0.0,
            },
            duration_ms: 1400,
        };
        assert!(
            grid.validate_request(request, Pulse440::declared_capabilities())
                .is_ok()
        );
        assert!(matches!(
            grid.validate_request(
                SimulationRequest {
                    duration_ms: 2000,
                    ..request
                },
                Pulse440::declared_capabilities()
            ),
            Err(SimulationError::InvalidSeries(SeriesError::HorizonMismatch))
        ));
    }
}
