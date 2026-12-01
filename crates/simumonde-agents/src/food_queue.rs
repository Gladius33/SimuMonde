//! One legacy market's service queue. Transactions remain with the account owner.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, PartialEq)]
pub struct FoodReport {
    pub served: Vec<usize>,
    pub wait_seconds: f64,
    pub abandoned: usize,
    pub abandoned_seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodError;

#[derive(Default)]
pub struct FoodQueue {
    waiting: BTreeMap<usize, f64>,
}

#[derive(Debug, Clone, Copy)]
pub struct FoodFrame {
    pub now: f64,
    pub previous: f64,
    pub tick: u64,
    pub population: usize,
}

impl FoodQueue {
    pub fn waiting(&self) -> &BTreeMap<usize, f64> {
        &self.waiting
    }

    pub fn cancel(&mut self, slot: usize) {
        self.waiting.remove(&slot);
    }

    /// Candidates have already passed geometry, hunger and access checks.
    /// A purchase must commit atomically and return true only on success.
    /// Failed purchases do not consume service capacity.
    pub fn serve(
        &mut self,
        f: FoodFrame,
        candidates: &[usize],
        mut purchase: impl FnMut(usize) -> bool,
    ) -> Result<FoodReport, FoodError> {
        if !f.now.is_finite()
            || !f.previous.is_finite()
            || f.previous < 0.0
            || f.now < f.previous
            || f.now > 9_007_199_254_740_991.0 / 8.0
            || f.population == 0
            || self
                .waiting
                .iter()
                .any(|(&i, &t)| i >= f.population || t > f.now)
        {
            return Err(FoodError);
        }
        let mut seen = BTreeSet::new();
        if candidates
            .iter()
            .any(|&i| i >= f.population || !seen.insert(i))
        {
            return Err(FoodError);
        }
        let mut report = FoodReport::default();
        self.waiting.retain(|i, t| {
            if seen.contains(i) {
                true
            } else {
                report.abandoned += 1;
                report.abandoned_seconds += f.now - *t;
                false
            }
        });
        for &i in candidates {
            self.waiting.entry(i).or_insert(f.now);
        }
        let start = (f.tick % f.population as u64) as usize;
        let rank = |i| {
            if i >= start {
                i - start
            } else {
                f.population - (start - i)
            }
        };
        let mut order = candidates.to_vec();
        order.sort_by(|a, b| {
            self.waiting[a]
                .total_cmp(&self.waiting[b])
                .then_with(|| rank(*a).cmp(&rank(*b)))
        });
        let rate = 20.0 / 3.0;
        let budget =
            ((f.now * rate + 1e-7).floor() - (f.previous * rate + 1e-7).floor()).max(0.0) as usize;
        for i in order {
            if report.served.len() == budget {
                break;
            }
            if purchase(i) {
                let since = self.waiting.remove(&i).expect("known candidate");
                report.wait_seconds += f.now - since;
                report.served.push(i);
            }
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historical_market_rotation_and_capacity() {
        let mut q = FoodQueue::default();
        let f = FoodFrame {
            now: 28_800.0,
            previous: 28_798.8,
            tick: 5,
            population: 12,
        };
        let candidates: Vec<_> = (0..12).collect();
        let report = q.serve(f, &candidates, |_| true).unwrap();
        assert_eq!(report.served, [5, 6, 7, 8, 9, 10, 11, 0]);
        assert_eq!(
            q.waiting().keys().copied().collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
    }

    #[test]
    fn failed_purchase_preserves_capacity_and_old_waiting_order() {
        let mut q = FoodQueue::default();
        let mut f = FoodFrame {
            now: 0.0,
            previous: 0.0,
            tick: 0,
            population: 4,
        };
        assert!(q.serve(f, &[1, 2, 3], |_| false).unwrap().served.is_empty());
        f.now = 0.15;
        let r = q.serve(f, &[0, 1, 2], |i| i != 1).unwrap();
        assert_eq!(r.served, [2]);
        assert_eq!(r.abandoned, 1);
        assert_eq!(r.abandoned_seconds, 0.15);
        assert_eq!(r.wait_seconds, 0.15);
        let before = q.waiting().clone();
        assert_eq!(q.serve(f, &[0, 0], |_| true), Err(FoodError));
        assert_eq!(q.waiting(), &before);
    }
}

const MAX_ACCOUNT_VALUE: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodMarket {
    pub cash: u64,
    pub stock: u64,
    pub ledger_seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodBuyer {
    pub wallet: u16,
    pub hunger: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodTerms {
    pub price: u16,
    pub units: u64,
    pub hunger_reduction: u8,
}

/// Explicit transaction terms; price and eligibility policy remain with the
/// reference world adapter. No partial debit or stock mutation on rejection.
impl FoodMarket {
    pub fn purchase(&mut self, buyer: &mut FoodBuyer, terms: FoodTerms) -> bool {
        if terms.units == 0
            || terms.price == 0
            || terms.hunger_reduction == 0
            || buyer.hunger > 100
            || buyer.hunger == 0
            || buyer.wallet < terms.price
            || self.stock < terms.units
            || self.stock > MAX_ACCOUNT_VALUE
            || self.ledger_seq >= MAX_ACCOUNT_VALUE
            || self.cash > MAX_ACCOUNT_VALUE - u64::from(terms.price)
        {
            return false;
        }
        self.cash += u64::from(terms.price);
        self.stock -= terms.units;
        self.ledger_seq += 1;
        buyer.wallet -= terms.price;
        buyer.hunger = buyer.hunger.saturating_sub(terms.hunger_reduction);
        true
    }
}

#[cfg(test)]
mod purchase_tests {
    use super::*;

    #[test]
    fn queue_only_consumes_capacity_for_committed_purchases() {
        let mut q = FoodQueue::default();
        let mut market = FoodMarket {
            cash: 0,
            stock: 1,
            ledger_seq: 0,
        };
        let mut buyers = [
            FoodBuyer {
                wallet: 0,
                hunger: 90,
            },
            FoodBuyer {
                wallet: 10,
                hunger: 90,
            },
            FoodBuyer {
                wallet: 10,
                hunger: 90,
            },
        ];
        let terms = FoodTerms {
            price: 4,
            units: 1,
            hunger_reduction: 42,
        };
        let frame = FoodFrame {
            now: 0.3,
            previous: 0.0,
            tick: 0,
            population: 3,
        };
        let report = q
            .serve(frame, &[0, 1, 2], |i| {
                market.purchase(&mut buyers[i], terms)
            })
            .unwrap();
        assert_eq!(report.served, [1]);
        assert_eq!(buyers[1].hunger, 48);
        assert_eq!(buyers[1].wallet, 6);
        assert_eq!(buyers[2].wallet, 10);
        assert_eq!(market.stock, 0);
        assert_eq!(market.cash, 4);
        assert_eq!(market.ledger_seq, 1);
    }

    #[test]
    fn overflow_and_insufficient_stock_leave_state_unchanged() {
        let mut market = FoodMarket {
            cash: MAX_ACCOUNT_VALUE,
            stock: 1,
            ledger_seq: 0,
        };
        let mut buyer = FoodBuyer {
            wallet: 10,
            hunger: 90,
        };
        let terms = FoodTerms {
            price: 4,
            units: 1,
            hunger_reduction: 42,
        };
        let before = (market, buyer);
        assert!(!market.purchase(&mut buyer, terms));
        assert_eq!((market, buyer), before);
        market.cash = 0;
        market.stock = 0;
        let before = (market, buyer);
        assert!(!market.purchase(&mut buyer, terms));
        assert_eq!((market, buyer), before);
    }
}
