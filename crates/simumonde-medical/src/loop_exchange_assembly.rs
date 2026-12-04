//! Transactional one-way coupling of two generic arithmetic subsystems.
//!
//! First solve the held two-store quantity loop. The quantity in location 0
//! then contributes to one effective tracer-exchange volume: baseline liters
//! plus that location's amount times a supplied conversion in L/unit. The
//! other exchange volume is held explicitly. The existing passive law proposes
//! and applies one conserved integer tracer transfer using these two held end
//! volumes for the interval. This split update is not a continuous coupled
//! solution. Tracer inventories never alter the driving quantity loop. All
//! quantities are fictional; no organism, real substance, or device is modeled.

use crate::{
    closed_hydraulic_loop::{ClosedLoop, ClosedLoopError},
    exchange_contract::{ExchangeError, ExchangeStores},
    passive_transfer::{PassiveTransferLaw, TransferLawError, TransferProposal},
    units::{ElapsedMs, StepMs},
};

/// Software bound for conversion from arbitrary quantity units to volume.
pub const MAX_LITERS_PER_UNIT: f64 = 1e6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldLoopExchange {
    pub duration: StepMs,
    pub drive_per_s: f64,
    pub return_per_s: f64,
    pub air_volume_l: f64,
    pub baseline_drive_volume_l: f64,
    /// Finite nonnegative mapping; zero holds the volume at its baseline.
    pub liters_per_unit: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoopExchangeError {
    ClockOverflow,
    InvalidAirVolume,
    InvalidBaselineVolume,
    InvalidVolumeLift,
    InvalidEffectiveVolume,
    Liquid(ClosedLoopError),
    Law(TransferLawError),
    Transfer(ExchangeError),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopExchangeFrame {
    pub elapsed_ms: u64,
    pub liquid_amounts: [f64; 2],
    pub effective_drive_volume_l: f64,
    pub tracer_stores: ExchangeStores,
    pub transfer: TransferProposal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopExchangeAssembly {
    liquid: ClosedLoop,
    tracers: ExchangeStores,
    elapsed: ElapsedMs,
}

impl LoopExchangeAssembly {
    /// Start a new assembly from explicit validated loop and exact inventories.
    pub const fn new(liquid: ClosedLoop, tracers: ExchangeStores) -> Self {
        Self {
            liquid,
            tracers,
            elapsed: ElapsedMs::ZERO,
        }
    }

    pub(crate) const fn checkpoint_parts(&self) -> (ClosedLoop, ExchangeStores, ElapsedMs) {
        (self.liquid, self.tracers, self.elapsed)
    }

    pub(crate) const fn from_checkpoint_parts(
        liquid: ClosedLoop,
        tracers: ExchangeStores,
        elapsed: ElapsedMs,
    ) -> Self {
        Self {
            liquid,
            tracers,
            elapsed,
        }
    }

    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed.as_millis()
    }

    pub const fn liquid_amounts(&self) -> [f64; 2] {
        self.liquid.amounts()
    }

    pub const fn tracer_stores(&self) -> ExchangeStores {
        self.tracers
    }

    /// Advance both components atomically, publishing nothing on any failure.
    pub fn advance(
        &mut self,
        input: HeldLoopExchange,
        law: PassiveTransferLaw,
    ) -> Result<LoopExchangeFrame, LoopExchangeError> {
        if !input.air_volume_l.is_finite() || input.air_volume_l <= 0.0 {
            return Err(LoopExchangeError::InvalidAirVolume);
        }
        if !input.baseline_drive_volume_l.is_finite() || input.baseline_drive_volume_l <= 0.0 {
            return Err(LoopExchangeError::InvalidBaselineVolume);
        }
        if !(0.0..=MAX_LITERS_PER_UNIT).contains(&input.liters_per_unit) {
            return Err(LoopExchangeError::InvalidVolumeLift);
        }
        let elapsed = self
            .elapsed
            .checked_advance(input.duration)
            .ok_or(LoopExchangeError::ClockOverflow)?;
        let liquid = self
            .liquid
            .advance(input.drive_per_s, input.return_per_s, input.duration)
            .map_err(LoopExchangeError::Liquid)?;
        let liquid_amounts = liquid.amounts();
        let effective_drive_volume_l =
            liquid_amounts[0].mul_add(input.liters_per_unit, input.baseline_drive_volume_l);
        if !effective_drive_volume_l.is_finite() || effective_drive_volume_l <= 0.0 {
            return Err(LoopExchangeError::InvalidEffectiveVolume);
        }
        let transfer = law
            .propose(
                self.tracers,
                input.air_volume_l,
                effective_drive_volume_l,
                input.duration,
            )
            .map_err(LoopExchangeError::Law)?;
        let tracers = self
            .tracers
            .transfer(transfer.direction, transfer.amount)
            .map_err(LoopExchangeError::Transfer)?;

        *self = Self {
            liquid,
            tracers,
            elapsed,
        };
        Ok(LoopExchangeFrame {
            elapsed_ms: elapsed.as_millis(),
            liquid_amounts,
            effective_drive_volume_l,
            tracer_stores: tracers,
            transfer,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchange_contract::{ExchangeDirection, Nanomoles};
    use core::f64::consts::LN_2;

    fn start() -> LoopExchangeAssembly {
        LoopExchangeAssembly::new(
            ClosedLoop::new([0.0, 2.0]).unwrap(),
            ExchangeStores::new(Nanomoles::new(50), Nanomoles::new(50)),
        )
    }

    fn input() -> HeldLoopExchange {
        HeldLoopExchange {
            duration: StepMs::from_millis(1000).unwrap(),
            drive_per_s: LN_2,
            return_per_s: 0.0,
            air_volume_l: 1.0,
            baseline_drive_volume_l: 1.0,
            liters_per_unit: 1.0,
        }
    }

    #[test]
    fn actual_orientation_moves_tracer_using_the_committed_drive_side_volume() {
        let law = PassiveTransferLaw::from_conductance(1.0).unwrap();
        let mut forward = start();
        let mut reverse = forward;
        let drive = input();
        let good = forward.advance(drive, law).unwrap();
        let other = reverse
            .advance(
                HeldLoopExchange {
                    drive_per_s: 0.0,
                    return_per_s: LN_2,
                    ..drive
                },
                law,
            )
            .unwrap();
        assert_eq!((good.elapsed_ms, other.elapsed_ms), (1000, 1000));
        assert_eq!(good.liquid_amounts, [1.0, 1.0]);
        assert_eq!(other.liquid_amounts, [0.0, 2.0]);
        assert_eq!(good.effective_drive_volume_l, 2.0);
        assert_eq!(other.effective_drive_volume_l, 1.0);
        // Equal initial inventories give the same concentration at equal
        // volumes. With 2:1, the law moves floor((100 * 2/3 - 50) *
        // (1 - exp(-1.5))) = 12 arbitrary nanomoles into the larger store.
        assert_eq!(good.transfer.direction, ExchangeDirection::AirToFluid);
        assert_eq!(good.transfer.amount.get(), 12);
        assert_eq!(other.transfer.amount.get(), 0);
        assert_eq!(
            (
                good.tracer_stores.air().get(),
                good.tracer_stores.fluid().get()
            ),
            (38, 62)
        );
        for (frame, model) in [(good, forward), (other, reverse)] {
            assert_eq!(frame.tracer_stores.total_nanomoles(), 100);
            assert_eq!(frame.elapsed_ms, model.elapsed_ms());
            assert_eq!(frame.liquid_amounts, model.liquid_amounts());
            assert_eq!(frame.tracer_stores, model.tracer_stores());
        }
    }

    #[test]
    fn zero_conductance_keeps_inventory_but_does_not_disable_liquid_motion() {
        let mut model = start();
        let original = model.tracer_stores();
        let off = PassiveTransferLaw::from_conductance(0.0).unwrap();
        let frame = model.advance(input(), off).unwrap();
        assert_eq!(frame.liquid_amounts, [1.0, 1.0]);
        assert_eq!(frame.transfer.amount.get(), 0);
        assert_eq!(frame.tracer_stores, original);
        let mut model = start();
        let on = PassiveTransferLaw::from_conductance(1.0).unwrap();
        let frame = model
            .advance(
                HeldLoopExchange {
                    liters_per_unit: 0.0,
                    ..input()
                },
                on,
            )
            .unwrap();
        assert_eq!(frame.liquid_amounts, [1.0, 1.0]);
        assert_eq!(frame.effective_drive_volume_l, 1.0);
        assert_eq!(frame.tracer_stores, original);
    }

    #[test]
    fn late_invalid_effective_volume_does_not_publish_staged_motion_or_time() {
        let mut model = start();
        let law = PassiveTransferLaw::from_conductance(1.0).unwrap();
        let first = model.advance(input(), law).unwrap();
        let before = model;
        let invalid = HeldLoopExchange {
            liters_per_unit: MAX_LITERS_PER_UNIT,
            ..input()
        };
        assert_eq!(
            model.advance(invalid, law),
            Err(LoopExchangeError::Law(TransferLawError::InvalidVolume))
        );
        assert_eq!(model, before);
        let retried = model.advance(input(), law).unwrap();
        assert_eq!(retried.elapsed_ms, 2000);
        assert!(retried.liquid_amounts[0] > first.liquid_amounts[0]);
        assert_eq!(retried.tracer_stores.total_nanomoles(), 100);
    }

    #[test]
    fn bounds_and_clock_overflow_do_not_modify_the_assembly() {
        let mut model = start();
        let law = PassiveTransferLaw::from_conductance(1.0).unwrap();
        let original = model;
        for (input, error) in [
            (
                HeldLoopExchange {
                    air_volume_l: 0.0,
                    ..input()
                },
                LoopExchangeError::InvalidAirVolume,
            ),
            (
                HeldLoopExchange {
                    baseline_drive_volume_l: f64::NAN,
                    ..input()
                },
                LoopExchangeError::InvalidBaselineVolume,
            ),
            (
                HeldLoopExchange {
                    liters_per_unit: -1.0,
                    ..input()
                },
                LoopExchangeError::InvalidVolumeLift,
            ),
            (
                HeldLoopExchange {
                    liters_per_unit: f64::INFINITY,
                    ..input()
                },
                LoopExchangeError::InvalidVolumeLift,
            ),
            (
                HeldLoopExchange {
                    drive_per_s: f64::INFINITY,
                    ..input()
                },
                LoopExchangeError::Liquid(ClosedLoopError::InvalidDrive),
            ),
        ] {
            assert_eq!(model.advance(input, law), Err(error));
            assert_eq!(model, original);
        }
        model.elapsed = ElapsedMs::from_millis(u64::MAX - 999);
        let before = model;
        assert_eq!(
            model.advance(input(), law),
            Err(LoopExchangeError::ClockOverflow)
        );
        assert_eq!(model, before);
    }
}
