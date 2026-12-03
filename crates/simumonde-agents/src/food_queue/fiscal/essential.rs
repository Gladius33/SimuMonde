//! Earmarked simulated funding for essential employers' booked arrears.
mod checkpoint;
use super::{FiscalLedger, FoodError, MAX_ACCOUNT_VALUE};
use crate::wage::{
    Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
};

const PER_FIRM_CAP: u64 = 120;
const TREASURY_FLOOR: u64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EssentialAidBudget {
    spent: [u64; 2],
}

impl EssentialAidBudget {
    /// Capture the allowances already consumed by Farm and Clinic during
    /// the current budget period. The budget clock is external here.
    pub fn from_spent(farm: u64, clinic: u64) -> Result<Self, FoodError> {
        if farm > PER_FIRM_CAP || clinic > PER_FIRM_CAP {
            return Err(FoodError);
        }
        Ok(Self {
            spent: [farm, clinic],
        })
    }

    pub fn spent(&self) -> [u64; 2] {
        self.spent
    }
}

pub struct EssentialArrearsAccount<'a> {
    /// Authoritative cash account for the original debtor, not a balance
    /// copied into an independent task.
    pub payroll: &'a mut PayrollSettlement,
    pub open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EssentialFunding {
    pub firm: Firm,
    pub amount: u64,
    pub sequence: u64,
}

impl FiscalLedger {
    /// Top up active Farm and Clinic cash against their actual indexed
    /// past-due wages only. The farm has deterministic precedence when
    /// treasury liquidity is scarce. These transfers do not mark any claim
    /// paid and never add to public tax revenue; standard payroll settles
    /// from these accounts later. Invalid parties or a late ledger ceiling
    /// reject the whole native batch.
    pub fn fund_essential_arrears(
        &mut self,
        budget: &mut EssentialAidBudget,
        claims: &ClaimIndex,
        farm: EssentialArrearsAccount<'_>,
        clinic: EssentialArrearsAccount<'_>,
    ) -> Result<Vec<EssentialFunding>, FoodError> {
        if farm.payroll.firm != Firm::Farm || clinic.payroll.firm != Firm::Clinic {
            return Err(FoodError);
        }

        let mut public = self.0;
        let mut next = *budget;
        let mut entries = Vec::new();
        let mut cash = [0; 2];
        for (i, account) in [&farm, &clinic].into_iter().enumerate() {
            let party = &*account.payroll;
            let firm = party.firm;
            cash[i] = party.account.cash;
            if cash[i] > MAX_ACCOUNT_VALUE {
                return Err(FoodError);
            }
            if !account.open || party.liquidating {
                continue;
            }

            let amount = (PER_FIRM_CAP - next.spent[i])
                .min(public.treasury.saturating_sub(TREASURY_FLOOR))
                .min(claims.total(firm).saturating_sub(cash[i]));
            if amount != 0 {
                let sequence = public.ledger_seq + 1;
                if sequence > MAX_ACCOUNT_VALUE {
                    return Err(FoodError);
                }
                // The shortfall bound ensures the topped-up cash is at most
                // the capped claim amount even for a saturated claim index.
                cash[i] += amount;
                public.treasury -= amount;
                public.ledger_seq = sequence;
                next.spent[i] += amount;
                entries.push(EssentialFunding {
                    firm,
                    amount,
                    sequence,
                });
            }
        }

        self.0 = public;
        *budget = next;
        farm.payroll.account.cash = cash[0];
        clinic.payroll.account.cash = cash[1];
        Ok(entries)
    }
}

/// Only the Farm/Clinic appropriation epoch. Food aid and market rescue
/// have separate owners, and this is not a World or scheduler checkpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EssentialPayrollPeriod {
    day: u64,
    budget: EssentialAidBudget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EssentialPayrollReport {
    pub renewed: bool,
    pub funding: Vec<EssentialFunding>,
    /// Stable Farm, Clinic order; uses the original debtor, not today's job.
    pub wages: [u64; 2],
}

impl EssentialPayrollPeriod {
    pub fn from_snapshot(
        day: u64,
        budget: EssentialAidBudget,
        world_seconds: u64,
    ) -> Result<Self, FoodError> {
        if day > world_seconds / super::DAY_SECONDS {
            return Err(FoodError);
        }
        Ok(Self { day, budget })
    }

    pub fn snapshot(&self) -> (u64, EssentialAidBudget) {
        (self.day, self.budget)
    }

    /// Renew the two envelopes on an observed day crossing (no carryover),
    /// fund eligible arrears, then pay using the existing fair indexed payroll.
    /// Closed or liquidating firms retain their obligations. Valid funding
    /// that cannot be paid yet remains with the debtor, never the wallet.
    pub fn advance(
        &mut self,
        world_seconds: u64,
        fiscal: &mut FiscalLedger,
        farm: EssentialArrearsAccount<'_>,
        clinic: EssentialArrearsAccount<'_>,
        claims: &mut ClaimIndex,
        wallets: &mut [u16],
    ) -> Result<EssentialPayrollReport, FoodError> {
        let stamp = world_seconds / super::DAY_SECONDS;
        if stamp < self.day {
            return Err(FoodError);
        }
        let renewed = stamp != self.day;
        let mut budget = if renewed {
            EssentialAidBudget::from_spent(0, 0)?
        } else {
            self.budget
        };
        let mut ledger = fiscal.clone();
        let [mut farm_actor, mut clinic_actor] = [*farm.payroll, *clinic.payroll];
        let funding = ledger.fund_essential_arrears(
            &mut budget,
            claims,
            EssentialArrearsAccount {
                payroll: &mut farm_actor,
                open: farm.open,
            },
            EssentialArrearsAccount {
                payroll: &mut clinic_actor,
                open: clinic.open,
            },
        )?;
        let mut actors = [farm_actor, clinic_actor];
        actors[0].liquidating |= !farm.open;
        actors[1].liquidating |= !clinic.open;

        // settle_batch is itself staged, including all shared wallet changes.
        // It is the only remaining fallible phase and commits nothing on error.
        let wages = claims
            .settle_batch(&mut actors, wallets)
            .map_err(|_| FoodError)?;
        *fiscal = ledger;
        farm.payroll.account = actors[0].account;
        clinic.payroll.account = actors[1].account;
        *self = Self { day: stamp, budget };

        Ok(EssentialPayrollReport {
            renewed,
            funding,
            wages: [wages[0], wages[1]],
        })
    }
}
