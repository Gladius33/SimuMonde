//! Exact time units for the standalone simulation clock.
//!
//! These are integer milliseconds on a simulation timeline, not timestamps
//! from a wall clock or units of any physiological quantity.

use core::num::NonZeroU64;

/// Elapsed simulation time, starting at zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ElapsedMs(u64);

impl ElapsedMs {
    /// Start of the simulation timeline.
    pub const ZERO: Self = Self(0);

    /// Construct elapsed simulation time from exact milliseconds.
    #[must_use]
    pub const fn from_millis(millis: u64) -> Self {
        Self(millis)
    }

    /// Return the exact elapsed milliseconds.
    #[must_use]
    pub const fn as_millis(self) -> u64 {
        self.0
    }

    /// Advance by one positive step, returning `None` if it would overflow.
    #[must_use]
    pub const fn checked_advance(self, step: StepMs) -> Option<Self> {
        match self.0.checked_add(step.as_millis()) {
            Some(millis) => Some(Self(millis)),
            None => None,
        }
    }
}

/// A strictly positive duration for a single simulation step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StepMs(NonZeroU64);

impl StepMs {
    /// Construct a step from exact milliseconds, returning `None` for zero.
    #[must_use]
    pub const fn from_millis(millis: u64) -> Option<Self> {
        match NonZeroU64::new(millis) {
            Some(millis) => Some(Self(millis)),
            None => None,
        }
    }

    /// Return the exact step duration in milliseconds.
    #[must_use]
    pub const fn as_millis(self) -> u64 {
        self.0.get()
    }
}

#[cfg(test)]
mod tests {
    use super::{ElapsedMs, StepMs};

    #[test]
    fn zero_elapsed_is_valid_but_zero_step_is_not() {
        assert_eq!(ElapsedMs::default(), ElapsedMs::ZERO);
        assert_eq!(ElapsedMs::ZERO.as_millis(), 0);
        assert_eq!(StepMs::from_millis(0), None);
        assert_eq!(StepMs::from_millis(1).unwrap().as_millis(), 1);
    }

    #[test]
    fn multiple_steps_accumulate_exact_milliseconds() {
        let start = ElapsedMs::from_millis(13);
        let step = StepMs::from_millis(7).unwrap();
        let once = start.checked_advance(step).unwrap();
        let twice = once.checked_advance(step).unwrap();
        assert_eq!(start.as_millis(), 13);
        assert_eq!(once.as_millis(), 20);
        assert_eq!(twice.as_millis(), 27);
    }

    #[test]
    fn maximum_elapsed_is_reachable_but_never_wraps() {
        let one = StepMs::from_millis(1).unwrap();
        let max = ElapsedMs::from_millis(u64::MAX);
        assert_eq!(
            ElapsedMs::from_millis(u64::MAX - 1).checked_advance(one),
            Some(max)
        );
        assert_eq!(max.checked_advance(one), None);
        assert_eq!(
            ElapsedMs::ZERO.checked_advance(StepMs::from_millis(u64::MAX).unwrap()),
            Some(max)
        );
    }
}
