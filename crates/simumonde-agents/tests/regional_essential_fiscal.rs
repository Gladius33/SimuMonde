#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        EastMarketStaffCycle, FoodMarket, MarketAvailability, MarketBranch, MarketOperatingState,
        MarketPeriodCheckpoint, MarketPeriodRuntime, MarketPeriodState, WholesaleSupplier,
        fiscal::{
            DailyLevy, EssentialAidBudget, EssentialArrearsAccount, EssentialPayrollPeriod,
            FiscalLedger, RegionalEssentialAccounts, RegionalEssentialAdvance,
        },
        regional_supply::{RegionalPayrollPolicy, RegionalSupply, RegionalSupplyCheckpoint},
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
