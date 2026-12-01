//! Historical wage settlement, separated from the global ledger owner.
use crate::work::{WorkCredit, WorkError, WorkFrame, accrue_work};

const MAX_SAFE: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Firm {
    Farm,
    Clinic,
    Market,
    EastMarket,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WageAccount {
    pub cash: u64,
    pub treasury: u64,
    pub wallet: u16,
    pub arrears: u64,
    pub wages_paid: u64,
    pub ledger_seq: u64,
    pub essential_aid_spent: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WagePayment {
    pub wage: u64,
    pub subsidy: u64,
}

impl WageAccount {
    fn valid(self) -> bool {
        [
            self.cash,
            self.treasury,
            self.arrears,
            self.wages_paid,
            self.ledger_seq,
        ]
        .into_iter()
        .all(|v| v <= MAX_SAFE)
            && self.essential_aid_spent <= 120
    }

    /// Accrue a three-unit claim, then settle as liquidity and wallet space permit.
    /// The caller owns journal entries; the returned amounts describe them.
    pub fn pay_period(&mut self, firm: Firm) -> Result<WagePayment, WorkError> {
        if !self.valid() {
            return Err(WorkError);
        }
        let mut next = *self;
        let none = WagePayment {
            wage: 0,
            subsidy: 0,
        };
        if firm != Firm::EastMarket && (next.wages_paid == MAX_SAFE || next.ledger_seq == MAX_SAFE)
        {
            return Ok(none);
        }
        next.arrears = next
            .arrears
            .checked_add(3)
            .filter(|v| *v <= MAX_SAFE)
            .ok_or(WorkError)?;
        let aid = match firm {
            Firm::Farm | Firm::Clinic => {
                (120 - next.essential_aid_spent).min(next.treasury.saturating_sub(120))
            }
            Firm::Market => next.treasury,
            Firm::EastMarket => 0,
        };
        let wage = next
            .arrears
            .min(next.cash + aid)
            .min(u64::from(u16::MAX - next.wallet));
        let subsidy = wage.saturating_sub(next.cash);
        let entries = if subsidy > 0 { 2 } else { 1 };
        if wage == 0 || next.wages_paid + wage > MAX_SAFE || next.ledger_seq + entries > MAX_SAFE {
            *self = next;
            return Ok(none);
        }
        next.treasury -= subsidy;
        if matches!(firm, Firm::Farm | Firm::Clinic) {
            next.essential_aid_spent += subsidy;
        }
        next.cash += subsidy;
        next.cash -= wage;
        next.wallet += wage as u16;
        next.arrears -= wage;
        next.wages_paid += wage;
        next.ledger_seq += entries;
        *self = next;
        Ok(WagePayment { wage, subsidy })
    }

    /// Stage the entire work-credit and wage batch before publishing balances.
    pub fn accrue_and_pay(
        &mut self,
        firm: Firm,
        previous: f32,
        frame: WorkFrame,
    ) -> Result<(WorkCredit, Vec<WagePayment>), WorkError> {
        let credit = accrue_work(previous, frame)?;
        let mut next = *self;
        if !next.valid() {
            return Err(WorkError);
        }
        let mut payments = Vec::with_capacity(credit.periods as usize);
        for _ in 0..credit.periods {
            payments.push(next.pay_period(firm)?);
        }
        *self = next;
        Ok((credit, payments))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historical_two_period_wages() {
        let cases = [
            (Firm::Farm, [0, 500, 0, 119], [0, 499, 1, 5, 1, 2, 120]),
            (
                Firm::Clinic,
                [1, 121, 65534, 0],
                [0, 121, 65535, 5, 1, 1, 0],
            ),
            (Firm::Market, [0, 50, 5, 0], [0, 44, 11, 0, 6, 4, 0]),
            (Firm::EastMarket, [1, 500, 0, 0], [0, 500, 1, 5, 1, 1, 0]),
            (
                Firm::Farm,
                [10, 120, 65535, 0],
                [10, 120, 65535, 6, 0, 0, 0],
            ),
            (Firm::Farm, [0, 120, 0, 0], [0, 120, 0, 6, 0, 0, 0]),
        ];
        for (firm, input, expected) in cases {
            let mut a = WageAccount {
                cash: input[0],
                treasury: input[1],
                wallet: input[2] as u16,
                essential_aid_spent: input[3],
                arrears: 0,
                wages_paid: 0,
                ledger_seq: 0,
            };
            for _ in 0..2 {
                a.pay_period(firm).unwrap();
            }
            assert_eq!(
                [
                    a.cash,
                    a.treasury,
                    u64::from(a.wallet),
                    a.arrears,
                    a.wages_paid,
                    a.ledger_seq,
                    a.essential_aid_spent,
                ],
                expected
            );
            assert_eq!(
                a.cash + a.treasury + u64::from(a.wallet),
                input[0] + input[1] + input[2]
            );
        }
    }

    #[test]
    fn work_batch_is_atomic_on_overflow() {
        let mut a = WageAccount {
            cash: 0,
            treasury: 120,
            wallet: 0,
            arrears: MAX_SAFE - 3,
            wages_paid: 0,
            ledger_seq: 0,
            essential_aid_spent: 0,
        };
        let before = a;
        let frame = WorkFrame {
            at_destination: true,
            working: true,
            employed: true,
            workplace_open: true,
            previous_working: true,
            unchanged_goal: true,
            inside_workplace: true,
            goal_inside_workplace: true,
            previous_arrived: true,
            previous_inside_workplace: true,
            elapsed: 2400.0,
            direct_arrival_seconds: 0.0,
        };
        assert_eq!(a.accrue_and_pay(Firm::Farm, 0.0, frame), Err(WorkError));
        assert_eq!(a, before);
        a.arrears = 0;
        a.cash = 6;
        let (credit, payments) = a.accrue_and_pay(Firm::Farm, 0.0, frame).unwrap();
        assert_eq!(credit.periods, 2);
        assert_eq!(payments.len(), 2);
        assert_eq!(a.wallet, 6);
        assert_eq!(a.arrears, 0);
    }
}

/// Shared firm and public accounts, with caller-owned claim and worker balances.
/// Claim ownership (firm-wide or individual) is selected by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayrollPool {
    pub cash: u64,
    pub treasury: u64,
    pub wages_paid: u64,
    pub ledger_seq: u64,
    pub essential_aid_spent: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayrollClaim {
    pub wallet: u16,
    pub arrears: u64,
}

impl PayrollPool {
    /// Settle claims in caller-specified order, sharing liquidity and aid limits.
    /// No balances are published if any claim fails validation.
    pub fn settle(
        &mut self,
        firm: Firm,
        claims: &mut [PayrollClaim],
    ) -> Result<Vec<WagePayment>, WorkError> {
        let mut pool = *self;
        let mut staged = claims.to_vec();
        let mut payments = Vec::with_capacity(staged.len());
        for claim in &mut staged {
            let mut account = WageAccount {
                cash: pool.cash,
                treasury: pool.treasury,
                wallet: claim.wallet,
                arrears: claim.arrears,
                wages_paid: pool.wages_paid,
                ledger_seq: pool.ledger_seq,
                essential_aid_spent: pool.essential_aid_spent,
            };
            payments.push(account.pay_period(firm)?);
            pool = Self {
                cash: account.cash,
                treasury: account.treasury,
                wages_paid: account.wages_paid,
                ledger_seq: account.ledger_seq,
                essential_aid_spent: account.essential_aid_spent,
            };
            claim.wallet = account.wallet;
            claim.arrears = account.arrears;
        }
        claims.copy_from_slice(&staged);
        *self = pool;
        Ok(payments)
    }
}

#[cfg(test)]
mod shared_payroll_tests {
    use super::*;

    fn pool() -> PayrollPool {
        PayrollPool {
            cash: 2,
            treasury: 121,
            wages_paid: 0,
            ledger_seq: 0,
            essential_aid_spent: 119,
        }
    }

    #[test]
    fn workers_share_cash_and_subsidy_budget() {
        let mut p = pool();
        let mut claims = [PayrollClaim {
            wallet: 0,
            arrears: 0,
        }; 2];
        let paid = p.settle(Firm::Farm, &mut claims).unwrap();
        assert_eq!(
            paid[0],
            WagePayment {
                wage: 3,
                subsidy: 1
            }
        );
        assert_eq!(
            paid[1],
            WagePayment {
                wage: 0,
                subsidy: 0
            }
        );
        assert_eq!(p.cash, 0);
        assert_eq!(p.treasury, 120);
        assert_eq!(p.essential_aid_spent, 120);
        assert_eq!(p.ledger_seq, 2);
        assert_eq!(claims[0].wallet, 3);
        assert_eq!(claims[1].arrears, 3);
    }

    #[test]
    fn invalid_later_claim_rolls_back_earlier_payment() {
        let mut p = pool();
        let mut claims = [
            PayrollClaim {
                wallet: 0,
                arrears: 0,
            },
            PayrollClaim {
                wallet: 0,
                arrears: MAX_SAFE,
            },
        ];
        let before = claims;
        assert_eq!(p.settle(Firm::Farm, &mut claims), Err(WorkError));
        assert_eq!(p, pool());
        assert_eq!(claims, before);
    }
}
