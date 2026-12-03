#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        EastMarketStaffCycle, FoodAid, FoodContinuity, FoodContinuityState, FoodMarket,
        MarketAvailability, MarketBranch, MarketOperatingState, MarketPeriodCheckpoint,
        MarketPeriodRuntime, MarketPeriodState, WholesaleSupplier,
        fiscal::{
            DailyLevy, EssentialAidBudget, EssentialArrearsAccount, EssentialPayrollPeriod,
            FiscalLedger, PublicBudgetAccounts, PublicBudgetEpoch, PublicBudgetSnapshot,
            RegionalEssentialAccounts, RegionalEssentialAdvance, RegionalPublicBudgets,
        },
        regional_supply::{
            RegionalPayrollPolicy, RegionalSupply, RegionalSupplyCheckpoint, RegionalSupplyError,
        },
    },
    road::RoadNetwork,
    wage::{
        ArrearsAccount, Firm,
        claim_index::{IndexedClaim, PayrollSettlement},
    },
};

const MAX_SAFE: u64 = 9_007_199_254_740_991;

fn account(firm: Firm, cash: u64) -> PayrollSettlement {
    PayrollSettlement {
        firm,
        liquidating: false,
        account: ArrearsAccount {
            cash,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        },
    }
}

struct Runtime {
    region: RegionalSupply,
    market: MarketPeriodRuntime,
    public: FiscalLedger,
    essential: EssentialPayrollPeriod,
    farm: PayrollSettlement,
    clinic: PayrollSettlement,
}

impl Runtime {
    fn new(global_seq: u64) -> Self {
        let market = FoodMarket {
            cash: 200,
            stock: 0,
            price: 4,
            ledger_seq: 0,
            sales: 0,
        };
        let farm = WholesaleSupplier { cash: 0, stock: 10 };
        let region = RegionalSupply::from_checkpoint(RegionalSupplyCheckpoint {
            branch: MarketBranch::Central,
            closures: RoadNetwork::default().closure_checkpoint(),
            market,
            farm,
            blocked_periods: 0,
        })
        .unwrap();
        let claims = [
            (Firm::Farm, 0, 4),
            (Firm::Clinic, 1, 5),
            (Firm::Market, 0, 9),
            (Firm::Market, 1, 4),
        ]
        .map(|(firm, slot, due)| IndexedClaim { firm, slot, due })
        .to_vec();
        let market = MarketPeriodRuntime::from_checkpoint(MarketPeriodCheckpoint {
            state: MarketPeriodState {
                branch: MarketBranch::Central,
                clock: EastMarketStaffCycle::new(86_100),
                market,
                supplier: farm,
                debtor: account(Firm::Market, 200),
                wallets: vec![u16::MAX - 4, 100],
                assignments: vec![None; 2],
                east_work_seconds: vec![0.0; 2],
                east_working: vec![false; 2],
                credits: vec![0.0; 2],
                remainders: vec![0.0; 2],
            },
            claims,
        })
        .unwrap();
        Self {
            region,
            market,
            public: FiscalLedger::from_legacy_without_tax(130, global_seq, 86_100).unwrap(),
            essential: EssentialPayrollPeriod::from_snapshot(
                0,
                EssentialAidBudget::from_spent(120, 120).unwrap(),
                86_100,
            )
            .unwrap(),
            farm: account(Firm::Farm, 0),
            clinic: account(Firm::Clinic, 0),
        }
    }

    fn advance(&mut self, time: u64) -> RegionalEssentialAdvance {
        self.region
            .advance_linked_essential_fiscal(
                time,
                RegionalPayrollPolicy {
                    market_open: true,
                    staffing: MarketOperatingState {
                        central: MarketAvailability::Open,
                        east: MarketAvailability::Absent,
                    },
                },
                &[],
                RegionalEssentialAccounts {
                    market: &mut self.market,
                    public: &mut self.public,
                    essential: &mut self.essential,
                    farm: &mut self.farm,
                    clinic: EssentialArrearsAccount {
                        payroll: &mut self.clinic,
                        open: true,
                    },
                    other_market: None,
                },
            )
            .unwrap()
    }

