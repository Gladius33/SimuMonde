use super::{DailyLevy, FiscalLedger, FoodError, LevyEntry, TaxableFirm, validated_positions};
use crate::food_queue::{FoodMarket, WholesaleSupplier};
use crate::wage::{
    Firm,
    claim_index::{PayrollReserves, PayrollSettlement},
};

const PERIOD_SECONDS: u64 = 300;
const MAX_CATCH_UP: u64 = 64;

/// Market and payroll views mirror one balance. Public levy sequence numbers
/// are returned separately, so a tax transfer never pretends to be a sale or
/// a payroll transaction on the market's local sequence.
pub struct FiscalMarketAccount<'a> {
    pub market: &'a mut FoodMarket,
    pub payroll: &'a mut PayrollSettlement,
}

/// Live money owners for the fiscal stage. The supplier's cash represents
/// the farm; stock and all non-cash state stay untouched.
pub struct FiscalEconomyAccounts<'a> {
    pub farm: &'a mut WholesaleSupplier,
    pub clinic_cash: &'a mut u64,
    pub central: FiscalMarketAccount<'a>,
    pub east: Option<FiscalMarketAccount<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FiscalOperating {
    pub farm: bool,
    pub clinic: bool,
    pub central: bool,
    pub east: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FiscalCycleResult {
    Deferred {
        period_end: u64,
    },
    Advanced {
        periods: u32,
        skipped_periods: u64,
        entries: Vec<LevyEntry>,
    },
}

/// The clocked fiscal stage of a 300-second native economy, not the full
/// World economy. Other stages own their operational expenses and timing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FiscalCycle {
    last_period: u64,
    observed_through: u64,
}

impl FiscalCycle {
    pub fn new(start_seconds: u64) -> Self {
        Self {
            last_period: start_seconds,
            observed_through: start_seconds,
        }
    }

    pub fn last_period(&self) -> u64 {
        self.last_period
    }

    pub(super) fn phase(&self) -> (u64, u64) {
        (self.last_period, self.observed_through)
    }

    pub(super) fn from_phase(last_period: u64, observed_through: u64) -> Result<Self, FoodError> {
        if observed_through.checked_sub(last_period).ok_or(FoodError)? >= PERIOD_SECONDS {
            return Err(FoodError);
        }
        Ok(Self {
            last_period,
            observed_through,
        })
    }

    /// Advance over complete periods, with a bounded catch-up. The supplied
    /// operating flags and payroll reserves apply throughout this call.
    /// Amounts are moved to the real treasury and both cash mirrors only if
    /// every due assessment succeeds. A deferred attempt consumes no clock
    /// or accounting state, permitting correction and retry.
    pub fn advance(
        &mut self,
        now_seconds: u64,
        ledger: &mut FiscalLedger,
        accounts: FiscalEconomyAccounts<'_>,
        operating: FiscalOperating,
        reserves: &PayrollReserves,
    ) -> Result<FiscalCycleResult, FoodError> {
        if now_seconds < self.observed_through {
            return Err(FoodError);
        }
        let mut firms = vec![
            TaxableFirm {
                firm: Firm::Farm,
                cash: accounts.farm.cash,
                operating: operating.farm,
            },
            TaxableFirm {
                firm: Firm::Clinic,
                cash: *accounts.clinic_cash,
                operating: operating.clinic,
            },
            linked_firm(&accounts.central, Firm::Market, operating.central)?,
        ];
        if let Some(east) = &accounts.east {
            firms.push(linked_firm(east, Firm::EastMarket, operating.east)?);
        }
        let result = self.advance_firms(now_seconds, ledger, &mut firms, reserves)?;
        if matches!(result, FiscalCycleResult::Advanced { .. }) {
            accounts.farm.cash = firms[0].cash;
            *accounts.clinic_cash = firms[1].cash;
            write_cash(accounts.central, firms[2].cash);
            if let Some(east) = accounts.east {
                write_cash(east, firms[3].cash);
            }
        }
        Ok(result)
    }

    pub(super) fn advance_firms(
        &mut self,
        now_seconds: u64,
        ledger: &mut FiscalLedger,
        firms: &mut [TaxableFirm],
        reserves: &PayrollReserves,
    ) -> Result<FiscalCycleResult, FoodError> {
        if now_seconds < self.observed_through {
            return Err(FoodError);
        }
        validated_positions(firms)?;
        let mut staged = firms.to_vec();
        let due = (now_seconds - self.last_period) / PERIOD_SECONDS;
        let periods = due.min(MAX_CATCH_UP);
        let skipped_periods = due - periods;
        let mut next = FiscalLedger::from_checkpoint(ledger.checkpoint(), now_seconds)?;
        let mut entries = Vec::new();
        for boundary in 1..=periods {
            let time = self.last_period + boundary * PERIOD_SECONDS;
            match next.assess(time, now_seconds, &mut staged, reserves)? {
                DailyLevy::NotDue => {}
                DailyLevy::Deferred => return Ok(FiscalCycleResult::Deferred { period_end: time }),
                DailyLevy::Collected {
                    entries: assessed, ..
                } => entries.extend(assessed),
            }
        }

        firms.copy_from_slice(&staged);
        *ledger = next;
        self.last_period = if skipped_periods > 0 {
            now_seconds
        } else {
            self.last_period + periods * PERIOD_SECONDS
        };
        self.observed_through = now_seconds;
        Ok(FiscalCycleResult::Advanced {
            periods: periods as u32,
            skipped_periods,
            entries,
        })
    }
}

fn linked_firm(
    account: &FiscalMarketAccount<'_>,
    firm: Firm,
    operating: bool,
) -> Result<TaxableFirm, FoodError> {
    if account.payroll.firm != firm
        || account.payroll.account.cash != account.market.cash
        || account.payroll.account.ledger_seq != account.market.ledger_seq
    {
        return Err(FoodError);
    }
    Ok(TaxableFirm {
        firm,
        cash: account.market.cash,
        operating,
    })
}

fn write_cash(account: FiscalMarketAccount<'_>, cash: u64) {
    account.market.cash = cash;
    account.payroll.account.cash = cash;
}
