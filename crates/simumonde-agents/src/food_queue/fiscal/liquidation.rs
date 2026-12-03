//! Tax-free public-owner residual transfer after final simulated payroll.
use super::{FiscalCheckpoint, FiscalLedger, FoodError, MAX_ACCOUNT_VALUE};
use crate::wage::{
    Firm,
    claim_index::{ClaimIndex, ClosedPayrollWork, LiquidationCashPlan, PayrollSettlement},
};

/// Live estate columns after the caller's payroll and staffing operations.
/// Stock includes every unsold asset measured in units by the estate owner.
pub struct LiquidationInventory<'a> {
    pub stock: u64,
    pub assignments: &'a [Option<Firm>],
    pub work_credits: &'a [f32],
    pub debtor_remainders: &'a [f64],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicResidual {
    pub firm: Firm,
    pub amount: u64,
    /// No public ledger entry is emitted for a zero transfer.
    pub sequence: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PublicLiquidationSettlement {
    /// Cash remaining after payroll, before any public transfer.
    pub payroll: LiquidationCashPlan,
    /// Absent while wages, staff or physical assets remain.
    pub residual: Option<PublicResidual>,
}

impl FiscalLedger {
    /// Transfer the remaining cash of a liquidating public firm into the
    /// authoritative fiscal treasury. The indexed claims and former workers'
    /// payroll fractions are read from the same boundary. This does not apply
    /// a tax, write off claims, release staff, sell inventory, or dissolve the
    /// firm. Pass the authoritative account, not a detached balance mirror.
    pub fn distribute_closed_surplus(
        &mut self,
        debtor: &mut PayrollSettlement,
        claims: &ClaimIndex,
        estate: LiquidationInventory<'_>,
    ) -> Result<PublicResidual, FoodError> {
        let firm = debtor.firm;
        let amount = debtor.account.cash;
        if !debtor.liquidating
            || estate.stock != 0
            || amount > MAX_ACCOUNT_VALUE
            || estate.assignments.contains(&Some(firm))
            || claims.exact_total(firm) != 0
            || claims
                .plan_final_payroll(
                    firm,
                    estate.assignments,
                    estate.work_credits,
                    estate.debtor_remainders,
                )
                .map_err(|_| FoodError)?
                .total
                != 0
        {
            return Err(FoodError);
        }

        let (next, residual) = self.stage_residual(firm, amount)?;
        self.0 = next;
        debtor.account.cash = 0;
        Ok(residual)
    }

    /// Settle final wages first. Only an employee-free and stock-free estate
    /// with no unpaid claims can pass any remaining cash to the treasury.
    /// Payroll still commits if the estate is not ready to sweep. If both
    /// phases are due but either account ceiling rejects them, neither phase
    /// publishes. Staff and stock themselves are not advanced here.
    pub fn settle_public_liquidation(
        &mut self,
        closed: bool,
        stock: u64,
        debtor: &mut PayrollSettlement,
        claims: &mut ClaimIndex,
        work: ClosedPayrollWork<'_>,
    ) -> Result<PublicLiquidationSettlement, FoodError> {
        if !debtor.liquidating {
            return Err(FoodError);
        }
        let (payroll, entries) = claims
            .stage_closed_payroll(closed, debtor, &work)
            .map_err(|_| FoodError)?;
        let transfer = if stock == 0
            && !work.assignments.contains(&Some(debtor.firm))
            && payroll.payments.iter().all(|payment| payment.unpaid == 0)
        {
            Some(self.stage_residual(debtor.firm, payroll.remaining_cash)?)
        } else {
            None
        };

        // Both account limits were checked against this exact state; no
        // fallible operations remain between the following publications.
        claims.commit_closed_payroll(debtor, work, &payroll, entries);
        let residual = transfer.map(|(next, residual)| {
            self.0 = next;
            debtor.account.cash = 0;
            residual
        });
        Ok(PublicLiquidationSettlement { payroll, residual })
    }

    fn stage_residual(
        &self,
        firm: Firm,
        amount: u64,
    ) -> Result<(FiscalCheckpoint, PublicResidual), FoodError> {
        let mut next = self.0;
        let sequence = if amount == 0 {
            None
        } else {
            next.treasury = next
                .treasury
                .checked_add(amount)
                .filter(|&value| value <= MAX_ACCOUNT_VALUE)
                .ok_or(FoodError)?;
            next.ledger_seq = next
                .ledger_seq
                .checked_add(1)
                .filter(|&value| value <= MAX_ACCOUNT_VALUE)
                .ok_or(FoodError)?;
            Some(next.ledger_seq)
        };
        Ok((
            next,
            PublicResidual {
                firm,
                amount,
                sequence,
            },
        ))
    }
}