    fn money(&self) -> u64 {
        let s = self.market.checkpoint().state;
        self.farm.account.cash
            + self.clinic.account.cash
            + s.market.cash
            + self.public.checkpoint().treasury
            + s.wallets.iter().map(|&w| u64::from(w)).sum::<u64>()
    }
}

#[test]
fn shared_wallets_and_treasury_across_the_actual_due_cycle() {
    // Native composition of measured historical slices (arrears funding,
    // protected market procurement, and daily levy), not JS tick parity.
    let mut r = Runtime::new(0);
    let initial_money = r.money();
    assert_eq!(r.advance(86_399), RegionalEssentialAdvance::ObservedOnly);
    assert_eq!(r.public.checkpoint().treasury, 130);
    assert_eq!(r.essential.snapshot().1.spent(), [120, 120]);

    let RegionalEssentialAdvance::Committed(report) = r.advance(86_400) else {
        panic!("expected due commit")
    };
    assert!(report.essential.renewed);
    assert_eq!(report.essential.wages, [4, 5]);
    assert_eq!(
        report
            .essential
            .funding
            .iter()
            .map(|item| item.amount)
            .collect::<Vec<_>>(),
        [4, 5]
    );
    assert_eq!(report.regional.regional.period.market.cash.wages, 4);
    assert_eq!(
        report
            .regional
            .regional
            .period
            .market
            .cash
            .procurement
            .quantity,
        10
    );
    let DailyLevy::Collected { total, entries } = report.regional.tax else {
        panic!("expected tax")
    };
    assert_eq!(total, 2);
    assert_eq!(entries[0].sequence, 7);
    let p = r.market.checkpoint();
    assert_eq!(p.state.wallets, [u16::MAX, 109]);
    assert_eq!(
        p.claims,
        [IndexedClaim {
            firm: Firm::Market,
            slot: 0,
            due: 9
        }]
    );
    assert_eq!(p.state.supplier.cash, 10);
    assert_eq!(p.state.supplier, r.region.checkpoint().farm);
    assert_eq!(r.farm.account.cash, 10);
    assert_eq!(r.clinic.account.cash, 0);
    assert_eq!(p.state.market.cash, 184);
    assert_eq!(p.state.debtor.account.cash, 184);
    assert_eq!(r.public.checkpoint().treasury, 123);
    assert_eq!(r.money(), initial_money);

    assert_eq!(r.advance(86_400), RegionalEssentialAdvance::ObservedOnly);
    let RegionalEssentialAdvance::Committed(next) = r.advance(86_700) else {
        panic!("expected next period")
    };
    assert!(!next.essential.renewed);
    assert!(next.essential.funding.is_empty());
    assert_eq!(next.essential.wages, [0; 2]);
    assert_eq!(next.regional.tax, DailyLevy::NotDue);
    assert_eq!(r.public.checkpoint().ledger_seq, 7);
    assert_eq!(r.money(), initial_money);
}

#[test]
fn late_tax_sequence_exhaustion_rolls_back_both_payrolls_shipment_and_phase() {
    let mut r = Runtime::new(MAX_SAFE - 6);
    let region = r.region.checkpoint();
    let market = r.market.checkpoint();
    let public = r.public.checkpoint();
    let essential = r.essential;
    let (farm, clinic) = (r.farm, r.clinic);
    assert_eq!(
        r.advance(86_400),
        RegionalEssentialAdvance::Deferred { period_end: 86_400 }
    );
    assert_eq!(r.region.checkpoint(), region);
    assert_eq!(r.market.checkpoint(), market);
    assert_eq!(r.public.checkpoint(), public);
    assert_eq!(r.essential, essential);
    assert_eq!((r.farm, r.clinic), (farm, clinic));
}

struct Budgeted {
    runtime: Runtime,
    food: FoodAid,
    rescue: FoodContinuity,
    epoch: PublicBudgetEpoch,
}

