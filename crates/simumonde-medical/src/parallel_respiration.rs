//! Two independent fictional passive compartments under one held pressure.
//!
//! The shared input is prescribed, not calculated from either compartment.
//! Each region separately uses its existing RC solution and time constant
//! for the same positive interval. Only their signed displacements are
//! summed, in L; both regional observations remain visible. Pressure is not
//! summed. This topology has no gas exchange, anatomical geometry,
//! calibration, or clinical use.
//!
//! Parallel-compartment context: [Otis et al. (1956)](https://doi.org/10.1152/jappl.1956.8.4.427).
//! No fixture values, data, or code are taken from the paper.

use crate::{
    respiratory_mechanics::{
        HeldAirwayPressure, MechanicsError, PassiveCompartment, PassiveRc, PassiveStep,
    },
    units::{ElapsedMs, StepMs},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParallelRespirationError {
    ClockOverflow,
    Region {
        index: usize,
        source: MechanicsError,
    },
    AggregateRange,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParallelRespirationStep {
    pub elapsed_ms: u64,
    pub regions: [PassiveStep; 2],
    pub total_displacement_l: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParallelRespiration {
    compartments: [PassiveCompartment; 2],
    elapsed: ElapsedMs,
}

impl ParallelRespiration {
    /// Start an explicit shared timeline at zero from two validated states.
    pub const fn new(compartments: [PassiveCompartment; 2]) -> Self {
        Self {
            compartments,
            elapsed: ElapsedMs::ZERO,
        }
    }

    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed.as_millis()
    }

    pub fn volume_excursions_l(&self) -> [f64; 2] {
        self.compartments
            .map(PassiveCompartment::volume_excursion_l)
    }

    /// Float words in stable regional order: resistance, compliance, volume.
    pub(crate) const fn checkpoint_values(&self) -> [f64; 6] {
        let [first, second] = self.compartments;
        let (first_r, first_c) = first.checkpoint_configuration();
        let (second_r, second_c) = second.checkpoint_configuration();
        [
            first_r,
            first_c,
            first.volume_excursion_l(),
            second_r,
            second_c,
            second.volume_excursion_l(),
        ]
    }

    /// Restore both regions and their exact shared time through model validation.
    pub(crate) fn from_checkpoint_values(
        elapsed: ElapsedMs,
        values: [f64; 6],
    ) -> Result<Self, MechanicsError> {
        let [first_r, first_c, first_v, second_r, second_c, second_v] = values;
        let first = PassiveCompartment::new(PassiveRc::new(first_r, first_c)?, first_v)?;
        let second = PassiveCompartment::new(PassiveRc::new(second_r, second_c)?, second_v)?;
        Ok(Self {
            compartments: [first, second],
            elapsed,
        })
    }

    /// Advance both compartments and the shared clock, or neither on failure.
    pub fn advance(
        &mut self,
        step: StepMs,
        airway: HeldAirwayPressure,
    ) -> Result<ParallelRespirationStep, ParallelRespirationError> {
        use ParallelRespirationError as Error;

        let elapsed = self
            .elapsed
            .checked_advance(step)
            .ok_or(Error::ClockOverflow)?;
        let mut compartments = self.compartments;
        let mut advance = |index: usize| {
            compartments[index]
                .step(step, airway)
                .map_err(|source| Error::Region { index, source })
        };
        let regions = [advance(0)?, advance(1)?];
        let total_displacement_l = regions[0].displacement_l + regions[1].displacement_l;
        if !total_displacement_l.is_finite() {
            return Err(Error::AggregateRange);
        }

        *self = Self {
            compartments,
            elapsed,
        };
        Ok(ParallelRespirationStep {
            elapsed_ms: elapsed.as_millis(),
            regions,
            total_displacement_l,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::LN_2;

    fn region(resistance: f64, compliance: f64, volume: f64) -> PassiveCompartment {
        PassiveCompartment::new(PassiveRc::new(resistance, compliance).unwrap(), volume).unwrap()
    }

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
    fn actual_distinct_time_constants_give_distinct_hand_calculated_responses() {
        // Equal compliance but time constants chosen for one and two
        // arithmetic half-lives during 1,000 ms; not physiological values.
        let mut model = ParallelRespiration::new([
            region(1.0 / LN_2, 1.0, 0.0),
            region(1.0 / (2.0 * LN_2), 1.0, 0.0),
        ]);
        let up = model.advance(ms(1000), airway(8.0)).unwrap();
        assert_eq!(up.elapsed_ms, 1000);
        close(up.regions[0].volume_excursion_l, 4.0);
        close(up.regions[1].volume_excursion_l, 6.0);
        close(up.total_displacement_l, 10.0);
        let down = model.advance(ms(1000), airway(0.0)).unwrap();
        assert_eq!(down.elapsed_ms, 2000);
        close(down.regions[0].volume_excursion_l, 2.0);
        close(down.regions[1].volume_excursion_l, 1.5);
        close(down.regions[0].displacement_l, -2.0);
        close(down.regions[1].displacement_l, -4.5);
        close(down.total_displacement_l, -6.5);
        assert_eq!(
            model.volume_excursions_l(),
            down.regions.map(|row| row.volume_excursion_l)
        );
    }

    #[test]
    fn identical_baselines_agree_exactly_with_independent_single_model() {
        let start = region(3.0, 0.5, 1.5);
        let mut single = start;
        let mut model = ParallelRespiration::new([start; 2]);
        for (duration, pressure) in [(321, 0.0), (850, -1.5), (1210, 6.0)] {
            let input = airway(pressure);
            let standalone = single.step(ms(duration), input).unwrap();
            let parallel = model.advance(ms(duration), input).unwrap();
            assert_eq!(parallel.regions, [standalone; 2]);
            assert_eq!(
                parallel.total_displacement_l,
                2.0 * standalone.displacement_l
            );
        }
        assert_eq!(model.elapsed_ms(), 2381);
    }

    #[test]
    fn late_region_failure_and_clock_overflow_do_not_commit_anything() {
        let first = region(1.0, 0.5, 0.0);
        let second = region(1.0, 2.0, 0.0);
        let high = airway(f64::MAX * 0.75);
        let mut solo = first;
        assert!(solo.step(ms(1000), high).is_ok());
        let mut model = ParallelRespiration::new([first, second]);
        let before = model;
        assert_eq!(
            model.advance(ms(1000), high),
            Err(ParallelRespirationError::Region {
                index: 1,
                source: MechanicsError::NonFiniteTransition
            })
        );
        assert_eq!(model, before);
        model.elapsed = ElapsedMs::from_millis(u64::MAX - 999);
        let before = model;
        assert_eq!(
            model.advance(ms(1000), airway(0.0)),
            Err(ParallelRespirationError::ClockOverflow)
        );
        assert_eq!(model, before);
    }

    #[test]
    fn finite_regions_with_overflowing_combined_displacement_roll_back() {
        let branch = region(1.0, 1.0, 0.0);
        let large = airway(f64::MAX * 0.75);
        let mut solo = branch;
        let regional = solo.step(ms(3000), large).unwrap();
        assert!(regional.displacement_l.is_finite());
        assert!(!(regional.displacement_l * 2.0).is_finite());
        let mut model = ParallelRespiration::new([branch; 2]);
        let before = model;
        assert_eq!(
            model.advance(ms(3000), large),
            Err(ParallelRespirationError::AggregateRange)
        );
        assert_eq!(model, before);
    }

    #[test]
    fn exact_checkpoint_bits_and_continuation_across_distinct_regions() {
        let mut original =
            ParallelRespiration::new([region(2.0, 3.0, -0.0), region(4.0, 5.0, -1.0)]);
        assert_eq!(
            original.checkpoint_values().map(f64::to_bits),
            [2.0_f64, 3.0, -0.0, 4.0, 5.0, -1.0].map(f64::to_bits)
        );
        let cold = ParallelRespiration::from_checkpoint_values(
            ElapsedMs::ZERO,
            original.checkpoint_values(),
        )
        .unwrap();
        assert_eq!(
            cold.checkpoint_values().map(f64::to_bits),
            original.checkpoint_values().map(f64::to_bits)
        );

        original.advance(ms(1234), airway(0.75)).unwrap();
        let mut restored = ParallelRespiration::from_checkpoint_values(
            ElapsedMs::from_millis(1234),
            original.checkpoint_values(),
        )
        .unwrap();
        assert_eq!(restored.elapsed_ms(), 1234);
        for (elapsed, pressure) in [(1, 0.125), (333, -0.75), (800, 0.0)] {
            assert_eq!(
                original.advance(ms(elapsed), airway(pressure)),
                restored.advance(ms(elapsed), airway(pressure))
            );
            assert_eq!(
                restored.checkpoint_values().map(f64::to_bits),
                original.checkpoint_values().map(f64::to_bits)
            );
        }
    }

    #[test]
    fn checkpoint_revalidates_both_regions_and_preserves_checked_frontier() {
        let initial = [2.0, 3.0, 0.0, 4.0, 5.0, -1.0];
        for (index, replacement, expected) in [
            (0, 0.0, MechanicsError::Resistance),
            (1, f64::INFINITY, MechanicsError::Compliance),
            (3, -1.0, MechanicsError::Resistance),
            (5, f64::NAN, MechanicsError::InitialVolume),
        ] {
            let mut values = initial;
            values[index] = replacement;
            assert_eq!(
                ParallelRespiration::from_checkpoint_values(ElapsedMs::ZERO, values),
                Err(expected)
            );
        }
        let mut no_time =
            ParallelRespiration::from_checkpoint_values(ElapsedMs::from_millis(u64::MAX), initial)
                .unwrap();
        assert_eq!(
            no_time.advance(ms(1), airway(0.0)),
            Err(ParallelRespirationError::ClockOverflow)
        );
        assert_eq!(no_time.elapsed_ms(), u64::MAX);
        assert_eq!(no_time.checkpoint_values(), initial);
    }
}
