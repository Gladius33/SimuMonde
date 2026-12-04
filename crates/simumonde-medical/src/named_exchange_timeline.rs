//! An auditable fictional timeline over the joined quantity/exchange owner.
//!
//! The held segments demonstrate both directions of integer exchange. All
//! model inputs are dimensioned synthetic coefficients or arbitrary units.
//! No real substance, organism, equipment, or physical system is represented.

use core::f64::consts::LN_2;

use crate::{
    closed_hydraulic_loop::{ClosedLoop, ClosedLoopError},
    exchange_contract::{ExchangeStores, Nanomoles},
    loop_exchange_assembly::{
        HeldLoopExchange, LoopExchangeAssembly, LoopExchangeError, LoopExchangeFrame,
    },
    passive_transfer::{PassiveTransferLaw, TransferLawError},
    units::StepMs,
};

/// At most this many held steps can be applied in one atomic segment.
pub const MAX_NAMED_EXCHANGE_SEGMENT_STEPS: usize = 128;

/// The fixed initial owner, held commands and transfer law.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NamedExchangeTimeline {
    pub initial: LoopExchangeAssembly,
    pub steps: [HeldLoopExchange; 3],
    pub law: PassiveTransferLaw,
}

/// Invalid fixture or a failure to commit an entire segment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NamedTimelineError {
    Empty,
    TooManySteps,
    FixtureDuration,
    FixtureLiquid(ClosedLoopError),
    FixtureLaw(TransferLawError),
    Step {
        index: usize,
        source: LoopExchangeError,
    },
}

/// Return the reproducible three-step example.
pub fn named_exchange_timeline_fixture() -> Result<NamedExchangeTimeline, NamedTimelineError> {
    let liquid = ClosedLoop::new([0.0, 2.0]).map_err(NamedTimelineError::FixtureLiquid)?;
    let initial = LoopExchangeAssembly::new(
        liquid,
        ExchangeStores::new(Nanomoles::new(50), Nanomoles::new(50)),
    );
    let law = PassiveTransferLaw::from_conductance(1.0).map_err(NamedTimelineError::FixtureLaw)?;

    fn held(
        ms: u64,
        drive_per_s: f64,
        return_per_s: f64,
        air_volume_l: f64,
    ) -> Result<HeldLoopExchange, NamedTimelineError> {
        Ok(HeldLoopExchange {
            duration: StepMs::from_millis(ms).ok_or(NamedTimelineError::FixtureDuration)?,
            drive_per_s,
            return_per_s,
            air_volume_l,
            baseline_drive_volume_l: 1.0,
            liters_per_unit: 1.0,
        })
    }

    // Each held step moves the drive-side quantity halfway to its held
    // equilibrium. Changing the other volume on step two reverses the
    // concentration gradient without replacing either tracer inventory.
    Ok(NamedExchangeTimeline {
        initial,
        law,
        steps: [
            held(1000, LN_2, 0.0, 1.0)?,
            held(500, 0.0, 2.0 * LN_2, 3.0)?,
            held(1500, LN_2 / 1.5, 0.0, 1.0)?,
        ],
    })
}