impl Budgeted {
    fn new(treasury: u64, regional: Runtime) -> Self {
        let mut runtime = regional;
        let mut state = runtime.public.checkpoint();
        state.treasury = treasury;
        runtime.public = FiscalLedger::from_checkpoint(state, 86_100).unwrap();
        let mut food = FoodAid {
            treasury,
            spent: 0,
            household_transfers: 7,
        };
        let mut rescue = FoodContinuity::from_checkpoint(FoodContinuityState {
            treasury,
            rescue_spent: 0,
            public_ledger_seq: state.ledger_seq,
            east: None,
            east_suspended: false,
        })
        .unwrap();
        let epoch = PublicBudgetEpoch::restore(
            86_100,
            PublicBudgetSnapshot::from_legacy(
                86_100,
                Some(0),
                Some(120),
                Some(120),
                Some([120; 2]),
            )
            .unwrap(),
            PublicBudgetAccounts {
                fiscal: &runtime.public,
                food: &mut food,
                rescue: &mut rescue,
                essential: &mut runtime.essential,
            },
        )
        .unwrap();
        Self {
            runtime,
            food,
            rescue,
            epoch,
        }
    }

    fn historical_slice(treasury: u64) -> Self {
        let mut runtime = Runtime::new(0);
        let mut market = runtime.market.checkpoint();
        market.state.market = FoodMarket {
            cash: 0,
            stock: 120,
            price: 2,
            ledger_seq: 0,
            sales: 0,
        };
        market.state.debtor.account.cash = 0;
        market.state.wallets = vec![100, 100];
        market.claims.retain(|row| row.firm != Firm::Market);
        let mut region = runtime.region.checkpoint();
        region.market = market.state.market;
        runtime.region = RegionalSupply::from_checkpoint(region).unwrap();
        runtime.market = MarketPeriodRuntime::from_checkpoint(market).unwrap();
        Self::new(treasury, runtime)
    }

    fn advance(&mut self, time: u64) -> Result<RegionalEssentialAdvance, RegionalSupplyError> {
        self.runtime.region.advance_linked_budgeted_fiscal(
            time,
            RegionalPayrollPolicy {
                market_open: true,
                staffing: MarketOperatingState {
                    central: MarketAvailability::Open,
                    east: MarketAvailability::Absent,
                },
            },
            &[],
            RegionalEssentialAccounts {
                market: &mut self.runtime.market,
                public: &mut self.runtime.public,
                essential: &mut self.runtime.essential,
                farm: &mut self.runtime.farm,
                clinic: EssentialArrearsAccount {
                    payroll: &mut self.runtime.clinic,
                    open: true,
                },
                other_market: None,
            },
            RegionalPublicBudgets {
                epoch: &mut self.epoch,
                food: &mut self.food,
                rescue: &mut self.rescue,
            },
        )
    }

    fn budget(&mut self, now: u64) -> PublicBudgetSnapshot {
        self.epoch
            .checkpoint(
                now,
                &PublicBudgetAccounts {
                    fiscal: &self.runtime.public,
                    food: &mut self.food,
                    rescue: &mut self.rescue,
                    essential: &mut self.runtime.essential,
                },
            )
            .unwrap()
    }
}

