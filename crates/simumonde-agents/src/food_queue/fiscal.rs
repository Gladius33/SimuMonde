//! Daily tax on simulated firm surpluses. It protects indexed payroll and
//! operating cash, and never creates money.
mod cycle;
mod disk;
mod essential;
mod liquidation;
mod liquidation_disk;
mod public_budget;
#[cfg(feature = "navigation")]
mod regional_essential;
mod scheduled_checkpoint;
use super::{FoodError, MAX_ACCOUNT_VALUE};
use crate::wage::{Firm, claim_index::PayrollReserves};
pub use cycle::{
    FiscalCycle, FiscalCycleResult, FiscalEconomyAccounts, FiscalMarketAccount, FiscalOperating,
};
pub use disk::{FiscalFileError, FiscalWorldCheckpoint};
pub use essential::{
    EssentialAidBudget, EssentialArrearsAccount, EssentialFunding, EssentialPayrollPeriod,
    EssentialPayrollReport,
};
pub use liquidation::{LiquidationInventory, PublicLiquidationSettlement, PublicResidual};
pub use liquidation_disk::{PublicLiquidationCheckpoint, PublicLiquidationPayroll};
pub use public_budget::{PublicBudgetAccounts, PublicBudgetEpoch, PublicBudgetSnapshot};
#[cfg(feature = "navigation")]
pub use regional_essential::{
    RegionalEssentialAccounts, RegionalEssentialAdvance, RegionalEssentialCheckpoint,
    RegionalEssentialFile, RegionalEssentialStep, RegionalPublicBudgets, RegionalPublicPosting,
};
pub use scheduled_checkpoint::ScheduledFiscalCheckpoint;

const DAY_SECONDS: u64 = 86_400;
const OPERATING_BUFFER: u64 = 120;
const LEVY_DIVISOR: u64 = 20;
const FIRM_ORDER: [Firm; 4] = [Firm::Farm, Firm::Clinic, Firm::Market, Firm::EastMarket];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaxableFirm {
    pub firm: Firm,
    pub cash: u64,
    pub operating: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FiscalCheckpoint {
    pub assessed_day: u64,
    pub treasury: u64,
    pub revenue: u64,
    pub ledger_seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevyEntry {
    pub firm: Firm,
    pub amount: u64,
    pub sequence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DailyLevy {
    NotDue,
    /// An accounting ceiling prevented all transfers and leaves the day due.
    Deferred,
    Collected {
        total: u64,
        entries: Vec<LevyEntry>,
    },
}

#[derive(Clone)]
pub struct FiscalLedger(FiscalCheckpoint);

impl FiscalLedger {
    pub fn from_checkpoint(saved: FiscalCheckpoint, world_seconds: u64) -> Result<Self, FoodError> {
        if saved.assessed_day > world_seconds / DAY_SECONDS
            || [saved.treasury, saved.revenue, saved.ledger_seq]
                .into_iter()
                .any(|v| v > MAX_ACCOUNT_VALUE)
        {
            return Err(FoodError);
        }
        Ok(Self(saved))
    }

    /// For a confirmed historical save with no fiscal fields. Begin on the
    /// save's fiscal day without inventing back taxes or revenue.
    pub fn from_legacy_without_tax(
        treasury: u64,
        ledger_seq: u64,
        world_seconds: u64,
    ) -> Result<Self, FoodError> {
        Self::from_checkpoint(
            FiscalCheckpoint {
                assessed_day: world_seconds / DAY_SECONDS,
                treasury,
                revenue: 0,
                ledger_seq,
            },
            world_seconds,
        )
    }

    pub fn checkpoint(&self) -> FiscalCheckpoint {
        self.0
    }

    /// Assess one daily levy against the current balances, not each missed
    /// day. Callers supply the effective operating flags and payroll snapshot
    /// from the same world boundary. Returned ledger entries have stable
    /// employer order regardless of account ordering.
    pub fn assess(
        &mut self,
        assessed_seconds: u64,
        world_seconds: u64,
        firms: &mut [TaxableFirm],
        payroll: &PayrollReserves,
    ) -> Result<DailyLevy, FoodError> {
        let day = assessed_seconds / DAY_SECONDS;
        if assessed_seconds > world_seconds {
            return Err(FoodError);
        }
        let positions = validated_positions(firms)?;
        if day <= self.0.assessed_day {
            return Ok(DailyLevy::NotDue);
        }

        let mut staged = Vec::new();
        let mut total = 0;
        for slot in positions.into_iter().flatten() {
            let f = firms[slot];
            if !f.operating {
                continue;
            }
            let surplus = f
                .cash
                .saturating_sub(payroll.for_firm(f.firm).reserve)
                .saturating_sub(OPERATING_BUFFER);
            let amount = surplus / LEVY_DIVISOR;
            if amount != 0 {
                staged.push((slot, amount));
                total += amount;
            }
        }
        if self.0.treasury > MAX_ACCOUNT_VALUE - total
            || self.0.revenue > MAX_ACCOUNT_VALUE - total
            || self.0.ledger_seq > MAX_ACCOUNT_VALUE - staged.len() as u64
        {
            return Ok(DailyLevy::Deferred);
        }

        let mut entries = Vec::with_capacity(staged.len());
        for (slot, amount) in staged {
            firms[slot].cash -= amount;
            self.0.ledger_seq += 1;
            entries.push(LevyEntry {
                firm: firms[slot].firm,
                amount,
                sequence: self.0.ledger_seq,
            });
        }
        self.0.treasury += total;
        self.0.revenue += total;
        self.0.assessed_day = day;
        Ok(DailyLevy::Collected { total, entries })
    }
}

fn firm_code(firm: Firm) -> usize {
    match firm {
        Firm::Farm => 0,
        Firm::Clinic => 1,
        Firm::Market => 2,
        Firm::EastMarket => 3,
    }
}

fn validated_positions(
    firms: &[TaxableFirm],
) -> Result<[Option<usize>; FIRM_ORDER.len()], FoodError> {
    if firms.len() > FIRM_ORDER.len() {
        return Err(FoodError);
    }
    let mut positions = [None; FIRM_ORDER.len()];
    for (slot, firm) in firms.iter().enumerate() {
        let code = firm_code(firm.firm);
        if firm.cash > MAX_ACCOUNT_VALUE || positions[code].replace(slot).is_some() {
            return Err(FoodError);
        }
    }
    Ok(positions)
}
