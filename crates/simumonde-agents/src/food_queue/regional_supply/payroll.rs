use super::{MAX_ACCOUNT_VALUE, RegionalSupply, RegionalSupplyError, SupplierTransfer};
use crate::food_queue::{
    FoodError, MarketCashCycle, MarketOperatingState, MarketPeriodPolicy, MarketPeriodReport,
    MarketPeriodRuntime,
};

/// Availability of the receiving market, with the farm assumed operational.
/// Route connectivity is resolved by the corridor, never passed by callers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionalPayrollPolicy {
    pub market_open: bool,
    pub staffing: MarketOperatingState,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegionalPayrollStep {
    pub route: Vec<u8>,
    pub period: MarketPeriodReport,
    pub blocked_periods: u64,
    pub transfer: Option<SupplierTransfer>,
}

impl RegionalSupply {
    /// Stage one actual time-driven market period (staffing, closure,
    /// wages, and shipment) against the current freight graph. Procurement
    /// occurs only inside the market runtime; this corridor publishes its
    /// matching account views and scarcity counter with that same result.
    ///
    /// The caller serializes access to both owners. Their existing account
    /// views must agree. No whole World or on-disk joint commit is implied.
    pub fn advance_linked_payroll(
        &mut self,
        runtime: &mut MarketPeriodRuntime,
        now_seconds: u64,
        policy: RegionalPayrollPolicy,
        closing_slots: &[usize],
    ) -> Result<Option<RegionalPayrollStep>, RegionalSupplyError> {
        let checkpoint = runtime.checkpoint();
        if checkpoint.state.branch != self.branch
            || checkpoint.state.market != self.market
            || checkpoint.state.supplier != self.farm
        {
            return Err(RegionalSupplyError::Account(FoodError));
        }
        let route = self.supply_route()?;
        let mut next = MarketPeriodRuntime::from_checkpoint(checkpoint)
            .map_err(RegionalSupplyError::Account)?;
        let market = next
            .advance(
                now_seconds,
                MarketPeriodPolicy {
                    cash: MarketCashCycle {
                        branch: self.branch,
                        open: policy.market_open,
                        connected: !route.is_empty(),
                    },
                    staffing: policy.staffing,
                },
                closing_slots,
            )
            .map_err(RegionalSupplyError::Account)?;
        let Some(period) = market else {
            // Carry forward the authoritative observation time between periods.
            *runtime = next;
            return Ok(None);
        };
        let report = period.market.cash.procurement;
        let blocked_periods = self.blocked_periods + u64::from(report.blocked_demand > 0);
        if blocked_periods > MAX_ACCOUNT_VALUE {
            return Err(RegionalSupplyError::CounterOverflow);
        }
        let committed = next.checkpoint().state;
        let transfer = (report.quantity != 0).then_some(SupplierTransfer {
            market: self.branch,
            amount: report.quantity,
            sequence: committed.market.ledger_seq,
        });

        self.market = committed.market;
        self.farm = committed.supplier;
        self.blocked_periods = blocked_periods;
        *runtime = next;
        Ok(Some(RegionalPayrollStep {
            route,
            period,
            blocked_periods,
            transfer,
        }))
    }
}
