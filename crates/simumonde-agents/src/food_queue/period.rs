use super::{
    ClosedMarketWork, EastMarketStaffCycle, FoodError, FoodMarket, MarketAvailability,
    MarketBranch, MarketCashCycle, MarketOperatingState, MarketPayroll, MarketWorkReport,
    WholesaleSupplier,
};
use crate::wage::{
    Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarketPeriodPolicy {
    pub cash: MarketCashCycle,
    pub staffing: MarketOperatingState,
}

/// The staffing gate reads the East employer's working state separately
/// from the original debtor's optional closure columns.
pub struct TimedMarketPayroll<'a> {
    pub debtor: &'a mut PayrollSettlement,
    pub claims: &'a mut ClaimIndex,
    pub wallets: &'a mut [u16],
    pub assignments: &'a mut [Option<Firm>],
    pub east_work_seconds: &'a [f32],
    pub east_working: &'a [bool],
}

#[derive(Debug, Clone, PartialEq)]
pub struct MarketPeriodReport {
    pub released: Vec<usize>,
    pub market: MarketWorkReport,
}

impl FoodMarket {
    /// Apply one native 300-second market period: stage East staffing
    /// decisions from pre-close activity, then use the new assignments for
    /// reserves after work closure and payment. Commit the clock and staffing
    /// only when the cash/supplier transaction succeeds.
    ///
    /// The caller provides one period's policy and work snapshot. If multiple
    /// periods are due, replay them separately with their own inputs rather
    /// than silently reusing one snapshot. This is not the historical World.
    pub fn advance_market_period(
        &mut self,
        clock: &mut EastMarketStaffCycle,
        now_seconds: u64,
        supplier: &mut WholesaleSupplier,
        policy: MarketPeriodPolicy,
        payroll: TimedMarketPayroll<'_>,
        work: ClosedMarketWork<'_>,
    ) -> Result<Option<MarketPeriodReport>, FoodError> {
        let availability = match policy.cash.branch {
            MarketBranch::Central => policy.staffing.central,
            MarketBranch::East => policy.staffing.east,
        };
        if availability == MarketAvailability::Absent
            || policy.cash.open != (availability == MarketAvailability::Open)
            || payroll.assignments.len() != payroll.wallets.len()
        {
            return Err(FoodError);
        }

        let mut next_clock = *clock;
        let mut assignments = payroll.assignments.to_vec();
        let phase = next_clock.advance(
            now_seconds,
            policy.staffing,
            &mut assignments,
            payroll.east_work_seconds,
            payroll.east_working,
        )?;
        if phase.periods > 1 || phase.skipped_periods != 0 {
            return Err(FoodError);
        }
        if phase.periods == 0 {
            *clock = next_clock;
            return Ok(None);
        }

        let market = self.close_work_cash_cycle(
            supplier,
            policy.cash,
            MarketPayroll {
                debtor: payroll.debtor,
                claims: payroll.claims,
                wallets: payroll.wallets,
                assignments: &assignments,
            },
            work,
        )?;
        payroll.assignments.copy_from_slice(&assignments);
        *clock = next_clock;
        Ok(Some(MarketPeriodReport {
            released: phase.released,
            market,
        }))
    }
}
