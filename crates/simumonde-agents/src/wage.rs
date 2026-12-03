//! Historical wage settlement, separated from the global ledger owner.
pub mod claim_index;
pub mod payroll_checkpoint;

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
        if [self.cash, self.treasury, self.wages_paid, self.ledger_seq]
            .iter()
            .any(|&v| v > MAX_SAFE)
            || self.essential_aid_spent > 120
            || claims.len() > crate::MAX_AGENTS
        {
            return Err(WorkError);
        }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrearsClaim {
    pub slot: usize,
    pub wallet: u16,
    pub due: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrearsAccount {
    pub cash: u64,
    pub wages_paid: u64,
    pub ledger_seq: u64,
    pub cursor: usize,
}

impl ArrearsAccount {
    fn pay_claim(&mut self, claim: &mut ArrearsClaim, limit: u64) -> u64 {
        let amount = claim
            .due
            .min(self.cash)
            .min(limit)
            .min(u64::from(u16::MAX - claim.wallet));
        if amount == 0 || self.wages_paid > MAX_SAFE - amount || self.ledger_seq == MAX_SAFE {
            return 0;
        }
        claim.wallet += amount as u16;
        claim.due -= amount;
        self.cash -= amount;
        self.wages_paid += amount;
        self.ledger_seq += 1;
        amount
    }

    /// Fair settlement for one debtor's claims, even former workers. No aid or
    /// new accrual. Returns cash actually transferred, not the claim total.
    pub fn settle_fair(
        &mut self,
        claims: &mut [ArrearsClaim],
        population: usize,
        liquidating: bool,
    ) -> Result<u64, WorkError> {
        if population == 0
            || population > crate::MAX_AGENTS
            || self.cursor >= population
            || claims.len() > population
            || self.cash > MAX_SAFE
            || self.wages_paid > MAX_SAFE
            || self.ledger_seq > MAX_SAFE
        {
            return Err(WorkError);
        }
        let mut seen = std::collections::BTreeSet::new();
        if claims
            .iter()
            .any(|c| c.slot >= population || c.due > MAX_SAFE || !seen.insert(c.slot))
        {
            return Err(WorkError);
        }
        if liquidating || self.cash == 0 {
            return Ok(0);
        }
        let mut eligible: Vec<_> = claims
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let cap = c.due.min(u64::from(u16::MAX - c.wallet));
                (cap > 0).then_some((i, cap))
            })
            .collect();
        eligible.sort_by_key(|&(i, cap)| (cap, claims[i].slot));
        let initial_cash = self.cash;
        let mut j = 0;
        while j < eligible.len() {
            let (i, cap) = eligible[j];
            if cap > self.cash / (eligible.len() - j) as u64 {
                break;
            }
            self.pay_claim(&mut claims[i], cap);
            j += 1;
        }
        let remaining = &mut eligible[j..];
        if !remaining.is_empty() && self.cash > 0 {
            let base = self.cash / remaining.len() as u64;
            for &(i, _) in remaining.iter() {
                if base > 0 {
                    self.pay_claim(&mut claims[i], base);
                }
            }
            remaining
                .sort_by_key(|&(i, _)| (claims[i].slot + population - self.cursor) % population);
            for &(i, _) in remaining.iter() {
                if self.cash == 0 {
                    break;
                }
                if self.pay_claim(&mut claims[i], 1) > 0 {
                    self.cursor = (claims[i].slot + 1) % population;
                }
            }
        }
        Ok(initial_cash - self.cash)
    }
}

#[cfg(test)]
mod arrears_tests {
    use super::*;

    #[test]
    fn equal_shares_rotate_residuals_and_preserve_claims() {
        let mut a = ArrearsAccount {
            cash: 5,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 1,
        };
        let mut claims = [
            ArrearsClaim {
                slot: 0,
                wallet: 0,
                due: 8,
            },
            ArrearsClaim {
                slot: 1,
                wallet: 0,
                due: 4,
            },
        ];
        assert_eq!(a.settle_fair(&mut claims, 2, false), Ok(5));
        assert_eq!([claims[0].wallet, claims[1].wallet], [2, 3]);
        assert_eq!([claims[0].due, claims[1].due], [6, 1]);
        assert_eq!(a.cursor, 0);
        assert_eq!(a.cash, 0);
        assert_eq!(a.wages_paid, 5);
        assert_eq!(a.ledger_seq, 3);
        a.cash = 2;
        assert_eq!(a.settle_fair(&mut claims, 2, false), Ok(2));
        assert_eq!([claims[0].due, claims[1].due], [5, 0]);
    }

