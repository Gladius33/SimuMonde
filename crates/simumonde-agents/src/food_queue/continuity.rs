use super::{
    FoodError, FoodMarket, MAX_ACCOUNT_VALUE, MarketBranch, RestockReport, WholesaleSupplier,
};
use crate::wage::{Firm, claim_index::PayrollReserves};

const RESCUE_BUDGET: u64 = 120;
const TREASURY_FLOOR: u64 = 120;
const OPENING_MINIMUM: u64 = 20;
const RESTART_MARGIN: u64 = 6;

/// Explicit local policy inputs; administrative closure differs from an
/// economic suspension. A route is resolved by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodContinuityPolicy {
    pub central_suspended: bool,
    pub central_administratively_open: bool,
    pub east_administratively_open: bool,
    pub farm_open: bool,
    pub connected: bool,
}

/// Typed native checkpoint of just the public reserve and alternate market.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodContinuityState {
    pub treasury: u64,
    pub rescue_spent: u64,
    pub public_ledger_seq: u64,
    pub east: Option<FoodMarket>,
    pub east_suspended: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodRescue {
    Opened { capital: u64 },
    Restarted { capital: u64 },
}

pub struct FoodContinuity(FoodContinuityState);

impl FoodContinuity {
    pub fn from_checkpoint(state: FoodContinuityState) -> Result<Self, FoodError> {
        if state.treasury > MAX_ACCOUNT_VALUE
            || state.public_ledger_seq > MAX_ACCOUNT_VALUE
            || state.rescue_spent > RESCUE_BUDGET
            || (state.east.is_none() && state.east_suspended)
            || state.east.is_some_and(|market| {
                !(2..=4).contains(&market.price)
                    || [market.cash, market.stock, market.ledger_seq, market.sales]
                        .into_iter()
                        .any(|v| v > MAX_ACCOUNT_VALUE)
            })
        {
            return Err(FoodError);
        }
        Ok(Self(state))
    }

    pub fn checkpoint(&self) -> FoodContinuityState {
        self.0
    }

    /// Fund either a new alternative or exactly enough for a restart.
    /// No partial restart is allowed, and all caps, routes and administrative
    /// gates are checked before moving any money.
    pub fn fund(
        &mut self,
        policy: FoodContinuityPolicy,
        supplier: &WholesaleSupplier,
        reserves: &PayrollReserves,
    ) -> Result<Option<FoodRescue>, FoodError> {
        let state = &mut self.0;
        if supplier.stock > MAX_ACCOUNT_VALUE || supplier.cash > MAX_ACCOUNT_VALUE {
            return Err(FoodError);
        }
        if !policy.central_suspended
            || !policy.central_administratively_open
            || !policy.east_administratively_open
            || !policy.farm_open
            || !policy.connected
            || supplier.stock == 0
            || state.public_ledger_seq == MAX_ACCOUNT_VALUE
        {
            return Ok(None);
        }
        let available =
            (RESCUE_BUDGET - state.rescue_spent).min(state.treasury.saturating_sub(TREASURY_FLOOR));
        let rescue = match state.east {
            None if available >= OPENING_MINIMUM => {
                state.east = Some(FoodMarket {
                    cash: available,
                    stock: 0,
                    price: 2,
                    ledger_seq: 0,
                    sales: 0,
                });
                FoodRescue::Opened { capital: available }
            }
            Some(market) if state.east_suspended => {
                let target = reserves.for_firm(Firm::EastMarket).reserve + RESTART_MARGIN;
                let needed = target.saturating_sub(market.cash);
                if needed == 0 || needed > available || target > MAX_ACCOUNT_VALUE {
                    return Ok(None);
                }
                state.east = Some(FoodMarket {
                    cash: target,
                    ..market
                });
                state.east_suspended = false;
                FoodRescue::Restarted { capital: needed }
            }
            _ => return Ok(None),
        };
        let capital = match rescue {
            FoodRescue::Opened { capital } | FoodRescue::Restarted { capital } => capital,
        };
        state.treasury -= capital;
        state.rescue_spent += capital;
        state.public_ledger_seq += 1;
        Ok(Some(rescue))
    }

    /// Run real wholesale procurement for the funded alternative. The
    /// supplier receives cash, and wage provision remains protected.
    pub fn restock_east(
        &mut self,
        policy: FoodContinuityPolicy,
        supplier: &mut WholesaleSupplier,
        reserves: &PayrollReserves,
    ) -> Result<Option<RestockReport>, FoodError> {
        self.0
            .east
            .as_mut()
            .map(|market| {
                market.restock_from_payroll(
                    supplier,
                    reserves,
                    MarketBranch::East,
                    policy.east_administratively_open && !self.0.east_suspended,
                    policy.farm_open && policy.connected,
                )
            })
            .transpose()
    }
}
