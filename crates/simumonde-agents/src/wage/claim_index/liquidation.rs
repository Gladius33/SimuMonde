//! Final payroll planning and settlement for a simulated closed firm.
use super::{ClaimIndex, Firm, MAX_SAFE, PayrollSettlement};
use crate::work::WorkError;

const UNIT_SECONDS: f64 = 400.0;
const MAX_WORK_SECONDS: f32 = 87_600.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FinalPayrollRow {
    pub slot: usize,
    pub booked: u64,
    pub seconds: f64,
    pub due: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FinalPayrollPlan {
    pub firm: Firm,
    pub total: u64,
    pub rows: Vec<FinalPayrollRow>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiquidationPayment {
    pub claim: FinalPayrollRow,
    pub amount: u64,
    pub unpaid: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiquidationCashPlan {
    pub firm: Firm,
    pub total: u64,
    pub allocated: u64,
    pub remaining_cash: u64,
    pub payments: Vec<LiquidationPayment>,
}

pub struct ClosedPayrollWork<'a> {
    pub assignments: &'a [Option<Firm>],
    /// Current-employer work credits. Other employers' balances are untouched.
    pub credits: &'a mut [f32],
    /// The closed debtor's column, including former workers' fractions.
    pub debtor_remainders: &'a mut [f64],
    pub wallets: &'a mut [u16],
}

impl ClaimIndex {
    /// Round the last fractional work liability once per creditor without
    /// touching accrued work or previously booked debt. A former employee's
    /// remainder belongs to the original debtor, not today's employer.
    pub fn plan_final_payroll(
        &self,
        firm: Firm,
        assignments: &[Option<Firm>],
        credits: &[f32],
        debtor_remainders: &[f64],
    ) -> Result<FinalPayrollPlan, WorkError> {
        if [assignments.len(), credits.len(), debtor_remainders.len()]
            .into_iter()
            .any(|len| len != self.population)
        {
            return Err(WorkError);
        }
        let mut rows = Vec::new();
        let mut total = 0u64;
        for slot in 0..self.population {
            let credit = if assignments[slot] == Some(firm) {
                credits[slot]
            } else {
                0.0
            };
            let carry = debtor_remainders[slot];
            if !(0.0..=MAX_WORK_SECONDS).contains(&credit) || !(0.0..UNIT_SECONDS).contains(&carry)
            {
                return Err(WorkError);
            }
            let booked = self.claim(firm, slot).unwrap_or(0);
            let seconds = f64::from(credit) + carry;
            let due = booked + (seconds / UNIT_SECONDS).ceil() as u64;
            total = total
                .checked_add(due)
                .filter(|&v| v <= MAX_SAFE)
                .ok_or(WorkError)?;
            if due != 0 {
                rows.push(FinalPayrollRow {
                    slot,
                    booked,
                    seconds,
                    due,
                });
            }
        }
        Ok(FinalPayrollPlan { firm, total, rows })
    }

    /// Apply exact proportional cash shares with stable ascending population
    /// ties. Full wallets retain their unpaid creditor claims; blocked cash
    /// is not redistributed beyond each other's proportional rounding.
    pub fn plan_liquidation_cash(
        &self,
        firm: Firm,
        cash: u64,
        assignments: &[Option<Firm>],
        credits: &[f32],
        debtor_remainders: &[f64],
        wallets: &[u16],
    ) -> Result<LiquidationCashPlan, WorkError> {
        if cash > MAX_SAFE || wallets.len() != self.population {
            return Err(WorkError);
        }
        let FinalPayrollPlan { total, rows, .. } =
            self.plan_final_payroll(firm, assignments, credits, debtor_remainders)?;
        let budget = cash.min(total);
        let mut allocated = 0;
        let mut staged = Vec::with_capacity(rows.len());
        for claim in rows {
            let cap = claim.due.min(u64::from(u16::MAX - wallets[claim.slot]));
            let product = u128::from(budget) * u128::from(claim.due);
            // A nonempty rows list guarantees a positive denominator.
            let weight = u128::from(total);
            let quota = (product / weight) as u64;
            let amount = quota.min(cap);
            allocated += amount;
            staged.push((claim, cap, amount, product % weight));
        }
        staged.sort_unstable_by_key(|row| (std::cmp::Reverse(row.3), row.0.slot));
        for (_, cap, amount, fractional) in &mut staged {
            if allocated == budget {
                break;
            }
            if *fractional != 0 && *amount < *cap {
                *amount += 1;
                allocated += 1;
            }
        }
        staged.sort_unstable_by_key(|row| row.0.slot);
        let payments = staged
            .into_iter()
            .map(|(claim, _, amount, _)| LiquidationPayment {
                claim,
                amount,
                unpaid: claim.due - amount,
            })
            .collect();
        Ok(LiquidationCashPlan {
            firm,
            total,
            allocated,
            remaining_cash: cash - allocated,
            payments,
        })
    }

    /// Finalize a closed workplace without subsidies. The payroll owner
    /// supplies effective closure status. All cash/ledger limits are checked
    /// before the index, wallets or work columns are touched.
    pub fn settle_closed_payroll(
        &mut self,
        closed: bool,
        debtor: &mut PayrollSettlement,
        work: ClosedPayrollWork<'_>,
    ) -> Result<LiquidationCashPlan, WorkError> {
        let (plan, entries) = self.stage_closed_payroll(closed, debtor, &work)?;
        self.commit_closed_payroll(debtor, work, &plan, entries);
        Ok(plan)
    }

    pub(crate) fn stage_closed_payroll(
        &self,
        closed: bool,
        debtor: &PayrollSettlement,
        work: &ClosedPayrollWork<'_>,
    ) -> Result<(LiquidationCashPlan, u64), WorkError> {
        if !closed
            || debtor.account.cursor >= self.population
            || debtor.account.wages_paid > MAX_SAFE
            || debtor.account.ledger_seq > MAX_SAFE
        {
            return Err(WorkError);
        }
        let plan = self.plan_liquidation_cash(
            debtor.firm,
            debtor.account.cash,
            work.assignments,
            work.credits,
            work.debtor_remainders,
            work.wallets,
        )?;
        let entries = plan.payments.iter().filter(|e| e.amount != 0).count() as u64;
        if debtor.account.wages_paid > MAX_SAFE - plan.allocated
            || debtor.account.ledger_seq > MAX_SAFE - entries
        {
            return Err(WorkError);
        }

        Ok((plan, entries))
    }

    /// The plan must have been staged against this exact unmodified state.
    pub(crate) fn commit_closed_payroll(
        &mut self,
        debtor: &mut PayrollSettlement,
        work: ClosedPayrollWork<'_>,
        plan: &LiquidationCashPlan,
        entries: u64,
    ) {
        for payment in &plan.payments {
            let slot = payment.claim.slot;
            self.set_validated(debtor.firm, slot, payment.unpaid);
            work.wallets[slot] += payment.amount as u16;
            work.debtor_remainders[slot] = 0.0;
            if work.assignments[slot] == Some(debtor.firm) {
                work.credits[slot] = 0.0;
            }
        }
        debtor.account.cash = plan.remaining_cash;
        debtor.account.wages_paid += plan.allocated;
        debtor.account.ledger_seq += entries;
    }
}
