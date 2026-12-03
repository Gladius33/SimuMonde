//! Sparse debt ownership, independent of a worker's current employer.
mod liquidation;
use super::{ArrearsAccount, ArrearsClaim, ClosedWorkAccrual, Firm, MAX_SAFE, stage_closed_work};
use crate::{MAX_AGENTS, work::WorkError};
pub use liquidation::{
    ClosedPayrollWork, FinalPayrollPlan, FinalPayrollRow, LiquidationCashPlan, LiquidationPayment,
};
use std::collections::{BTreeMap, btree_map::Entry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexedClaim {
    pub firm: Firm,
    pub slot: usize,
    pub due: u64,
}

/// One debtor's account and eligibility for indexed payroll settlement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayrollSettlement {
    pub firm: Firm,
    pub account: ArrearsAccount,
    pub liquidating: bool,
}

const FIRMS: [Firm; 4] = [Firm::Farm, Firm::Clinic, Firm::Market, Firm::EastMarket];

const fn index(firm: Firm) -> usize {
    match firm {
        Firm::Farm => 0,
        Firm::Clinic => 1,
        Firm::Market => 2,
        Firm::EastMarket => 3,
    }
}

#[derive(Clone)]
pub struct ClaimIndex {
    population: usize,
    claims: [BTreeMap<usize, u64>; FIRMS.len()],
    totals: [u128; FIRMS.len()],
}

impl ClaimIndex {
    pub fn new(population: usize) -> Result<Self, WorkError> {
        if !(1..=MAX_AGENTS).contains(&population) {
            return Err(WorkError);
        }
        Ok(Self {
            population,
            claims: std::array::from_fn(|_| BTreeMap::new()),
            totals: [0; FIRMS.len()],
        })
    }

    pub fn claim(&self, firm: Firm, slot: usize) -> Option<u64> {
        self.claims[index(firm)].get(&slot).copied()
    }

    /// The uncapped sum, retained even when the displayed total saturates.
    pub fn exact_total(&self, firm: Firm) -> u128 {
        self.totals[index(firm)]
    }

    /// The historical safe-integer projection; never use it to update debts.
    pub fn total(&self, firm: Firm) -> u64 {
        self.exact_total(firm).min(MAX_SAFE.into()) as u64
    }

    /// Replace a debtor's claim for one slot, or remove it when fully paid.
    /// Invalid inputs leave both the claim and running total intact.
    pub fn set(&mut self, firm: Firm, slot: usize, due: u64) -> Result<(), WorkError> {
        if slot >= self.population || due > MAX_SAFE {
            return Err(WorkError);
        }
        self.set_validated(firm, slot, due);
        Ok(())
    }

    fn set_validated(&mut self, firm: Firm, slot: usize, due: u64) {
        let i = index(firm);
        let previous = if due == 0 {
            self.claims[i].remove(&slot)
        } else {
            self.claims[i].insert(slot, due)
        };
        self.totals[i] = self.totals[i] - u128::from(previous.unwrap_or(0)) + u128::from(due);
    }

    /// Close selected work directly into the original employer's indexed
    /// liabilities, without paying cash. Supply this debtor's remainder
    /// column, independent of employees' current assignments. A later
    /// settlement consumes these same indexed debts. Invalid data leaves
    /// the work, remainders, and all firms' liabilities unchanged.
    pub fn close_work(
        &mut self,
        firm: Firm,
        credits: &mut [f32],
        debtor_remainders: &mut [f64],
        slots: &[usize],
    ) -> Result<Vec<ClosedWorkAccrual>, WorkError> {
        if credits.len() != self.population {
            return Err(WorkError);
        }
        let staged = stage_closed_work(credits, debtor_remainders, slots, |slot| {
            self.claim(firm, slot).unwrap_or(0)
        })?;

        let mut report = Vec::with_capacity(staged.len());
        for (due, accrual) in staged {
            self.set_validated(firm, accrual.slot, due);
            credits[accrual.slot] = 0.0;
            debtor_remainders[accrual.slot] = accrual.remainder_seconds;
            report.push(accrual);
        }
        Ok(report)
    }

    /// Settle only this debtor's stored claims against population wallets.
    /// The caller supplies the corresponding debtor account, independently
    /// of worker assignment. Other firms' debts are untouched.
    pub fn settle(
        &mut self,
        firm: Firm,
        account: &mut ArrearsAccount,
        wallets: &mut [u16],
        liquidating: bool,
    ) -> Result<u64, WorkError> {
        if wallets.len() != self.population {
            return Err(WorkError);
        }
        let mut candidate = *account;
        let mut claims = self.claims_for(firm, |slot| wallets[slot]);
        let paid = candidate.settle_fair(&mut claims, self.population, liquidating)?;
        if paid > 0 {
            for claim in claims {
                wallets[claim.slot] = claim.wallet;
                self.set_validated(firm, claim.slot, claim.due);
            }
            *account = candidate;
        }
        Ok(paid)
    }