    #[test]
    fn malformed_claims_and_liquidation_do_not_mutate() {
        let mut a = ArrearsAccount {
            cash: 5,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        };
        let mut claims = [ArrearsClaim {
            slot: 0,
            wallet: 0,
            due: 4,
        }; 2];
        let before = (a, claims);
        assert_eq!(a.settle_fair(&mut claims, 2, false), Err(WorkError));
        assert_eq!((a, claims), before);
        claims[1].slot = 1;
        let before = (a, claims);
        assert_eq!(a.settle_fair(&mut claims, 2, true), Ok(0));
        assert_eq!((a, claims), before);
        claims[0].wallet = u16::MAX;
        assert_eq!(a.settle_fair(&mut claims, 2, false), Ok(4));
        assert_eq!(claims[0].due, 4);
        assert_eq!(claims[1].due, 0);
    }
}

/// Atomically credit work and pay completed periods in supplied worker order.
/// Claims and credits use the same population slots; no new work is accrued
/// for workers omitted from this sparse batch.
impl PayrollPool {
    pub fn credit_and_settle(
        &mut self,
        firm: Firm,
        credits: &mut [f32],
        claims: &mut [PayrollClaim],
        updates: &[crate::work::WorkUpdate],
    ) -> Result<Vec<(WorkCredit, Vec<WagePayment>)>, WorkError> {
        if credits.len() != claims.len()
            || updates.len() > credits.len()
            || credits.len() > crate::MAX_AGENTS
            || [self.cash, self.treasury, self.wages_paid, self.ledger_seq]
                .iter()
                .any(|&v| v > MAX_SAFE)
            || self.essential_aid_spent > 120
        {
            return Err(WorkError);
        }
        let mut pool = *self;
        let mut seen = std::collections::BTreeSet::new();
        let mut staged = Vec::with_capacity(updates.len());
        let mut results = Vec::with_capacity(updates.len());
        for update in updates {
            if !seen.insert(update.slot) {
                return Err(WorkError);
            }
            let previous = *credits.get(update.slot).ok_or(WorkError)?;
            let mut claim = claims[update.slot];
            if claim.arrears > MAX_SAFE {
                return Err(WorkError);
            }
            let credit = accrue_work(previous, update.frame)?;
            let mut payments = Vec::with_capacity(credit.periods as usize);
            for _ in 0..credit.periods {
                payments.extend(pool.settle(firm, std::slice::from_mut(&mut claim))?);
            }
            staged.push((update.slot, credit.remaining, claim));
            results.push((credit, payments));
        }
        for (slot, credit, claim) in staged {
            credits[slot] = credit;
            claims[slot] = claim;
        }
        *self = pool;
        Ok(results)
    }
}

#[cfg(test)]
mod payroll_work_tests {
    use super::*;
    use crate::work::WorkUpdate;

    #[test]
    fn shared_payroll_and_credits_commit_together() {
        let mut pool = PayrollPool {
            cash: 3,
            treasury: 120,
            wages_paid: 0,
            ledger_seq: 0,
            essential_aid_spent: 0,
        };
        let mut credits = [100.0, 200.0];
        let mut claims = [PayrollClaim {
            wallet: 0,
            arrears: 0,
        }; 2];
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
            elapsed: 1200.0,
            direct_arrival_seconds: 0.0,
        };
        let a = WorkUpdate { slot: 0, frame };
        let b = WorkUpdate { slot: 1, frame };
        let before = (pool, credits, claims);
        assert_eq!(
            pool.credit_and_settle(Firm::Farm, &mut credits, &mut claims, &[a, a]),
            Err(WorkError)
        );
        assert_eq!((pool, credits, claims), before);
        let results = pool
            .credit_and_settle(Firm::Farm, &mut credits, &mut claims, &[a, b])
            .unwrap();
        assert_eq!(results[0].1[0].wage, 3);
        assert_eq!(results[1].1[0].wage, 0);
        assert_eq!(claims[0].wallet, 3);
        assert_eq!(claims[1].arrears, 3);
        assert_eq!(credits, [100.0, 200.0]);
        assert_eq!(pool.cash, 0);
    }
}

#[cfg(test)]
mod empty_payroll_tests {
    use super::*;

    #[test]
    fn empty_batch_rejects_invalid_shared_balances() {
        let mut pool = PayrollPool {
            cash: MAX_SAFE + 1,
            treasury: 120,
            wages_paid: 0,
            ledger_seq: 0,
            essential_aid_spent: 0,
        };
        let before = pool;
        assert_eq!(pool.settle(Firm::Farm, &mut []), Err(WorkError));
        assert_eq!(pool, before);
        pool.cash = 0;
        assert_eq!(pool.settle(Firm::Farm, &mut []), Ok(Vec::new()));
    }
}

