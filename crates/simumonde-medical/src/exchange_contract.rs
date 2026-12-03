//! Typed, conserved transfer between fictional air-side and fluid-side stores.
//!
//! This boundary does not compute gas exchange from patient state. A later
//! explicit coupling supplies a proposed amount; both stores are advanced
//! together or neither is. Amounts are integer nanomoles, with no inference
//! about pressure, saturation or physiological adequacy.

/// A nonnegative material amount in integer nanomoles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Nanomoles(u64);

impl Nanomoles {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Direction of one explicitly proposed cross-boundary transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExchangeDirection {
    AirToFluid,
    FluidToAir,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExchangeError {
    InsufficientSource,
    ReceiverOverflow,
}

/// Independent air and fluid inventories for a single conserved substance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExchangeStores {
    air: Nanomoles,
    fluid: Nanomoles,
}

impl ExchangeStores {
    #[must_use]
    pub const fn new(air: Nanomoles, fluid: Nanomoles) -> Self {
        Self { air, fluid }
    }

    #[must_use]
    pub const fn air(self) -> Nanomoles {
        self.air
    }

    #[must_use]
    pub const fn fluid(self) -> Nanomoles {
        self.fluid
    }

    #[must_use]
    pub const fn total_nanomoles(self) -> u128 {
        self.air.get() as u128 + self.fluid.get() as u128
    }

    /// Return the next pair and keep the original pair available for rollback.
    pub fn transfer(
        self,
        direction: ExchangeDirection,
        amount: Nanomoles,
    ) -> Result<Self, ExchangeError> {
        let (source, receiver) = match direction {
            ExchangeDirection::AirToFluid => (self.air, self.fluid),
            ExchangeDirection::FluidToAir => (self.fluid, self.air),
        };
        let source = Nanomoles::new(
            source
                .get()
                .checked_sub(amount.get())
                .ok_or(ExchangeError::InsufficientSource)?,
        );
        let receiver = Nanomoles::new(
            receiver
                .get()
                .checked_add(amount.get())
                .ok_or(ExchangeError::ReceiverOverflow)?,
        );
        Ok(match direction {
            ExchangeDirection::AirToFluid => Self::new(source, receiver),
            ExchangeDirection::FluidToAir => Self::new(receiver, source),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{ExchangeDirection::*, *};

    const fn n(value: u64) -> Nanomoles {
        Nanomoles::new(value)
    }

    #[test]
    fn exact_conservation_and_reverse_transfer_at_full_width() {
        let before = ExchangeStores::new(n(u64::MAX), n(u64::MAX - 42));
        let next = before.transfer(AirToFluid, n(42)).unwrap();
        assert_eq!(next.air(), n(u64::MAX - 42));
        assert_eq!(next.fluid(), n(u64::MAX));
        assert_eq!(next.total_nanomoles(), before.total_nanomoles());
        assert_eq!(next.transfer(FluidToAir, n(42)), Ok(before));
    }

    #[test]
    fn rejects_an_overdraw_or_overflow_without_publishing_a_partial_store() {
        let original = ExchangeStores::new(n(1), n(u64::MAX));
        assert_eq!(
            original.transfer(AirToFluid, n(2)),
            Err(ExchangeError::InsufficientSource)
        );
        assert_eq!(
            original.transfer(AirToFluid, n(1)),
            Err(ExchangeError::ReceiverOverflow)
        );
        assert_eq!(original.air(), n(1));
        assert_eq!(original.fluid(), n(u64::MAX));
        assert_eq!(original.transfer(FluidToAir, n(0)), Ok(original));
    }
}
