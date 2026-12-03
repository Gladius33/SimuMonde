#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        FoodMarket, WholesaleSupplier,
        regional_supply::{
            PairedMarketAccounts, PairedMarketPeriod, PairedMarketPhase, PairedMarketPolicy,
            PairedMarketStep, RegionalSupplyError,
        },
    },
    road::RoadNetwork,
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
    },
};

const OPEN: PairedMarketPolicy = PairedMarketPolicy {
    farm_open: true,
    central_open: true,
    east_open: true,
};
const MAX_SAFE: u64 = 9_007_199_254_740_991;

struct Economy {
    phase: PairedMarketPeriod,
    roads: RoadNetwork,
    funds: [FoodMarket; 2],
    debtors: [PayrollSettlement; 2],
    farm: WholesaleSupplier,
    claims: ClaimIndex,
    wallets: [u16; 2],
}

impl Economy {
    fn new() -> Self {
        let funds = [16, 14].map(|cash| FoodMarket {
            cash,
            stock: 0,
            price: 4,
            ledger_seq: 0,
            sales: 0,
        });
        let mut claims = ClaimIndex::new(2).unwrap();
        claims.set(Firm::Market, 0, 4).unwrap();
        claims.set(Firm::EastMarket, 0, 5).unwrap();
        Self {
            phase: PairedMarketPeriod::from_phase(PairedMarketPhase {
                last_period: 0,
                observed_through: 0,
                blocked_periods: 0,
            })
            .unwrap(),
            roads: RoadNetwork::default(),
            funds,
            debtors: std::array::from_fn(|i| PayrollSettlement {
                firm: [Firm::Market, Firm::EastMarket][i],
                liquidating: false,
                account: ArrearsAccount {
                    cash: funds[i].cash,
                    cursor: 0,
                    wages_paid: 0,
                    ledger_seq: 0,
                },
            }),
            farm: WholesaleSupplier { cash: 0, stock: 8 },
            claims,
            wallets: [100; 2],
        }
    }

    fn advance(
        &mut self,
        now: u64,
        policy: PairedMarketPolicy,
    ) -> Result<Option<PairedMarketStep>, RegionalSupplyError> {
        self.phase.advance(
            now,
            &self.roads,
            policy,
            PairedMarketAccounts {
                balances: &mut self.funds,
                debtors: &mut self.debtors,
                supplier: &mut self.farm,
                claims: &mut self.claims,
                wallets: &mut self.wallets,
                assignments: &[Some(Firm::Market), Some(Firm::EastMarket)],
            },
        )
    }

    fn money(&self) -> u64 {
        self.funds.iter().map(|m| m.cash).sum::<u64>()
            + self.farm.cash
            + self.wallets.map(u64::from).iter().sum::<u64>()
    }

    fn observe(&self, label: &str, step: Option<&PairedMarketStep>) {
        // Observed from archived World.restockMarket(Central), both booked
        // wage settlements, then restockMarket(East), not a whole JS tick.
        let expected: Vec<u64> =
            include_str!("../../../fixtures/paired-market-period-v0.4.126.tsv")
                .lines()
                .skip(1)
                .filter_map(|line| line.split_once('\t'))
                .find(|(row, _)| *row == label)
                .unwrap()
                .1
                .split('\t')
                .map(|value| value.parse().unwrap())
                .collect();
        let [central, east] = self.funds;
        let got = |i: usize| step.map_or(0, |step| step.procurement[i].quantity);
        assert_eq!(
            [
                central.cash,
                central.stock,
                east.cash,
                east.stock,
                self.farm.cash,
                self.farm.stock,
                self.wallets[0].into(),
                self.wallets[1].into(),
                self.claims.claim(Firm::Market, 0).unwrap_or(0),
                self.claims.claim(Firm::EastMarket, 0).unwrap_or(0),
                self.phase.checkpoint().blocked_periods,
                got(0),
                got(1),
            ],
            expected[..],
            "{label}",
        );
        assert_eq!(self.money(), 230);
    }
}

