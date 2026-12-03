#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    FoodMarket, WholesaleSupplier,
    fiscal::{
        FiscalCheckpoint, FiscalCycle, FiscalCycleResult, FiscalEconomyAccounts, FiscalLedger,
        FiscalMarketAccount, FiscalOperating,
    },
};
use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, PayrollReserves, PayrollSettlement},
};

const OPEN: FiscalOperating = FiscalOperating {
    farm: true,
    clinic: true,
    central: true,
    east: true,
};

struct Accounts {
    farm: WholesaleSupplier,
    clinic: u64,
    central: FoodMarket,
    central_payroll: PayrollSettlement,
    east: FoodMarket,
    east_payroll: PayrollSettlement,
}

impl Accounts {
    fn new(farm_cash: u64, central_cash: u64, east_cash: u64) -> Self {
        let market = |cash| FoodMarket {
            cash,
            stock: 5,
            price: 2,
            ledger_seq: 10,
            sales: 3,
        };
        let payroll = |firm, cash| PayrollSettlement {
            firm,
            liquidating: false,
            account: ArrearsAccount {
                cash,
                wages_paid: 2,
                ledger_seq: 10,
                cursor: 0,
            },
        };
        Self {
            farm: WholesaleSupplier {
                cash: farm_cash,
                stock: 120,
            },
            clinic: 0,
            central: market(central_cash),
            central_payroll: payroll(Firm::Market, central_cash),
            east: market(east_cash),
            east_payroll: payroll(Firm::EastMarket, east_cash),
        }
    }

    fn live(&mut self) -> FiscalEconomyAccounts<'_> {
        FiscalEconomyAccounts {
            farm: &mut self.farm,
            clinic_cash: &mut self.clinic,
            central: FiscalMarketAccount {
                market: &mut self.central,
                payroll: &mut self.central_payroll,
            },
            east: Some(FiscalMarketAccount {
                market: &mut self.east,
                payroll: &mut self.east_payroll,
            }),
        }
    }
}

fn reserves() -> PayrollReserves {
    let index = ClaimIndex::new(18).unwrap();
    index.reserves(&[Some(Firm::Farm); 18]).unwrap()
}

#[test]
fn the_legacy_economy_collects_on_its_boundary_then_restores_operating_cash_same_day() {
    // Measured via v0.4.126 World._economy; other economic stages can
    // change treasury/ledger between these observations, and are injected
    // explicitly below rather than attributed to native fiscal handling.
    let rows = include_str!("../../../fixtures/public-cycle-levy-v0.4.126.tsv");
    let values = |line: &str| {
        line.split('\t')
            .skip(1)
            .map(|field| field.parse::<u64>().unwrap())
            .collect::<Vec<_>>()
    };
    let boundary = values(rows.lines().nth(1).unwrap());
    let same_day = values(rows.lines().nth(2).unwrap());
    let mut clock = FiscalCycle::new(86_100);
    let mut live = Accounts::new(boundary[1], 0, 0);
    let mut ledger = FiscalLedger::from_checkpoint(
        FiscalCheckpoint {
            assessed_day: 0,
            treasury: boundary[2],
            revenue: 0,
            ledger_seq: boundary[3],
        },
        boundary[0],
    )
    .unwrap();
    let payroll = reserves();
    assert_eq!(payroll.for_firm(Firm::Farm).reserve, boundary[4]);
    assert!(matches!(
        clock
            .advance(86_399, &mut ledger, live.live(), OPEN, &payroll)
            .unwrap(),
        FiscalCycleResult::Advanced { periods: 0, .. }
    ));
    let advanced = clock
        .advance(boundary[0], &mut ledger, live.live(), OPEN, &payroll)
        .unwrap();
    let FiscalCycleResult::Advanced {
        periods: 1,
        entries,
        ..
    } = advanced
    else {
        panic!("no fiscal period")
    };
    assert_eq!(entries[0].amount, boundary[5]);
    assert_eq!(live.farm.cash, boundary[6]);
    assert_eq!(ledger.checkpoint().treasury, boundary[7]);
    assert_eq!(ledger.checkpoint().ledger_seq, boundary[8]);
    assert_eq!(ledger.checkpoint().revenue, boundary[9]);
    assert_eq!(ledger.checkpoint().assessed_day, boundary[10]);
    assert!(live.farm.cash >= boundary[4] + 120);

    let after_external_phase = FiscalCheckpoint {
        treasury: same_day[2],
        ledger_seq: same_day[3],
        ..ledger.checkpoint()
    };
    ledger = FiscalLedger::from_checkpoint(after_external_phase, same_day[0]).unwrap();
    let next = clock
        .advance(same_day[0], &mut ledger, live.live(), OPEN, &payroll)
        .unwrap();
    assert_eq!(
        next,
        FiscalCycleResult::Advanced {
            periods: 1,
            skipped_periods: 0,
            entries: vec![]
        }
    );
    assert_eq!(live.farm.cash, same_day[6]);
    assert_eq!(ledger.checkpoint().treasury, same_day[7]);
    assert_eq!(ledger.checkpoint().revenue, same_day[9]);
    assert_eq!(ledger.checkpoint().assessed_day, same_day[10]);
}

#[test]
fn real_market_cash_mirrors_commit_once_and_blocked_ledger_rolls_back_phase() {
    let payroll = reserves();
    let mut clock = FiscalCycle::new(86_100);
    let mut live = Accounts::new(10_000, 320, 220);
    let mut ledger = FiscalLedger::from_checkpoint(
        FiscalCheckpoint {
            assessed_day: 0,
            treasury: 20,
            revenue: 0,
            ledger_seq: 9_007_199_254_740_990,
        },
        86_700,
    )
    .unwrap();
    let before = ledger.checkpoint();
    assert_eq!(
        clock
            .advance(86_700, &mut ledger, live.live(), OPEN, &payroll)
            .unwrap(),
        FiscalCycleResult::Deferred { period_end: 86_400 }
    );
    assert_eq!(clock.last_period(), 86_100);
    assert_eq!(ledger.checkpoint(), before);
    assert_eq!(
        (live.farm.cash, live.central.cash, live.east.cash),
        (10_000, 320, 220)
    );

    ledger = FiscalLedger::from_checkpoint(
        FiscalCheckpoint {
            ledger_seq: 0,
            ..before
        },
        86_700,
    )
    .unwrap();
    let result = clock
        .advance(86_700, &mut ledger, live.live(), OPEN, &payroll)
        .unwrap();
    let FiscalCycleResult::Advanced {
        periods: 2,
        entries,
        skipped_periods: 0,
    } = result
    else {
        panic!("bad catch-up")
    };
    assert_eq!(
        entries.iter().map(|event| event.amount).collect::<Vec<_>>(),
        [488, 10, 5]
    );
    assert_eq!(
        (live.central.cash, live.central_payroll.account.cash),
        (310, 310)
    );
    assert_eq!((live.east.cash, live.east_payroll.account.cash), (215, 215));
    assert_eq!(
        (
            live.central.stock,
            live.central.sales,
            live.central.ledger_seq
        ),
        (5, 3, 10)
    );
    assert_eq!(
        ledger.checkpoint().treasury + live.farm.cash + live.central.cash + live.east.cash,
        10_560
    );
    assert_eq!(
        clock
            .advance(86_700, &mut ledger, live.live(), OPEN, &payroll)
            .unwrap(),
        FiscalCycleResult::Advanced {
            periods: 0,
            skipped_periods: 0,
            entries: vec![]
        }
    );
}
