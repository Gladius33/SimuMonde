use super::{
    FoodError, FoodMarket, MarketCashCycle, MarketCashReport, MarketPayroll, WholesaleSupplier,
};
use crate::wage::ClosedWorkAccrual;

/// Work columns supplied for the market's original employer, not reassignment.
pub struct ClosedMarketWork<'a> {
    pub credits: &'a mut [f32],
    pub remainders: &'a mut [f64],
    pub slots: &'a [usize],
}

#[derive(Debug, Clone, PartialEq)]
pub struct MarketWorkReport {
    pub closure: Vec<ClosedWorkAccrual>,
    pub cash: MarketCashReport,
}

impl FoodMarket {
    /// Native economic transaction: close selected credits into arrears,
    /// pay that debtor's wages, then restock if the market is open with the
    /// remaining payroll reserve protected. The closure request is explicit;
    /// this API does not infer a workplace closure from capacity or reproduce
    /// the order in the historical World.
    pub fn close_work_cash_cycle(
        &mut self,
        supplier: &mut WholesaleSupplier,
        cycle: MarketCashCycle,
        payroll: MarketPayroll<'_>,
        work: ClosedMarketWork<'_>,
    ) -> Result<MarketWorkReport, FoodError> {
        if work.credits.len() != payroll.wallets.len()
            || work.remainders.len() != payroll.wallets.len()
        {
            return Err(FoodError);
        }
        let mut credits = work.credits.to_vec();
        let mut remainders = work.remainders.to_vec();
        let (closure, cash) = self.payroll_cash_cycle_with(supplier, cycle, payroll, |claims| {
            claims
                .close_work(
                    cycle.branch.firm(),
                    &mut credits,
                    &mut remainders,
                    work.slots,
                )
                .map_err(|_| FoodError)
        })?;
        work.credits.copy_from_slice(&credits);
        work.remainders.copy_from_slice(&remainders);
        Ok(MarketWorkReport { closure, cash })
    }
}