    fn claims_for(&self, firm: Firm, wallet_at: impl Fn(usize) -> u16) -> Vec<ArrearsClaim> {
        self.claims[index(firm)]
            .iter()
            .map(|(&slot, &due)| ArrearsClaim {
                slot,
                wallet: wallet_at(slot),
                due,
            })
            .collect()
    }

    /// Settle the supplied debtors in input order. Each debtor may occur once.
    /// Later debtors see staged wallet balances from earlier settlements, so
    /// overlapping claims cannot spend the same remaining wallet headroom.
    /// An error leaves accounts, wallets and indexed liabilities untouched.
    pub fn settle_batch(
        &mut self,
        debtors: &mut [PayrollSettlement],
        wallets: &mut [u16],
    ) -> Result<Vec<u64>, WorkError> {
        if wallets.len() != self.population || debtors.len() > FIRMS.len() {
            return Err(WorkError);
        }
        let mut seen = [false; FIRMS.len()];
        for debtor in debtors.iter() {
            if std::mem::replace(&mut seen[index(debtor.firm)], true) {
                return Err(WorkError);
            }
        }

        let mut staged_wallets = BTreeMap::new();
        let mut staged_debtors = Vec::with_capacity(debtors.len());
        let mut totals = Vec::with_capacity(debtors.len());
        for debtor in debtors.iter() {
            let mut account = debtor.account;
            let mut claims = self.claims_for(debtor.firm, |slot| {
                staged_wallets.get(&slot).copied().unwrap_or(wallets[slot])
            });
            let paid = account.settle_fair(&mut claims, self.population, debtor.liquidating)?;
            if paid > 0 {
                for claim in &claims {
                    staged_wallets.insert(claim.slot, claim.wallet);
                }
            } else {
                claims.clear();
            }
            staged_debtors.push((account, claims));
            totals.push(paid);
        }

        for (debtor, (account, claims)) in debtors.iter_mut().zip(staged_debtors) {
            for claim in claims {
                self.set_validated(debtor.firm, claim.slot, claim.due);
            }
            debtor.account = account;
        }
        for (slot, wallet) in staged_wallets {
            wallets[slot] = wallet;
        }
        Ok(totals)
    }

    pub fn clear(&mut self) {
        for claims in &mut self.claims {
            claims.clear();
        }
        self.totals = [0; FIRMS.len()];
    }

    /// Stable debtor order, then ascending slot; stores claims, not totals.
    pub fn snapshot(&self) -> impl Iterator<Item = IndexedClaim> + '_ {
        FIRMS
            .into_iter()
            .zip(&self.claims)
            .flat_map(|(firm, claims)| {
                claims
                    .iter()
                    .map(move |(&slot, &due)| IndexedClaim { firm, slot, due })
            })
    }

    /// Rebuild derived totals from a typed checkpoint, rejecting duplicate
    /// debtor/slot pairs, zero-value rows, and out-of-range values atomically.
    pub fn restore(&mut self, snapshot: &[IndexedClaim]) -> Result<(), WorkError> {
        if snapshot.len() > self.population * FIRMS.len() {
            return Err(WorkError);
        }
        let mut candidate = Self::new(self.population)?;
        for &IndexedClaim { firm, slot, due } in snapshot {
            if slot >= self.population || due == 0 || due > MAX_SAFE {
                return Err(WorkError);
            }
            let i = index(firm);
            let Entry::Vacant(entry) = candidate.claims[i].entry(slot) else {
                return Err(WorkError);
            };
            entry.insert(due);
            candidate.totals[i] += u128::from(due);
        }
        *self = candidate;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayrollPosition {
    pub employees: usize,
    pub arrears: u64,
    pub reserve: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayrollReserves([PayrollPosition; FIRMS.len()]);

impl PayrollReserves {
    pub fn for_firm(&self, firm: Firm) -> PayrollPosition {
        self.0[index(firm)]
    }
}

impl ClaimIndex {
    /// Derive the historical six-unit provision per current employee, plus
    /// liabilities still owed by the original debtor, including departed
    /// workers. Does not move money or persist headcounts.
    pub fn reserves(&self, employers: &[Option<Firm>]) -> Result<PayrollReserves, WorkError> {
        if employers.len() != self.population {
            return Err(WorkError);
        }
        let mut counts = [0; FIRMS.len()];
        for &firm in employers.iter().flatten() {
            counts[index(firm)] += 1;
        }
        Ok(PayrollReserves(std::array::from_fn(|i| {
            let firm = FIRMS[i];
            let employees = counts[i];
            let arrears = self.total(firm);
            let reserve = (arrears + 6 * employees as u64).min(MAX_SAFE);
            PayrollPosition {
                employees,
                arrears,
                reserve,
            }
        })))
    }
}
