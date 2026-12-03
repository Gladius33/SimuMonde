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
pub struct FoodPurchaseInput {
    pub stock: u64,
    pub price: u64,
    pub cash: u64,
    pub wallet: u64,
    pub partner_wallet: u64,
    pub trust: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodPurchasePlan {
    pub stock: u64,
    pub cash: u64,
    pub wallet: u64,
    pub partner_wallet: u64,
    pub missing: u64,
}

/// Pure port of the historical service-economy purchase planner.
pub fn plan_food_purchase(input: FoodPurchaseInput) -> Option<FoodPurchasePlan> {
    let a = input;
    if [
        a.stock,
        a.price,
        a.cash,
        a.wallet,
        a.partner_wallet,
        a.trust,
    ]
    .into_iter()
    .any(|v| v > MAX_ACCOUNT_VALUE)
        || a.stock == 0
        || a.price == 0
        || a.cash > MAX_ACCOUNT_VALUE - a.price
    {
        return None;
    }
    let missing = a.price.saturating_sub(a.wallet);
    if missing > 0 && (a.trust < 30 || a.partner_wallet < missing) {
        return None;
    }
    Some(FoodPurchasePlan {
        stock: a.stock - 1,
        cash: a.cash + a.price,
        wallet: a.wallet + missing - a.price,
        partner_wallet: a.partner_wallet - missing,
        missing,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodMarket {
    pub cash: u64,
    pub stock: u64,
    pub price: u16,
    pub ledger_seq: u64,
    pub sales: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodBuyer {
    pub wallet: u16,
    pub hunger: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodHousehold {
    pub partner_wallet: u16,
    pub trust: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodAid {
    pub treasury: u64,
    pub spent: u64,
    pub household_transfers: u64,
}

impl FoodMarket {
    /// Compact account adapter for historical purchases. Journal ownership and
    /// place eligibility stay with the caller; a rejection leaves all fields intact.
    pub fn purchase(
        &mut self,
        buyer: &mut FoodBuyer,
        household: Option<&mut FoodHousehold>,
        aid: &mut FoodAid,
        open: bool,
    ) -> bool {
        if !open
            || self.sales >= MAX_ACCOUNT_VALUE
            || self.ledger_seq > MAX_ACCOUNT_VALUE
            || aid.spent > 120
            || aid.treasury > MAX_ACCOUNT_VALUE
            || aid.household_transfers > MAX_ACCOUNT_VALUE
            || buyer.hunger > 100
        {
            return false;
        }
        let partner = household.as_deref().copied();
        let (partner_wallet, trust) = partner
            .map(|p| (u64::from(p.partner_wallet), u64::from(p.trust)))
            .unwrap_or_default();
        if trust > 100 {
            return false;
        }
        let funds = u64::from(buyer.wallet) + if trust >= 30 { partner_wallet } else { 0 };
        let deficit = u64::from(self.price).saturating_sub(funds);
        let subsidy = if buyer.hunger >= 90
            && deficit <= 120 - aid.spent
            && deficit <= aid.treasury.saturating_sub(120)
        {
            deficit
        } else {
            0
        };
        let Some(plan) = plan_food_purchase(FoodPurchaseInput {
            stock: self.stock,
            price: u64::from(self.price),
            cash: self.cash,
            wallet: u64::from(buyer.wallet) + subsidy,
            partner_wallet,
            trust,
        }) else {
            return false;
        };
        let entries = 1 + u64::from(subsidy > 0) + u64::from(plan.missing > 0);
        if self.ledger_seq > MAX_ACCOUNT_VALUE - entries
            || aid.household_transfers > MAX_ACCOUNT_VALUE - plan.missing
        {
            return false;
        }
        self.cash = plan.cash;
        self.stock = plan.stock;
        self.sales += 1;
        self.ledger_seq += entries;
        buyer.wallet = plan.wallet as u16;
        aid.treasury -= subsidy;
        aid.spent += subsidy;
        aid.household_transfers += plan.missing;
        if let Some(partner) = household {
            partner.partner_wallet = plan.partner_wallet as u16;
            if plan.missing > 0 {
                partner.trust = (partner.trust + 2).min(100);
            }
        }
        true
    }

    /// The reference service loop applies hunger reduction only after a purchase.
    pub fn serve_buyer(
        &mut self,
        buyer: &mut FoodBuyer,
        household: Option<&mut FoodHousehold>,
        aid: &mut FoodAid,
        open: bool,
    ) -> bool {
        if buyer.hunger < 50 || !self.purchase(buyer, household, aid, open) {
            return false;
        }
        buyer.hunger = buyer.hunger.saturating_sub(42).max(15);
        true
    }
}

#[cfg(test)]
mod purchase_tests {
    use super::*;

    fn market() -> FoodMarket {
        FoodMarket {
            cash: 0,
            stock: 120,
            price: 2,
            ledger_seq: 0,
            sales: 0,
        }
    }

    fn aid() -> FoodAid {
        FoodAid {
            treasury: 200,
            spent: 0,
            household_transfers: 0,
        }
    }

    // service-economy.test.mjs: independent provider accounts and household
    // purchase conserve money. The independent account and input are unchanged.
    #[test]
    fn historical_purchase_planner() {
        let a = FoodPurchaseInput {
            stock: 3,
            price: 4,
            cash: 7,
            wallet: 1,
            partner_wallet: 8,
            trust: 60,
        };
        let b = FoodPurchaseInput { cash: 99, ..a };
        let p = plan_food_purchase(a).unwrap();
        assert_eq!(
            p,
            FoodPurchasePlan {
                stock: 2,
                cash: 11,
                wallet: 0,
                partner_wallet: 5,
                missing: 3
            }
        );
        assert_eq!(
            p.cash + p.wallet + p.partner_wallet,
            a.cash + a.wallet + a.partner_wallet
        );
        assert_eq!(b.cash, 99);
        assert_eq!(a.stock, 3);
        assert_eq!(
            plan_food_purchase(FoodPurchaseInput { trust: 29, ..a }),
            None
        );
        assert_eq!(
            plan_food_purchase(FoodPurchaseInput {
                cash: MAX_ACCOUNT_VALUE,
                ..a
            }),
            None
        );
    }

    #[test]
    fn household_and_targeted_aid_preserve_cash() {
        let mut m = market();
        let mut a = aid();
        let mut buyer = FoodBuyer {
            wallet: 0,
            hunger: 95,
        };
        let mut partner = FoodHousehold {
            partner_wallet: 1,
            trust: 50,
        };
        assert!(m.purchase(&mut buyer, Some(&mut partner), &mut a, true));
        assert_eq!(a.spent, 1);
        assert_eq!(a.treasury, 199);
        assert_eq!(a.household_transfers, 1);
        assert_eq!(partner.partner_wallet, 0);
        assert_eq!(partner.trust, 52);
        assert_eq!(buyer.wallet, 0);
        assert_eq!(m.cash + a.treasury, 201);
        assert_eq!(m.ledger_seq, 3);
        assert_eq!(m.sales, 1);
        assert_eq!(buyer.hunger, 95);
    }

    #[test]
    fn invalid_purchase_is_atomic_and_service_has_hunger_floor() {
        let mut m = market();
        let mut a = aid();
        let mut buyer = FoodBuyer {
            wallet: 0,
            hunger: 95,
        };
        a.spent = 119;
        let before = (m, a, buyer);
        assert!(!m.purchase(&mut buyer, None, &mut a, true));
        assert_eq!((m, a, buyer), before);
        a.spent = 0;
        a.treasury = 121;
        let before = (m, a, buyer);
        assert!(!m.purchase(&mut buyer, None, &mut a, true));
        assert_eq!((m, a, buyer), before);
        buyer.wallet = 2;
        buyer.hunger = 50;
        assert!(m.serve_buyer(&mut buyer, None, &mut a, true));
        assert_eq!(buyer.hunger, 15);
        assert_eq!(m.stock, 119);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WholesaleInput {
    pub stock: u64,
    pub target: u64,
    pub supplier_stock: u64,
    pub cash: u64,
    pub supplier_cash: u64,
    pub connected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WholesalePlan {
    pub demand: u64,
    pub quantity: u64,
    pub stock: u64,
    pub supplier_stock: u64,
    pub cash: u64,
    pub supplier_cash: u64,
}

/// Historical one-unit wholesale price. Cash is the caller's spendable balance.
pub fn plan_wholesale(a: WholesaleInput) -> Result<WholesalePlan, FoodError> {
    if [a.stock, a.target, a.supplier_stock, a.cash, a.supplier_cash]
        .into_iter()
        .any(|v| v > MAX_ACCOUNT_VALUE)
    {
        return Err(FoodError);
    }
    let demand = a
        .target
        .saturating_sub(a.stock)
        .min(a.supplier_stock)
        .min(a.cash);
    let quantity = if a.connected {
        demand.min(MAX_ACCOUNT_VALUE - a.supplier_cash)
    } else {
        0
    };
    Ok(WholesalePlan {
        demand,
        quantity,
        stock: a.stock + quantity,
        supplier_stock: a.supplier_stock - quantity,
        cash: a.cash - quantity,
        supplier_cash: a.supplier_cash + quantity,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WholesaleSupplier {
    pub stock: u64,
    pub cash: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestockReport {
    pub quantity: u64,
    pub blocked_demand: u64,
    pub price_changed: bool,
}

impl FoodMarket {
    /// Reserve is supplied by the payroll owner. The caller owns causal and
    /// ledger records; sequence capacity is checked before moving cash.
    pub fn restock(
        &mut self,
        supplier: &mut WholesaleSupplier,
        reserve: u64,
        open: bool,
        connected: bool,
    ) -> Result<RestockReport, FoodError> {
        if self.cash > MAX_ACCOUNT_VALUE
            || self.ledger_seq > MAX_ACCOUNT_VALUE
            || reserve > MAX_ACCOUNT_VALUE
        {
            return Err(FoodError);
        }
        let mut report = RestockReport {
            quantity: 0,
            blocked_demand: 0,
            price_changed: false,
        };
        if !open {
            return Ok(report);
        }
        let cash = if connected && self.stock < 120 && supplier.stock > 0 {
            self.cash.saturating_sub(reserve)
        } else {
            self.cash
        };
        let plan = plan_wholesale(WholesaleInput {
            stock: self.stock,
            target: 120,
            supplier_stock: supplier.stock,
            cash,
            supplier_cash: supplier.cash,
            connected: connected && self.ledger_seq < MAX_ACCOUNT_VALUE,
        })?;
        report.quantity = plan.quantity;
        if !connected {
            report.blocked_demand = plan.demand;
        }
        let price = if plan.stock < 20 {
            4
        } else if plan.stock < 60 {
            3
        } else {
            2
        };
        report.price_changed = self.price != price;
        self.price = price;
        self.stock = plan.stock;
        self.cash -= plan.quantity;
        self.ledger_seq += u64::from(plan.quantity > 0);
        supplier.stock = plan.supplier_stock;
        supplier.cash = plan.supplier_cash;
        Ok(report)
    }
}

#[cfg(test)]
mod wholesale_tests {
    use super::*;

    #[test]
    fn historical_wholesale_planner() {
        let a = WholesaleInput {
            stock: 10,
            target: 120,
            supplier_stock: 50,
            cash: 15,
            supplier_cash: 3,
            connected: true,
        };
        let p = plan_wholesale(a).unwrap();
        assert_eq!(p.quantity, 15);
        assert_eq!(p.stock + p.supplier_stock, 60);
        assert_eq!(p.cash + p.supplier_cash, 18);
        let mut b = a;
        b.connected = false;
        assert_eq!(plan_wholesale(b).unwrap().quantity, 0);
        b = a;
        b.supplier_cash = MAX_ACCOUNT_VALUE - 1;
        assert_eq!(plan_wholesale(b).unwrap().quantity, 1);
        b = a;
        b.cash = u64::MAX;
        assert_eq!(plan_wholesale(b), Err(FoodError));
    }

    #[test]
    fn procurement_protects_payroll_and_reports_blocked_supply() {
        let mut m = FoodMarket {
            cash: 20,
            stock: 10,
            price: 2,
            ledger_seq: 0,
            sales: 0,
        };
        let mut s = WholesaleSupplier {
            cash: 0,
            stock: 100,
        };
        let r = m.restock(&mut s, 10, true, true).unwrap();
        assert_eq!(r.quantity, 10);
        assert_eq!(m.cash, 10);
        assert_eq!(m.stock, 20);
        assert_eq!(m.price, 3);
        assert_eq!(s.cash, 10);
        assert_eq!(s.stock, 90);
        assert_eq!(m.restock(&mut s, 10, true, true).unwrap().quantity, 0);
        let r = m.restock(&mut s, 10, true, false).unwrap();
        assert_eq!(r.blocked_demand, 10);
        assert_eq!(r.quantity, 0);
        assert_eq!(m.ledger_seq, 1);
        let before = (m, s);
        assert_eq!(m.restock(&mut s, 0, false, true).unwrap().quantity, 0);
        assert_eq!((m, s), before);
    }
}

/// Restore a food queue from a saved simulation checkpoint.
/// Validate the complete snapshot before replacing any existing state.
impl FoodQueue {
    pub fn restore_waiting(
        &mut self,
        population: usize,
        now: f64,
        entries: &[(usize, f64)],
    ) -> Result<(), FoodError> {
        if population == 0 || !now.is_finite() || now < 0.0 || now > 9_007_199_254_740_991.0 / 8.0 {
            return Err(FoodError);
        }
        let mut staged = BTreeMap::new();
        for &(slot, since) in entries {
            if slot >= population
                || !since.is_finite()
                || since < 0.0
                || since > now
                || staged.insert(slot, since).is_some()
            {
                return Err(FoodError);
            }
        }
        self.waiting = staged;
        Ok(())
    }
}

#[cfg(test)]
mod checkpoint_tests {
    use super::*;

    #[test]
    fn restored_food_wait_preserves_fifo_and_rejects_bad_snapshot() {
        let mut queue = FoodQueue::default();
        queue
            .restore_waiting(3, 10.0, &[(2, 1.0), (0, 5.0)])
            .unwrap();
        let before = queue.waiting().clone();
        for entries in [
            vec![(0, 1.0), (0, 2.0)],
            vec![(3, 1.0)],
            vec![(1, f64::NAN)],
            vec![(1, 11.0)],
            vec![(1, -1.0)],
        ] {
            assert_eq!(queue.restore_waiting(3, 10.0, &entries), Err(FoodError));
            assert_eq!(queue.waiting(), &before);
        }
        let frame = FoodFrame {
            now: 10.15,
            previous: 10.0,
            tick: 0,
            population: 3,
        };
        let report = queue.serve(frame, &[0, 1, 2], |_| true).unwrap();
        assert_eq!(report.served, [2]);
        assert_eq!(queue.waiting().get(&0), Some(&5.0));
    }
}

/// One market request in the caller's deterministic procurement order.
#[derive(Debug, Clone, Copy)]
pub struct RestockRequest {
    pub market: usize,
    pub reserve: u64,
    pub open: bool,
    pub connected: bool,
}

/// Multiple markets share a single supplier. Stage touched accounts only.
/// Ledger counters remain local to each market; the caller owns the journal.
pub fn restock_batch(
    markets: &mut [FoodMarket],
    supplier: &mut WholesaleSupplier,
    requests: &[RestockRequest],
) -> Result<Vec<RestockReport>, FoodError> {
    if supplier.cash > MAX_ACCOUNT_VALUE || supplier.stock > MAX_ACCOUNT_VALUE {
        return Err(FoodError);
    }
    let mut next_supplier = *supplier;
    let mut seen = BTreeSet::new();
    let mut staged = Vec::with_capacity(requests.len());
    let mut reports = Vec::with_capacity(requests.len());
    for r in requests {
        if !seen.insert(r.market) {
            return Err(FoodError);
        }
        let mut market = *markets.get(r.market).ok_or(FoodError)?;
        if market.stock > MAX_ACCOUNT_VALUE || market.sales > MAX_ACCOUNT_VALUE {
            return Err(FoodError);
        }
        reports.push(market.restock(&mut next_supplier, r.reserve, r.open, r.connected)?);
        staged.push((r.market, market));
    }
    for (slot, market) in staged {
        markets[slot] = market;
    }
    *supplier = next_supplier;
    Ok(reports)
}

#[cfg(test)]
mod shared_supply_tests {
    use super::*;

    #[test]
    fn markets_share_supply_and_bad_later_request_rolls_back() {
        let mut markets = [FoodMarket {
            cash: 10,
            stock: 0,
            price: 2,
            ledger_seq: 0,
            sales: 0,
        }; 2];
        let mut supplier = WholesaleSupplier { stock: 12, cash: 0 };
        let a = RestockRequest {
            market: 0,
            reserve: 2,
            open: true,
            connected: true,
        };
        let b = RestockRequest { market: 1, ..a };
        let before = (markets, supplier);
        assert_eq!(
            restock_batch(&mut markets, &mut supplier, &[a, a]),
            Err(FoodError)
        );
        assert_eq!((markets, supplier), before);
        let reports = restock_batch(&mut markets, &mut supplier, &[a, b]).unwrap();
        assert_eq!(reports[0].quantity, 8);
        assert_eq!(reports[1].quantity, 4);
        assert_eq!(supplier.stock, 0);
        assert_eq!(supplier.cash, 12);
        assert_eq!(markets[0].cash + markets[1].cash + supplier.cash, 20);
        assert_eq!(markets[0].stock + markets[1].stock, 12);
    }
}

pub struct FoodServiceAccounts<'a> {
    pub market: &'a mut FoodMarket,
    pub buyers: &'a mut [FoodBuyer],
    pub trust: &'a mut [u8],
    pub aid: &'a mut FoodAid,
    pub open: bool,
}

impl FoodQueue {
    /// Serve one market against shared, paired household wallets and municipal aid.
    /// Slots are paired by XOR 1; the final odd slot has no partner.
    /// Malformed frame or account shape is rejected before any purchase.
    pub fn serve_accounts(
        &mut self,
        frame: FoodFrame,
        candidates: &[usize],
        accounts: FoodServiceAccounts<'_>,
    ) -> Result<FoodReport, FoodError> {
        let FoodServiceAccounts {
            market,
            buyers,
            trust,
            aid,
            open,
        } = accounts;
        if buyers.len() != frame.population
            || trust.len() != frame.population.div_ceil(2)
            || buyers.iter().any(|b| b.hunger > 100)
            || trust.iter().any(|&t| t > 100)
            || aid.spent > 120
            || aid.treasury > MAX_ACCOUNT_VALUE
            || aid.household_transfers > MAX_ACCOUNT_VALUE
            || market.cash > MAX_ACCOUNT_VALUE
            || market.stock > MAX_ACCOUNT_VALUE
            || market.sales > MAX_ACCOUNT_VALUE
            || market.ledger_seq > MAX_ACCOUNT_VALUE
        {
            return Err(FoodError);
        }
        self.serve(frame, candidates, |slot| {
            let mut buyer = buyers[slot];
            let partner = slot ^ 1;
            let mut household = buyers.get(partner).map(|p| FoodHousehold {
                partner_wallet: p.wallet,
                trust: trust[slot / 2],
            });
            if !market.serve_buyer(&mut buyer, household.as_mut(), aid, open) {
                return false;
            }
            buyers[slot] = buyer;
            if let Some(h) = household {
                buyers[partner].wallet = h.partner_wallet;
                trust[slot / 2] = h.trust;
            }
            true
        })
    }
}

#[cfg(test)]
mod shared_food_service_tests {
    use super::*;

    #[test]
    fn paired_buyers_share_real_wallet_and_aid() {
        let mut queue = FoodQueue::default();
        let mut market = FoodMarket {
            cash: 0,
            stock: 3,
            price: 2,
            ledger_seq: 0,
            sales: 0,
        };
        let mut buyers = [
            FoodBuyer {
                wallet: 0,
                hunger: 95,
            },
            FoodBuyer {
                wallet: 2,
                hunger: 60,
            },
            FoodBuyer {
                wallet: 0,
                hunger: 95,
            },
        ];
        let mut trust = [60, 60];
        let mut aid = FoodAid {
            treasury: 122,
            spent: 0,
            household_transfers: 0,
        };
        let frame = FoodFrame {
            now: 1.0,
            previous: 0.0,
            tick: 0,
            population: 3,
        };
        let report = queue
            .serve_accounts(
                frame,
                &[0, 1, 2],
                FoodServiceAccounts {
                    market: &mut market,
                    buyers: &mut buyers,
                    trust: &mut trust,
                    aid: &mut aid,
                    open: true,
                },
            )
            .unwrap();
        assert_eq!(report.served, [0, 2]);
        assert_eq!(market.cash, 4);
        assert_eq!(market.stock, 1);
        assert_eq!(aid.treasury, 120);
        assert_eq!(aid.household_transfers, 2);
        assert_eq!(trust, [62, 60]);
        assert_eq!(buyers.map(|b| b.wallet), [0, 0, 0]);
        assert_eq!(buyers.map(|b| b.hunger), [53, 60, 53]);
        assert!(queue.waiting().contains_key(&1));
        let before = (market, buyers, trust, aid, queue.waiting().clone());
        assert_eq!(
            queue.serve_accounts(
                frame,
                &[1, 1],
                FoodServiceAccounts {
                    market: &mut market,
                    buyers: &mut buyers,
                    trust: &mut trust,
                    aid: &mut aid,
                    open: true,
                },
            ),
            Err(FoodError)
        );
        assert_eq!(
            (market, buyers, trust, aid, queue.waiting().clone()),
            before
        );
    }
}

/// Only the two historical markets can use payroll-backed food procurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketBranch {
    Central,
    East,
}

impl MarketBranch {
    fn firm(self) -> crate::wage::Firm {
        match self {
            Self::Central => crate::wage::Firm::Market,
            Self::East => crate::wage::Firm::EastMarket,
        }
    }
}

/// A market account's slot and historical identity for this procurement batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayrollRestockRequest {
    pub market: usize,
    pub branch: MarketBranch,
    pub open: bool,
    pub connected: bool,
}

/// Use each market's derived reserve against a shared supplier. A branch and
/// an account slot may each appear at most once, even when closed. Requests
/// allocate stock in input order; an invalid batch leaves all accounts intact.
pub fn restock_batch_from_payroll(
    markets: &mut [FoodMarket],
    supplier: &mut WholesaleSupplier,
    payroll: &crate::wage::claim_index::PayrollReserves,
    requests: &[PayrollRestockRequest],
) -> Result<Vec<RestockReport>, FoodError> {
    if requests.len() > 2
        || matches!(requests, [a, b] if a.branch == b.branch || a.market == b.market)
    {
        return Err(FoodError);
    }
    let requests: Vec<_> = requests
        .iter()
        .map(|r| RestockRequest {
            market: r.market,
            reserve: payroll.for_firm(r.branch.firm()).reserve,
            open: r.open,
            connected: r.connected,
        })
        .collect();
    restock_batch(markets, supplier, &requests)
}

impl FoodMarket {
    /// Spend only the cash above this market's derived payroll reserve.
    /// The caller owns market identities; the provision is calculated from
    /// unchanged payroll data, which this purchase cannot modify.
    pub fn restock_from_payroll(
        &mut self,
        supplier: &mut WholesaleSupplier,
        payroll: &crate::wage::claim_index::PayrollReserves,
        branch: MarketBranch,
        open: bool,
        connected: bool,
    ) -> Result<RestockReport, FoodError> {
        self.restock(
            supplier,
            payroll.for_firm(branch.firm()).reserve,
            open,
            connected,
        )
    }
}

/// Inputs to the native payroll-first procurement cycle for one market.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarketCashCycle {
    pub branch: MarketBranch,
    pub open: bool,
    pub connected: bool,
}

/// The debtor owns payroll history, but its cash and ledger sequence must agree
/// with the market before a cycle and are synchronized again upon success.
pub struct MarketPayroll<'a> {
    pub debtor: &'a mut crate::wage::claim_index::PayrollSettlement,
    pub claims: &'a mut crate::wage::claim_index::ClaimIndex,
    pub wallets: &'a mut [u16],
    pub assignments: &'a [Option<crate::wage::Firm>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarketCashReport {
    pub wages: u64,
    pub procurement: RestockReport,
}

impl FoodMarket {
    /// Settle indexed wage arrears first, then protect the remaining reserve
    /// during procurement. A closed market can still pay arrears, unless
    /// liquidating; its supplies are never restocked while closed.
    /// No balances, claims or stock are published unless both phases succeed.
    pub fn payroll_cash_cycle(
        &mut self,
        supplier: &mut WholesaleSupplier,
        cycle: MarketCashCycle,
        payroll: MarketPayroll<'_>,
    ) -> Result<MarketCashReport, FoodError> {
        self.payroll_cash_cycle_with(supplier, cycle, payroll, |_| Ok(()))
            .map(|(_, report)| report)
    }

    fn payroll_cash_cycle_with<T>(
        &mut self,
        supplier: &mut WholesaleSupplier,
        cycle: MarketCashCycle,
        payroll: MarketPayroll<'_>,
        stage: impl FnOnce(&mut crate::wage::claim_index::ClaimIndex) -> Result<T, FoodError>,
    ) -> Result<(T, MarketCashReport), FoodError> {
        use crate::wage::claim_index::ClaimIndex;
        let MarketPayroll {
            debtor,
            claims,
            wallets,
            assignments,
        } = payroll;
        if debtor.firm != cycle.branch.firm()
            || debtor.account.cash != self.cash
            || debtor.account.ledger_seq != self.ledger_seq
            || assignments.len() != wallets.len()
        {
            return Err(FoodError);
        }

        // Verify that the payroll owner and wallet column use the same
        // population before staging from its sparse snapshot.
        let mut next_claims = ClaimIndex::new(wallets.len()).map_err(|_| FoodError)?;
        claims.reserves(assignments).map_err(|_| FoodError)?;
        next_claims
            .restore(&claims.snapshot().collect::<Vec<_>>())
            .map_err(|_| FoodError)?;
        let staged = stage(&mut next_claims)?;
        let mut next_debtor = *debtor;
        let mut next_wallets = wallets.to_vec();
        let wages = next_claims
            .settle(
                debtor.firm,
                &mut next_debtor.account,
                &mut next_wallets,
                debtor.liquidating,
            )
            .map_err(|_| FoodError)?;
        let reserve = next_claims.reserves(assignments).map_err(|_| FoodError)?;

        let mut next_market = *self;
        let mut next_supplier = *supplier;
        next_market.cash = next_debtor.account.cash;
        next_market.ledger_seq = next_debtor.account.ledger_seq;
        let procurement = next_market.restock_from_payroll(
            &mut next_supplier,
            &reserve,
            cycle.branch,
            cycle.open && !debtor.liquidating,
            cycle.connected,
        )?;
        next_debtor.account.cash = next_market.cash;
        next_debtor.account.ledger_seq = next_market.ledger_seq;

        *self = next_market;
        *supplier = next_supplier;
        *debtor = next_debtor;
        *claims = next_claims;
        wallets.copy_from_slice(&next_wallets);
        Ok((staged, MarketCashReport { wages, procurement }))
    }
}

mod work_cycle;
pub use work_cycle::{ClosedMarketWork, MarketWorkReport};

mod staff;
pub use staff::{
    EastMarketStaffCycle, EastMarketStaffing, MarketAvailability, MarketOperatingState,
    MarketStaffAdvance, release_east_market_workers,
};

mod period;
pub use period::{MarketPeriodPolicy, MarketPeriodReport, TimedMarketPayroll};

mod period_checkpoint;
pub use period_checkpoint::{
    MarketCheckpointFileError, MarketPeriodCheckpoint, MarketPeriodRuntime, MarketPeriodState,
};

pub mod legacy_economy;

mod continuity;
pub use continuity::{
    FoodContinuity, FoodContinuityPolicy, FoodContinuityState, FoodRescue, FoodRescueCheckpoint,
    FoodRescueCustomer, FoodRescueFileError, FoodRescuePurchase,
};

pub mod fiscal;

#[cfg(feature = "navigation")]
pub mod regional_supply;