#[cfg(test)]
mod sparse_payroll_bound_tests {
    use super::*;
    use crate::work::WorkUpdate;

    #[test]
    fn updates_cannot_outnumber_population() {
        let mut pool = PayrollPool {
            cash: 3,
            treasury: 120,
            wages_paid: 0,
            ledger_seq: 0,
            essential_aid_spent: 0,
        };
        let before = pool;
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
            elapsed: 1200.0,
            direct_arrival_seconds: 0.0,
        };
        let update = WorkUpdate { slot: 0, frame };
        assert_eq!(
            pool.credit_and_settle(Firm::Farm, &mut [], &mut [], &[update]),
            Err(WorkError)
        );
        assert_eq!(pool, before);
    }
}

#[cfg(test)]
mod arrears_limit_tests {
    use super::*;

    #[test]
    fn excess_claims_leave_account_and_claims_unchanged() {
        let mut account = ArrearsAccount {
            cash: 10,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        };
        let mut claims = [ArrearsClaim {
            slot: 0,
            wallet: 0,
            due: 2,
        }; 2];
        let before = (account, claims);
        assert_eq!(account.settle_fair(&mut claims, 1, false), Err(WorkError));
        assert_eq!((account, claims), before);
    }
}

/// Wage liability accrued when clearing one worker's administrative work credit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClosedWorkAccrual {
    pub slot: usize,
    pub accrued: u64,
    pub remainder_seconds: f64,
}

impl PayrollPool {
    /// Transfer selected workers' accumulated work into this firm's arrears
    /// without paying cash. Three wage units per 1200-second period yield one
    /// integer unit per 400 seconds, with sub-unit seconds retained per worker.
    ///
    /// Credits may contain up to one simulated day plus a previous period.
    /// The caller selects the closed workplace and supplies its claims and
    /// remainders. Repeated closure cannot re-accrue cleared work. All selected
    /// rows are checked before any claims, remainders or credits are committed.
    pub fn close_work(
        &self,
        credits: &mut [f32],
        remainders: &mut [f64],
        claims: &mut [PayrollClaim],
        slots: &[usize],
    ) -> Result<Vec<ClosedWorkAccrual>, WorkError> {
        if credits.len() != claims.len()
            || [self.cash, self.treasury, self.wages_paid, self.ledger_seq]
                .iter()
                .any(|&v| v > MAX_SAFE)
            || self.essential_aid_spent > 120
        {
            return Err(WorkError);
        }

        let staged = stage_closed_work(credits, remainders, slots, |slot| claims[slot].arrears)?;
        let mut report = Vec::with_capacity(staged.len());
        for (due, accrual) in staged {
            credits[accrual.slot] = 0.0;
            remainders[accrual.slot] = accrual.remainder_seconds;
            claims[accrual.slot].arrears = due;
            report.push(accrual);
        }
        Ok(report)
    }
}

fn stage_closed_work(
    credits: &[f32],
    remainders: &[f64],
    slots: &[usize],
    prior_due: impl Fn(usize) -> u64,
) -> Result<Vec<(u64, ClosedWorkAccrual)>, WorkError> {
    const SECONDS_PER_UNIT: f64 = 400.0;
    const MAX_CREDIT_SECONDS: f32 = 87_600.0;
    if credits.len() != remainders.len()
        || credits.len() > crate::MAX_AGENTS
        || slots.len() > credits.len()
    {
        return Err(WorkError);
    }

    let mut seen = std::collections::BTreeSet::new();
    let mut staged = Vec::with_capacity(slots.len());
    for &slot in slots {
        let credit = *credits.get(slot).ok_or(WorkError)?;
        let carry = remainders[slot];
        if !seen.insert(slot)
            || !(0.0..=MAX_CREDIT_SECONDS).contains(&credit)
            || !(0.0..SECONDS_PER_UNIT).contains(&carry)
        {
            return Err(WorkError);
        }
        let total = f64::from(credit) + carry;
        let accrued = (total / SECONDS_PER_UNIT).floor() as u64;
        let remainder_seconds = total % SECONDS_PER_UNIT;
        let due = prior_due(slot)
            .checked_add(accrued)
            .filter(|&value| value <= MAX_SAFE)
            .ok_or(WorkError)?;
        if credit > 0.0 && due == MAX_SAFE && remainder_seconds > 0.0 {
            return Err(WorkError);
        }
        staged.push((
            due,
            ClosedWorkAccrual {
                slot,
                accrued,
                remainder_seconds,
            },
        ));
    }

    Ok(staged)
}