/// Run a nonempty held segment from the supplied frontier.
///
/// All advances occur on a private candidate. If any row fails, the
/// supplied owner is unchanged and no partial frames are returned. The
/// error index is zero-based within this segment.
pub fn run_named_exchange_segment(
    state: &mut LoopExchangeAssembly,
    steps: &[HeldLoopExchange],
    law: PassiveTransferLaw,
) -> Result<Vec<LoopExchangeFrame>, NamedTimelineError> {
    if steps.is_empty() {
        return Err(NamedTimelineError::Empty);
    }
    if steps.len() > MAX_NAMED_EXCHANGE_SEGMENT_STEPS {
        return Err(NamedTimelineError::TooManySteps);
    }
    let mut candidate = *state;
    let mut frames = Vec::with_capacity(steps.len());
    for (index, input) in steps.iter().enumerate() {
        let frame = candidate
            .advance(*input, law)
            .map_err(|source| NamedTimelineError::Step { index, source })?;
        frames.push(frame);
    }
    *state = candidate;
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchange_contract::ExchangeDirection::{AirToFluid, FluidToAir};

    #[test]
    fn actual_frames_match_the_hand_oracle_at_all_three_frontiers() {
        let fixture = named_exchange_timeline_fixture().unwrap();
        let initial = fixture.initial;
        let mut final_state = initial;
        let frames =
            run_named_exchange_segment(&mut final_state, &fixture.steps, fixture.law).unwrap();

        // Exact held half-lives place A at 1, 0.5 and 1.25, so the
        // gas/liquid volumes (L) are (1,2), (3,1.5), (1,2.25).
        // With initial air amount A_n, equilibrium E, conductance 1,
        // amount is floor(|A_n-E|*(1-exp(-t*(1/Va+1/Vf)))).
        // Air equilibrium values: 100/3, 200/3, and 400/13.
        // Resulting integer magnitudes: 12, 11, and 16.
        for (frame, (time, liquid, volume, direction, transfer, air)) in frames.iter().zip([
            (1000, [1.0, 1.0], 2.0, AirToFluid, 12, 38),
            (1500, [0.5, 1.5], 1.5, FluidToAir, 11, 49),
            (3000, [1.25, 0.75], 2.25, AirToFluid, 16, 33),
        ]) {
            assert_eq!(frame.elapsed_ms, time);
            for (actual, expected) in frame.liquid_amounts.into_iter().zip(liquid) {
                assert!((actual - expected).abs() <= 1e-14);
            }
            assert!((frame.liquid_amounts.iter().sum::<f64>() - 2.0).abs() <= 1e-14);
            assert!((frame.effective_drive_volume_l - volume).abs() <= 1e-14);
            assert_eq!(frame.transfer.direction, direction);
            assert_eq!(frame.transfer.amount.get(), transfer);
            assert_eq!(frame.tracer_stores.air().get(), air);
            assert_eq!(frame.tracer_stores.fluid().get(), 100 - air);
            assert_eq!(frame.tracer_stores.total_nanomoles(), 100);
        }

        for split in [1, 2] {
            let mut resumed = initial;
            let mut paired =
                run_named_exchange_segment(&mut resumed, &fixture.steps[..split], fixture.law)
                    .unwrap();
            paired.extend(
                run_named_exchange_segment(&mut resumed, &fixture.steps[split..], fixture.law)
                    .unwrap(),
            );
            assert_eq!(paired, frames);
            assert_eq!(resumed, final_state);
        }
    }

    #[test]
    fn fails_atomically_after_earlier_staged_motion_and_checks_the_bounds() {
        let fixture = named_exchange_timeline_fixture().unwrap();
        let original = fixture.initial;
        let mut state = original;
        let mut broken = fixture.steps;
        broken[2].air_volume_l = f64::NAN;
        assert_eq!(
            run_named_exchange_segment(&mut state, &broken, fixture.law),
            Err(NamedTimelineError::Step {
                index: 2,
                source: LoopExchangeError::InvalidAirVolume,
            })
        );
        assert_eq!(state, original);
        assert_eq!(
            run_named_exchange_segment(&mut state, &[], fixture.law),
            Err(NamedTimelineError::Empty)
        );
        let excessive = [fixture.steps[0]; MAX_NAMED_EXCHANGE_SEGMENT_STEPS + 1];
        assert_eq!(
            run_named_exchange_segment(&mut state, &excessive, fixture.law),
            Err(NamedTimelineError::TooManySteps)
        );
        assert_eq!(state, original);
        assert_eq!(
            run_named_exchange_segment(
                &mut state,
                &excessive[..MAX_NAMED_EXCHANGE_SEGMENT_STEPS],
                fixture.law,
            )
            .unwrap()
            .len(),
            MAX_NAMED_EXCHANGE_SEGMENT_STEPS
        );
    }
}
