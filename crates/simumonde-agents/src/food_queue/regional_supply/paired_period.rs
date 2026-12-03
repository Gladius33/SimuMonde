//! One timed Central/East posting over shared farm stock and actual debtor claims.
use super::{FARM_JUNCTION, MARKET_JUNCTION, MAX_ACCOUNT_VALUE, RegionalSupplyError};
mod disk;
#[cfg(feature = "behavior")]
mod historical_service;
#[cfg(feature = "behavior")]
pub use disk::PairedOpenEastRecruitmentStep;
#[cfg(feature = "behavior")]
pub use historical_service::{
    HistoricalFoodWait, HistoricalFoodWaits, PairedHistoricalServiceError,
};

use crate::{
    food_queue::{
        FoodError, FoodMarket, MarketBranch, PayrollRestockRequest, RestockReport,
        WholesaleSupplier, restock_batch_from_payroll,
    },
    road::RoadNetwork,
    wage::{
        Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
    },
};
pub use disk::{
    EastIdleWorkObservation, PairedCustomerFrame, PairedCustomerReport, PairedCustomerState,
    PairedFarmProduction, PairedIdleEastStep, PairedMarketFile, PairedMarketSnapshot,
    PairedPublicAid,
};

const PERIOD_SECONDS: u64 = 300;

