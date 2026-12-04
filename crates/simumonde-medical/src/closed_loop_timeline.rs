//! Bounded held drive/return sequence for a fictional closed two-store loop.
//!
//! The initial frame at zero is followed by a committed frame after each
//! held step. The entire input either yields its ordered frames or fails;
//! no partial frames and no externally mutated model escape failure. These
//! are arbitrary conserved model units, not physiology or device controls.

use crate::{
    closed_hydraulic_loop::{ClosedLoop, ClosedLoopError},
    units::StepMs,
};

/// At most this many held steps can be run in one sequence.
pub const MAX_LOOP_STEPS: usize = 128;
/// At most this many simulation milliseconds can be in one sequence.
pub const MAX_LOOP_TIMELINE_DURATION_MS: u64 = 86_400_000;

/// One constant drive/return input over an exact positive time interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldLoopStep {
    pub duration: StepMs,
    pub drive_per_s: f64,
    pub return_per_s: f64,
}

/// Committed store amounts at an exact simulation time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopFrame {
    pub elapsed_ms: u64,
    pub amounts: [f64; 2],
}

/// Invalid sequence or indexed failed transition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LoopTimelineError {
    Empty,
    TooManySteps,
    DurationBudget {
        index: usize,
    },
    Step {
        index: usize,
        source: ClosedLoopError,
    },
}

/// Apply a bounded sequence of held inputs to an owned starting state.
pub fn run_loop_timeline(
    initial: ClosedLoop,
    steps: &[HeldLoopStep],
) -> Result<Vec<LoopFrame>, LoopTimelineError> {
    if steps.is_empty() {
        return Err(LoopTimelineError::Empty);
    }
    if steps.len() > MAX_LOOP_STEPS {
        return Err(LoopTimelineError::TooManySteps);
    }
    let mut frontiers = [0_u64; MAX_LOOP_STEPS];
    let mut elapsed = 0_u64;
    for (index, step) in steps.iter().enumerate() {
        elapsed = elapsed
            .checked_add(step.duration.as_millis())
            .filter(|&value| value <= MAX_LOOP_TIMELINE_DURATION_MS)
            .ok_or(LoopTimelineError::DurationBudget { index })?;
        frontiers[index] = elapsed;
    }

    let mut state = initial;
    let mut frames = Vec::with_capacity(steps.len() + 1);
    frames.push(LoopFrame {
        elapsed_ms: 0,
        amounts: state.amounts(),
    });
    for (index, (step, elapsed_ms)) in steps.iter().zip(frontiers).enumerate() {
        state = state
            .advance(step.drive_per_s, step.return_per_s, step.duration)
            .map_err(|source| LoopTimelineError::Step { index, source })?;
        frames.push(LoopFrame {
            elapsed_ms,
            amounts: state.amounts(),
        });
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(ms: u64, drive: f64, back: f64) -> HeldLoopStep {
        HeldLoopStep {
            duration: StepMs::from_millis(ms).unwrap(),
            drive_per_s: drive,
            return_per_s: back,
        }
    }

    fn assert_close(a: [f64; 2], b: [f64; 2], tolerance: f64) {
        for (x, y) in a.into_iter().zip(b) {
            assert!(
                x.is_finite() && y.is_finite() && (x - y).abs() <= tolerance,
                "{x} vs {y}"
            );
        }
    }

    #[test]
    fn exact_frontiers_and_held_partition_agree_with_one_step() {
        let start = ClosedLoop::new([2.0, 7.0]).unwrap();
        let split = [held(100, 0.6, 0.3), held(350, 0.6, 0.3), held(55, 0.6, 0.3)];
        let frames = run_loop_timeline(start, &split).unwrap();
        let single = run_loop_timeline(start, &[held(505, 0.6, 0.3)]).unwrap();
        assert_eq!(
            frames.iter().map(|row| row.elapsed_ms).collect::<Vec<_>>(),
            [0, 100, 450, 505]
        );
        assert_eq!(frames, run_loop_timeline(start, &split).unwrap());
        assert_eq!(frames[0].amounts, [2.0, 7.0]);
        assert_close(frames[3].amounts, single[1].amounts, 2e-13);
        for row in frames {
            assert!(row.amounts.iter().all(|&value| value >= 0.0));
            assert!((row.amounts.iter().sum::<f64>() - 9.0).abs() <= 2e-13);
        }
    }

    #[test]
    fn changed_input_order_tracks_an_independent_small_step_balance() {
        let start = ClosedLoop::new([1.0, 5.0]).unwrap();
        let outward = held(800, 1.0, 0.0);
        let back = held(450, 0.0, 0.8);
        let result = run_loop_timeline(start, &[outward, back]).unwrap();
        let reverse = run_loop_timeline(start, &[back, outward]).unwrap();
        assert!((result[2].amounts[0] - reverse[2].amounts[0]).abs() > 0.2);

        // Independent, exact-time explicit integration of dA = d*B - r*A
        // in arbitrary units. The small fixed subdivision is stable for
        // these two synthetic rates; it is not a general solver.
        let mut a = 1.0;
        for (index, input) in [outward, back].into_iter().enumerate() {
            let dt = input.duration.as_millis() as f64 / (1000.0 * 20_000.0);
            for _ in 0..20_000 {
                a += dt * (input.drive_per_s * (6.0 - a) - input.return_per_s * a);
            }
            assert_close(result[index + 1].amounts, [a, 6.0 - a], 5e-5);
        }
    }

    #[test]
    fn late_invalid_rate_and_limits_never_return_partial_frames() {
        let start = ClosedLoop::new([0.0, 1.0]).unwrap();
        assert_eq!(run_loop_timeline(start, &[]), Err(LoopTimelineError::Empty));
        let bad = [held(1, 0.0, 0.0), held(1, f64::NAN, 1.0)];
        assert!(matches!(
            run_loop_timeline(start, &bad),
            Err(LoopTimelineError::Step { index: 1, .. })
        ));
        assert_eq!(start.amounts(), [0.0, 1.0]);
        let excessive = [held(1, 0.0, 0.0); MAX_LOOP_STEPS + 1];
        assert_eq!(
            run_loop_timeline(start, &excessive).unwrap_err(),
            LoopTimelineError::TooManySteps
        );
        assert_eq!(
            run_loop_timeline(start, &excessive[..128]).unwrap().len(),
            129
        );
        let half = held(MAX_LOOP_TIMELINE_DURATION_MS / 2, 0.0, 0.0);
        assert_eq!(
            run_loop_timeline(start, &[half, half]).unwrap()[2].elapsed_ms,
            86_400_000
        );
        assert_eq!(
            run_loop_timeline(start, &[half, half, held(1, 1.0, 1.0)]),
            Err(LoopTimelineError::DurationBudget { index: 2 })
        );
        assert_eq!(
            run_loop_timeline(start, &[held(1, 0.0, 0.0), held(u64::MAX, 0.0, 0.0)]),
            Err(LoopTimelineError::DurationBudget { index: 1 })
        );
    }
}
