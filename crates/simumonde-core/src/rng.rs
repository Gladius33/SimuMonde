//! Historical simulation PRNG, not suitable for cryptography.

/// Xorshift32 with the exact legacy 13/17/5 transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyRng {
    state: u32,
}

impl LegacyRng {
    /// Legacy world construction maps zero to one.
    pub const fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { 1 } else { seed },
        }
    }

    /// Restore the exact serialized state, without seed normalization.
    pub const fn from_state(state: u32) -> Self {
        Self { state }
    }

    pub const fn state(&self) -> u32 {
        self.state
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut s = self.state;
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.state = s;
        s
    }

    /// Exact binary scaling to the half-open interval [0, 1).
    pub fn next_f64(&mut self) -> f64 {
        f64::from(self.next_u32()) / 4_294_967_296.0
    }
}

impl LegacyRng {
    /// Restore a canonical nonzero state from a frozen historical World.
    /// A zero state's historical implicit repair is deliberately not applied.
    pub const fn from_persisted_state(state: std::num::NonZeroU32) -> Self {
        Self::from_state(state.get())
    }
}

#[cfg(test)]
mod persisted_tests {
    use super::*;
    use std::num::NonZeroU32;

    #[test]
    fn exact_nonzero_legacy_stream_survives_split_reopen() {
        let mut a = LegacyRng::from_persisted_state(NonZeroU32::new(0xf012_3131).unwrap());
        for _ in 0..79 {
            a.next_u32();
        }
        let mut b = LegacyRng::from_persisted_state(NonZeroU32::new(a.state()).unwrap());
        for _ in 0..131 {
            assert_eq!(a.next_f64().to_bits(), b.next_f64().to_bits());
        }
    }
}