pub struct PairedMarketAccounts<'a> {
    /// Entries are fixed Central then East, never two owners of the same
    /// cash. One shared wallet column and debtor-index own all liabilities.
    pub balances: &'a mut [FoodMarket; 2],
    pub debtors: &'a mut [PayrollSettlement; 2],
    pub supplier: &'a mut WholesaleSupplier,
    pub claims: &'a mut ClaimIndex,
    pub wallets: &'a mut [u16],
    pub assignments: &'a [Option<Firm>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairedMarketPolicy {
    pub farm_open: bool,
    pub central_open: bool,
    pub east_open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairedMarketPhase {
    pub last_period: u64,
    pub observed_through: u64,
    /// One paired posting owns this shortage counter:
    /// each blocked, eligible market contributes once at a committed period.
    pub blocked_periods: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedMarketStep {
    pub period_end: u64,
    pub freight_route: Vec<u8>,
    pub wages: [u64; 2],
    pub procurement: [RestockReport; 2],
}

/// Clock/shortage state of the paired cash stage. Work accrual, separate
/// customer queues, staff decisions and farm production are external.
/// The receiving World or file must persist phase, current posted accounts
/// and route closures together if it wants authoritative durable replay.
pub struct PairedMarketPeriod(PairedMarketPhase);

impl PairedMarketPeriod {
    pub fn from_phase(phase: PairedMarketPhase) -> Result<Self, RegionalSupplyError> {
        if phase
            .observed_through
            .checked_sub(phase.last_period)
            .is_none_or(|debt| debt >= PERIOD_SECONDS)
            || phase.blocked_periods > MAX_ACCOUNT_VALUE
        {
            return Err(bad_account());
        }
        Ok(Self(phase))
    }

    pub fn checkpoint(&self) -> PairedMarketPhase {
        self.0
    }

    /// Settle claims from the original debtor, then protect each remaining
    /// reserve as Central gets first access to the single supplier stock.
    /// The route is resolved from the live ownership graph. Mixed-policy
    /// catch-up needs successive due periods with their own real inputs.
    pub fn advance(
        &mut self,
        now_seconds: u64,
        roads: &RoadNetwork,
        policy: PairedMarketPolicy,
        accounts: PairedMarketAccounts<'_>,
    ) -> Result<Option<PairedMarketStep>, RegionalSupplyError> {
        self.advance_recruiting(now_seconds, roads, policy, accounts, None)
            .map(|(market, _)| market)
    }

    fn advance_recruiting(
        &mut self,
        now_seconds: u64,
        roads: &RoadNetwork,
        policy: PairedMarketPolicy,
        accounts: PairedMarketAccounts<'_>,
        potential_recruit: Option<usize>,
    ) -> Result<(Option<PairedMarketStep>, Option<usize>), RegionalSupplyError> {
        let PairedMarketAccounts {
            balances,
            debtors,
            supplier,
            claims,
            wallets,
            assignments,
        } = accounts;
        let branches = [MarketBranch::Central, MarketBranch::East];
        if now_seconds < self.0.observed_through || assignments.len() != wallets.len() {
            return Err(bad_account());
        }
        let elapsed = now_seconds - self.0.last_period;
        if elapsed >= 2 * PERIOD_SECONDS
            || branches
                .into_iter()
                .zip(balances.iter().zip(debtors.iter()))
                .any(|(branch, (market, payroll))| {
                    payroll.firm != branch.firm()
                        || payroll.account.cash != market.cash
                        || payroll.account.ledger_seq != market.ledger_seq
                        || !(2..=4).contains(&market.price)
                        || [market.cash, market.stock, market.ledger_seq, market.sales]
                            .into_iter()
                            .any(|value| value > MAX_ACCOUNT_VALUE)
                })
            || [supplier.cash, supplier.stock]
                .into_iter()
                .any(|value| value > MAX_ACCOUNT_VALUE)
        {
            return Err(bad_account());
        }
        claims.reserves(assignments).map_err(|_| bad_account())?;
        if elapsed < PERIOD_SECONDS {
            self.0.observed_through = now_seconds;
            return Ok((None, None));
        }

        let route = roads
            .path(FARM_JUNCTION, MARKET_JUNCTION)
            .map_err(RegionalSupplyError::Road)?;
        let mut next_claims = claims.clone();
        let mut next_wallets = wallets.to_vec();
        let mut next_debtors = *debtors;
        let mut next_balances = *balances;
        let mut next_supplier = *supplier;
        let wages = next_claims
            .settle_batch(&mut next_debtors, &mut next_wallets)
            .map_err(|_| bad_account())?
            .try_into()
            .map_err(|_| bad_account())?;
        let reserves = next_claims
            .reserves(assignments)
            .map_err(|_| bad_account())?;
        // Reserve-qualified recruitment occurs after East pays its old
        // arrears and before it buys freight. The added employee's six
        // units cannot be spent as supplier cash in this same period.
        let east = reserves.for_firm(Firm::EastMarket);
        let hired = potential_recruit.filter(|&slot| {
            policy.east_open
                && !next_debtors[1].liquidating
                && east.employees < 1000
                && next_debtors[1].account.cash.saturating_sub(east.reserve) >= 6
                && assignments.get(slot) == Some(&Some(Firm::Market))
        });
        for (market, debtor) in next_balances.iter_mut().zip(&next_debtors) {
            market.cash = debtor.account.cash;
            market.ledger_seq = debtor.account.ledger_seq;
        }
        let [central, east] = [policy.central_open, policy.east_open];
        let requests = std::array::from_fn::<_, 2, _>(|market| PayrollRestockRequest {
            market,
            branch: branches[market],
            open: policy.farm_open && [central, east][market] && !next_debtors[market].liquidating,
            connected: !route.is_empty(),
        });
        let procurement: [RestockReport; 2] = if let Some(slot) = hired {
            let central = next_balances[0]
                .restock_from_payroll(
                    &mut next_supplier,
                    &reserves,
                    MarketBranch::Central,
                    requests[0].open,
                    requests[0].connected,
                )
                .map_err(RegionalSupplyError::Account)?;
            let mut projected = assignments.to_vec();
            projected[slot] = Some(Firm::EastMarket);
            let projected = next_claims
                .reserves(&projected)
                .map_err(|_| bad_account())?;
            let east = next_balances[1]
                .restock_from_payroll(
                    &mut next_supplier,
                    &projected,
                    MarketBranch::East,
                    requests[1].open,
                    requests[1].connected,
                )
                .map_err(RegionalSupplyError::Account)?;
            [central, east]
        } else {
            restock_batch_from_payroll(&mut next_balances, &mut next_supplier, &reserves, &requests)
                .map_err(RegionalSupplyError::Account)?
                .try_into()
                .map_err(|_| bad_account())?
        };
        let blocked_periods = self.0.blocked_periods
            + procurement
                .iter()
                .filter(|report| report.blocked_demand != 0)
                .count() as u64;
        if blocked_periods > MAX_ACCOUNT_VALUE {
            return Err(RegionalSupplyError::CounterOverflow);
        }
        for (market, debtor) in next_balances.iter().zip(&mut next_debtors) {
            debtor.account.cash = market.cash;
            debtor.account.ledger_seq = market.ledger_seq;
        }

        let period_end = self.0.last_period + PERIOD_SECONDS;
        self.0 = PairedMarketPhase {
            last_period: period_end,
            observed_through: now_seconds,
            blocked_periods,
        };
        *balances = next_balances;
        *debtors = next_debtors;
        *supplier = next_supplier;
        *claims = next_claims;
        wallets.copy_from_slice(&next_wallets);
        Ok((
            Some(PairedMarketStep {
                period_end,
                freight_route: route,
                wages,
                procurement,
            }),
            hired,
        ))
    }
}

fn bad_account() -> RegionalSupplyError {
    RegionalSupplyError::Account(FoodError)
}

#[cfg(all(feature = "behavior", feature = "social"))]
pub use disk::{JointTravelFrontier, WaitingTravelFrontier};