#[test]
fn historical_due_boundary_combines_four_allowances_with_real_essential_funding() {
    // Measured via archive World._economy on two identical dormant market
    // setups and different public liquidity. The native tranche does not
    // debit the explicitly external historical operating cost per period,
    // nor does it reproduce JS production. Compare only the shared meaning.
    let observations = include_str!("../../../fixtures/regional-public-budget-cycle-v0.4.126.tsv");
    for treasury in [130, 120] {
        let mut system = Budgeted::historical_slice(treasury);
        let initial_money = system.runtime.money();
        for (i, (label, time)) in [
            ("not-due", 86_399),
            ("due", 86_400),
            ("duplicate", 86_400),
            ("next", 86_700),
        ]
        .into_iter()
        .enumerate()
        {
            let report = system.advance(time).unwrap();
            if i == 1 || i == 3 {
                let RegionalEssentialAdvance::Committed(report) = report else {
                    panic!("expected due commit at {time}");
                };
                assert_eq!(report.essential.renewed, i == 1);
            } else {
                assert_eq!(report, RegionalEssentialAdvance::ObservedOnly);
            }
            let key = format!("{treasury}-{label}");
            let measured: Vec<u64> = observations
                .lines()
                .skip(1)
                .filter_map(|line| line.split_once('\t'))
                .find(|(row, _)| *row == key)
                .unwrap()
                .1
                .split('\t')
                .map(|s| s.parse().unwrap())
                .collect();
            let budget = system.budget(time);
            let market = system.runtime.market.checkpoint();
            let due = |firm| {
                market
                    .claims
                    .iter()
                    .find(|row| row.firm == firm)
                    .map_or(0, |row| row.due)
            };
            let [food, rescue, farm, clinic] = budget.spent();
            assert_eq!(
                [
                    budget.day(),
                    food,
                    rescue,
                    farm,
                    clinic,
                    market.state.wallets[0].into(),
                    market.state.wallets[1].into(),
                    due(Firm::Farm),
                    due(Firm::Clinic)
                ],
                measured[..9],
                "{key}",
            );
            let actual_treasury = system.runtime.public.checkpoint().treasury;
            assert_eq!(actual_treasury, measured[9] + measured[10]);
            assert_eq!(system.food.treasury, actual_treasury);
            assert_eq!(system.rescue.checkpoint().treasury, actual_treasury);
            assert_eq!(system.food.household_transfers, 7);
            assert_eq!(system.runtime.money(), initial_money);
        }
    }
}

#[test]
fn late_tax_failure_and_invalid_mirror_cannot_publish_budget_or_consume_boundary() {
    let mut system = Budgeted::new(130, Runtime::new(MAX_SAFE - 6));
    let before = system.budget(86_100);
    let initial_market = system.runtime.market.checkpoint();
    let initial_rescue = system.rescue.checkpoint();
    let initial_region = system.runtime.region.checkpoint();
    assert_eq!(
        system.advance(86_400).unwrap(),
        RegionalEssentialAdvance::Deferred { period_end: 86_400 }
    );
    assert_eq!(system.budget(86_400), before);
    assert_eq!(system.runtime.market.checkpoint(), initial_market);
    assert_eq!(system.runtime.region.checkpoint(), initial_region);
    assert_eq!(system.rescue.checkpoint(), initial_rescue);
    assert_eq!(system.runtime.public.checkpoint().treasury, 130);

    system.food.treasury -= 1;
    assert!(system.advance(86_400).is_err());
    system.food.treasury += 1;
    system.rescue = FoodContinuity::from_checkpoint(FoodContinuityState {
        public_ledger_seq: 0,
        ..initial_rescue
    })
    .unwrap();
    assert!(system.advance(86_400).is_err());
    system.rescue = FoodContinuity::from_checkpoint(FoodContinuityState {
        east: Some(initial_region.market),
        ..initial_rescue
    })
    .unwrap();
    assert!(system.advance(86_400).is_err());
    assert_eq!(system.budget(86_400), before);
    assert_eq!(system.runtime.market.checkpoint(), initial_market);

    // Repair the test's exhausted sequence with a separate bounded scenario,
    // then retry the very same frontier: neither rejection consumed it.
    let mut repaired = system.runtime.public.checkpoint();
    repaired.ledger_seq = 0;
    system.runtime.public = FiscalLedger::from_checkpoint(repaired, 86_100).unwrap();
    system.rescue = FoodContinuity::from_checkpoint(FoodContinuityState {
        public_ledger_seq: repaired.ledger_seq,
        ..initial_rescue
    })
    .unwrap();
    let RegionalEssentialAdvance::Committed(receipt) = system.advance(86_400).unwrap() else {
        panic!("same frontier should remain available");
    };
    assert!(receipt.essential.renewed);
    assert_eq!(system.budget(86_400).spent(), [0, 0, 4, 5]);
    assert_eq!(system.runtime.public.checkpoint().treasury, 123);
    assert_eq!(system.food.treasury, 123);
    assert_eq!(system.rescue.checkpoint().treasury, 123);
    assert_eq!(system.rescue.checkpoint().public_ledger_seq, 7);
    assert_eq!(system.rescue.checkpoint().east, None);
}