#[test]
fn shared_stock_liquidity_and_real_route_match_archived_paired_postings() {
    let mut system = Economy::new();
    assert_eq!(system.advance(299, OPEN).unwrap(), None);
    system.observe("start", None);
    let at = system.advance(300, OPEN).unwrap().unwrap();
    assert_eq!(at.period_end, 300);
    assert_eq!(at.wages, [4, 5]);
    assert!(!at.freight_route.is_empty());
    assert_eq!(system.debtors[0].account.cash, 6);
    assert_eq!(system.debtors[1].account.cash, 7);
    system.observe("scarce", Some(&at));
    assert_eq!(system.advance(300, OPEN).unwrap(), None);
    system.observe("scarce", Some(&at));

    // The independent farm posts a live crop between due observations.
    system.farm.stock += 10;
    system.roads.set_closed(1, 10, true).unwrap();
    let blocked = system.advance(600, OPEN).unwrap().unwrap();
    assert!(blocked.freight_route.is_empty());
    assert!(
        blocked
            .procurement
            .iter()
            .all(|report| report.blocked_demand > 0)
    );
    system.observe("blocked", Some(&blocked));
    let checkpoint = system.phase.checkpoint();
    let closures = system.roads.closure_checkpoint();
    let mut restored_roads = RoadNetwork::default();
    restored_roads.restore_closures(&closures).unwrap();
    restored_roads.set_closed(1, 10, false).unwrap();
    system.roads = restored_roads;
    system.phase = PairedMarketPeriod::from_phase(checkpoint).unwrap();

    let reopen = system.advance(900, OPEN).unwrap().unwrap();
    assert!(!reopen.freight_route.is_empty());
    assert_eq!(reopen.wages, [0; 2]);
    assert_eq!(system.debtors[0].account.cash, 6);
    assert_eq!(system.debtors[1].account.cash, 6);
    system.observe("reopen", Some(&reopen));
    assert!(system.advance(899, OPEN).is_err());
    assert!(system.advance(1500, OPEN).is_err());
    assert_eq!(system.phase.checkpoint().last_period, 900);
}

#[test]
fn bad_late_east_payroll_and_shortage_overflow_roll_back_both_branches() {
    let mut system = Economy::new();
    system.debtors[1].account.cursor = 2;
    let before = system.funds;
    assert!(system.advance(300, OPEN).is_err());
    assert_eq!(system.phase.checkpoint().last_period, 0);
    assert_eq!(system.funds, before);
    assert_eq!(system.debtors[0].account.wages_paid, 0);
    assert_eq!(system.claims.claim(Firm::Market, 0), Some(4));
    assert_eq!(system.wallets, [100; 2]);
    system.debtors[1].account.cursor = 0;

    system.phase = PairedMarketPeriod::from_phase(PairedMarketPhase {
        blocked_periods: MAX_SAFE,
        ..system.phase.checkpoint()
    })
    .unwrap();
    system.roads.set_closed(1, 10, true).unwrap();
    let debtors = system.debtors;
    assert_eq!(
        system.advance(300, OPEN),
        Err(RegionalSupplyError::CounterOverflow)
    );
    assert_eq!(system.funds, before);
    assert_eq!(system.debtors, debtors);
    assert_eq!(system.claims.claim(Firm::Market, 0), Some(4));
    assert_eq!(system.claims.claim(Firm::EastMarket, 0), Some(5));
    assert_eq!(system.wallets, [100; 2]);
    assert_eq!(system.farm, WholesaleSupplier { cash: 0, stock: 8 });
    assert_eq!(system.phase.checkpoint().observed_through, 0);
    // Repair the route, no longer incrementing the full shortage counter.
    system.roads.set_closed(1, 10, false).unwrap();
    assert_eq!(system.advance(300, OPEN).unwrap().unwrap().wages, [4, 5]);
}

#[test]
fn closing_one_outlet_never_spends_its_cash_on_another_firms_deliveries() {
    let mut system = Economy::new();
    let received = system
        .advance(
            300,
            PairedMarketPolicy {
                central_open: false,
                ..OPEN
            },
        )
        .unwrap()
        .unwrap();
    assert_eq!(received.wages, [4, 5]); // booked liabilities still paid by their own debtor
    assert_eq!(received.procurement.map(|report| report.quantity), [0, 3]);
    assert_eq!(system.debtors[0].account.cash, 12);
    assert_eq!(system.debtors[1].account.cash, 6);
    assert_eq!(system.money(), 230);
    assert_eq!(
        system
            .advance(
                600,
                PairedMarketPolicy {
                    farm_open: false,
                    ..OPEN
                }
            )
            .unwrap()
            .unwrap()
            .procurement
            .map(|report| report.quantity),
        [0, 0]
    );
}
