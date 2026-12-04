//! Analytic material exchange between two fictional well-mixed stores.
//!
//! With held volumes (L) and conductance K (L/s), the air inventory A in
//! nanomoles follows dA/dt = -K * (A/V_air - B/V_fluid). Total inventory
//! is conserved. Integrate analytically to the shared equilibrium and
//! round transfer magnitude down to whole nanomoles without overshoot.
//! Rounding can leave a residual below one nanomole per step, so exact
//! subdivision independence is not asserted. No hemoglobin, physiology
//! calibration, patient parameters or clinical use.

use crate::{
    exchange_contract::{ExchangeDirection, ExchangeStores, Nanomoles},
    units::StepMs,
};

const MAX_TOTAL_NMOL: u128 = 1_000_000_000_000;
const MIN_VOLUME_L: f64 = 1e-6;
const MAX_VOLUME_L: f64 = 1e6;
const MAX_CONDUCTANCE_L_PER_S: f64 = 1e6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferLawError {
    InvalidVolume,
    InvalidConductance,
    InventoryTooLarge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransferProposal {
    pub direction: ExchangeDirection,
    pub amount: Nanomoles,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassiveTransferLaw {
    conductance_l_per_s: f64,
}

impl PassiveTransferLaw {
    pub fn from_conductance(conductance_l_per_s: f64) -> Result<Self, TransferLawError> {
        if !(0.0..=MAX_CONDUCTANCE_L_PER_S).contains(&conductance_l_per_s) {
            return Err(TransferLawError::InvalidConductance);
        }
        Ok(Self {
            conductance_l_per_s,
        })
    }

    /// Compute one proposed transfer without mutating either store.
    pub fn propose(
        self,
        stores: ExchangeStores,
        air_volume_l: f64,
        fluid_volume_l: f64,
        step: StepMs,
    ) -> Result<TransferProposal, TransferLawError> {
        if ![air_volume_l, fluid_volume_l]
            .into_iter()
            .all(|v| (MIN_VOLUME_L..=MAX_VOLUME_L).contains(&v))
        {
            return Err(TransferLawError::InvalidVolume);
        }
        let total = stores.total_nanomoles();
        if total > MAX_TOTAL_NMOL {
            return Err(TransferLawError::InventoryTooLarge);
        }
        let equilibrium_air = total as f64 * (air_volume_l / (air_volume_l + fluid_volume_l));
        let difference = stores.air().get() as f64 - equilibrium_air;
        let rate = self.conductance_l_per_s * (air_volume_l.recip() + fluid_volume_l.recip());
        let seconds = step.as_millis() as f64 / 1000.0;
        let fraction = -(-rate * seconds).exp_m1();
        Ok(TransferProposal {
            direction: if difference >= 0.0 {
                ExchangeDirection::AirToFluid
            } else {
                ExchangeDirection::FluidToAir
            },
            amount: Nanomoles::new((difference.abs() * fraction).floor() as u64),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::LN_2;

    fn inventories(air: u64, fluid: u64) -> ExchangeStores {
        ExchangeStores::new(Nanomoles::new(air), Nanomoles::new(fluid))
    }

    fn seconds() -> StepMs {
        StepMs::from_millis(1000).unwrap()
    }

    #[test]
    fn held_equal_volume_half_life_and_signed_difference_match_analytic_bound() {
        let law = PassiveTransferLaw::from_conductance(LN_2 / 2.0).unwrap();
        for (start, direction) in [
            (inventories(21, 0), ExchangeDirection::AirToFluid),
            (inventories(0, 21), ExchangeDirection::FluidToAir),
        ] {
            // Difference to equilibrium: 10.5 nmol; half exchanged = 5.25.
            let p = law.propose(start, 1.0, 1.0, seconds()).unwrap();
            assert_eq!(p.amount.get(), 5);
            assert_eq!(p.direction, direction);
            assert_eq!(
                start
                    .transfer(p.direction, p.amount)
                    .unwrap()
                    .total_nanomoles(),
                start.total_nanomoles()
            );
        }
    }

    #[test]
    fn asymmetric_equilibrium_and_zero_conductance_stay_unchanged() {
        let law = PassiveTransferLaw::from_conductance(2.0).unwrap();
        let zero = PassiveTransferLaw::from_conductance(0.0).unwrap();
        assert_eq!(
            law.propose(inventories(6, 2), 3.0, 1.0, seconds())
                .unwrap()
                .amount
                .get(),
            0
        );
        assert_eq!(
            zero.propose(inventories(8, 0), 1.0, 1.0, seconds())
                .unwrap()
                .amount
                .get(),
            0
        );
    }

    #[test]
    fn rejects_nonfinite_volume_conductance_and_inventory_outside_exact_range() {
        assert_eq!(
            PassiveTransferLaw::from_conductance(f64::NAN),
            Err(TransferLawError::InvalidConductance)
        );
        let law = PassiveTransferLaw::from_conductance(1.0).unwrap();
        assert_eq!(
            law.propose(inventories(1, 2), 0.0, 1.0, seconds()),
            Err(TransferLawError::InvalidVolume)
        );
        assert_eq!(
            law.propose(inventories(u64::MAX, 1), 1.0, 1.0, seconds()),
            Err(TransferLawError::InventoryTooLarge)
        );
    }
}
