//! Tax-free public-owner residual transfer after final simulated payroll.
use super::{FiscalLedger, FoodError, MAX_ACCOUNT_VALUE};
use crate::wage::{
    Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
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

        let sequence = if amount == 0 {
            None
        } else {
            let treasury = self
                .0
                .treasury
                .checked_add(amount)
                .filter(|&value| value <= MAX_ACCOUNT_VALUE)
                .ok_or(FoodError)?;
            let sequence = self
                .0
                .ledger_seq
                .checked_add(1)
                .filter(|&value| value <= MAX_ACCOUNT_VALUE)
                .ok_or(FoodError)?;

            self.0.treasury = treasury;
            self.0.ledger_seq = sequence;
            debtor.account.cash = 0;
            Some(sequence)
        };
        Ok(PublicResidual {
            firm,
            amount,
            sequence,
        })
    }
}
