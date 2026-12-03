//! Owned native snapshot of the market-period slice, not a World save.
mod disk;
use super::{
    ClosedMarketWork, EastMarketStaffCycle, FoodError, FoodMarket, MAX_ACCOUNT_VALUE, MarketBranch,
    MarketPeriodPolicy, MarketPeriodReport, TimedMarketPayroll, WholesaleSupplier,
};
use crate::MAX_AGENTS;
use crate::wage::{
    Firm,
    claim_index::{ClaimIndex, IndexedClaim, PayrollSettlement},
};
pub use disk::MarketCheckpointFileError;

/// State required by the market-period transition. Policy and selected
/// closure slots are future inputs rather than persisted state.
#[derive(Debug, Clone, PartialEq)]
pub struct MarketPeriodState {
    pub branch: MarketBranch,
    pub clock: EastMarketStaffCycle,
    pub market: FoodMarket,
    pub supplier: WholesaleSupplier,
    pub debtor: PayrollSettlement,
    pub wallets: Vec<u16>,
    pub assignments: Vec<Option<Firm>>,
    pub east_work_seconds: Vec<f32>,
    pub east_working: Vec<bool>,
    pub credits: Vec<f32>,
    pub remainders: Vec<f64>,
}

/// Typed capture of one market, its supplier, common wallets/claims and
/// staffing inputs. Other firms' debts are retained, but their independent
/// accounts and systems outside this market-period slice are not saved.
#[derive(Debug, Clone, PartialEq)]
pub struct MarketPeriodCheckpoint {
    pub state: MarketPeriodState,
    pub claims: Vec<IndexedClaim>,
}

pub struct MarketPeriodRuntime {
    state: MarketPeriodState,
    claims: ClaimIndex,
}

impl MarketPeriodRuntime {
    /// Build a fresh owner, deriving claim totals from rows. No indexes are
    /// accepted from snapshots.
    pub fn from_checkpoint(checkpoint: MarketPeriodCheckpoint) -> Result<Self, FoodError> {
        let state = checkpoint.state;
        let population = state.wallets.len();
        if !(1..=MAX_AGENTS).contains(&population)
            || state.debtor.firm != state.branch.firm()
            || state.debtor.account.cash != state.market.cash
            || state.debtor.account.ledger_seq != state.market.ledger_seq
            || state.debtor.account.cursor >= population
            || [
                state.market.cash,
                state.market.stock,
                state.market.ledger_seq,
                state.market.sales,
                state.supplier.cash,
                state.supplier.stock,
                state.debtor.account.wages_paid,
            ]
            .into_iter()
            .any(|value| value > MAX_ACCOUNT_VALUE)
            || [
                state.assignments.len(),
                state.east_work_seconds.len(),
                state.east_working.len(),
                state.credits.len(),
                state.remainders.len(),
            ]
            .into_iter()
            .any(|n| n != population)
            || state
                .east_work_seconds
                .iter()
                .any(|v| !v.is_finite() || *v < 0.0)
            || state.credits.iter().any(|v| !(0.0..=87_600.0).contains(v))
            || state.remainders.iter().any(|v| !(0.0..400.0).contains(v))
        {
            return Err(FoodError);
        }

        let mut claims = ClaimIndex::new(population).map_err(|_| FoodError)?;
        claims.restore(&checkpoint.claims).map_err(|_| FoodError)?;
        Ok(Self { state, claims })
    }

    pub fn checkpoint(&self) -> MarketPeriodCheckpoint {
        MarketPeriodCheckpoint {
            state: self.state.clone(),
            claims: self.claims.snapshot().collect(),
        }
    }

    #[cfg(feature = "legacy-full")]
    pub(crate) fn sync_household_sale(&mut self, market: FoodMarket, wallets: &[u16]) {
        self.state.market = market;
        self.state.debtor.account.cash = market.cash;
        self.state.debtor.account.ledger_seq = market.ledger_seq;
        self.state.wallets.copy_from_slice(wallets);
    }

    /// Restore the same market branch and population without replacing any
    /// live state until the whole candidate is validated.
    pub fn restore(&mut self, checkpoint: MarketPeriodCheckpoint) -> Result<(), FoodError> {
        if checkpoint.state.branch != self.state.branch
            || checkpoint.state.wallets.len() != self.state.wallets.len()
        {
            return Err(FoodError);
        }
        let candidate = Self::from_checkpoint(checkpoint)?;
        *self = candidate;
        Ok(())
    }

    /// Advance the real staffing/closure/payroll/supplier transition from
    /// the captured phase, with the next period's explicit external policy.
    pub fn advance(
        &mut self,
        now_seconds: u64,
        policy: MarketPeriodPolicy,
        closing_slots: &[usize],
    ) -> Result<Option<MarketPeriodReport>, FoodError> {
        if policy.cash.branch != self.state.branch {
            return Err(FoodError);
        }
        let state = &mut self.state;
        state.market.advance_market_period(
            &mut state.clock,
            now_seconds,
            &mut state.supplier,
            policy,
            TimedMarketPayroll {
                debtor: &mut state.debtor,
                claims: &mut self.claims,
                wallets: &mut state.wallets,
                assignments: &mut state.assignments,
                east_work_seconds: &state.east_work_seconds,
                east_working: &state.east_working,
            },
            ClosedMarketWork {
                credits: &mut state.credits,
                remainders: &mut state.remainders,
                slots: closing_slots,
            },
        )
    }
}
