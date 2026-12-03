#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::food_queue::{
    EastMarketStaffCycle, FoodMarket, MarketAvailability, MarketBranch, MarketOperatingState,
    MarketPeriodCheckpoint, MarketPeriodRuntime, MarketPeriodState, WholesaleSupplier,
    regional_supply::{
        RegionalPayrollPolicy, RegionalSupply, RegionalSupplyCheckpoint, RegionalSupplyError,
        SupplierTransfer,
    },
};
use simumonde_agents::road::RoadNetwork;
use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{IndexedClaim, PayrollSettlement},
};

const POLICY: RegionalPayrollPolicy = RegionalPayrollPolicy {
    market_open: true,
    staffing: MarketOperatingState {
        east: MarketAvailability::Absent,
        central: MarketAvailability::Open,
    },
};

fn initial(blocked_periods: u64) -> (RegionalSupply, MarketPeriodRuntime) {
    let market = FoodMarket {
        stock: 10,
        price: 2,
        cash: 40,
        ledger_seq: 0,
        sales: 0,
    };
    let farm = WholesaleSupplier { stock: 50, cash: 0 };
    let supply = RegionalSupply::from_checkpoint(RegionalSupplyCheckpoint {
        branch: MarketBranch::Central,
        closures: RoadNetwork::default().closure_checkpoint(),
        farm,
        market,
        blocked_periods,
    })
    .unwrap();
    let runtime = MarketPeriodRuntime::from_checkpoint(MarketPeriodCheckpoint {
        state: MarketPeriodState {
            branch: MarketBranch::Central,
            clock: EastMarketStaffCycle::new(0),
            market,
            supplier: farm,
            debtor: PayrollSettlement {
                firm: Firm::Market,
                liquidating: false,
                account: ArrearsAccount {
                    cash: 40,
                    ledger_seq: 0,
                    wages_paid: 0,
                    cursor: 0,
                },
            },
            wallets: vec![102, 88, 35, 47],
            assignments: vec![
                Some(Firm::Farm),
                Some(Firm::Market),
                Some(Firm::Farm),
                Some(Firm::Farm),
            ],
            east_work_seconds: vec![0.0; 4],
            east_working: vec![false; 4],
            credits: vec![0.0; 4],
            remainders: vec![0.0; 4],
        },
        claims: vec![IndexedClaim {
            firm: Firm::Market,
            slot: 0,
            due: 4,
        }],
    })
    .unwrap();
    (supply, runtime)
}

#[test]
fn isolated_wages_then_reopened_reserve_protected_shipment_match_reference() {
    // Measured via v0.4.126 using settleLegacyArrears() followed by
    // restockMarket() with the freight road closed and reopened. Other
    // historical economy stages are not compared.
    let rows = include_str!("../../../fixtures/regional-payroll-link-v0.4.126.tsv")
        .lines()
        .skip(1);
    let (mut supply, mut runtime) = initial(0);
    supply.set_closed(1, 10, true).unwrap();
    for (i, row) in rows.enumerate() {
        let cells: Vec<_> = row.split('\t').collect();
        let data: Vec<u64> = cells[2..]
            .iter()
            .map(|column| column.parse().unwrap())
            .collect();
        let nodes: Vec<u8> = if cells[1] == "-" {
            vec![]
        } else {
            cells[1].split(',').map(|x| x.parse().unwrap()).collect()
        };
        let observed = supply
            .advance_linked_payroll(&mut runtime, ((i + 1) * 300) as u64, POLICY, &[])
            .unwrap()
            .unwrap();
        let regional = supply.checkpoint();
        let period = runtime.checkpoint();
        assert_eq!(
            (regional.market, regional.farm),
            (period.state.market, period.state.supplier)
        );
        assert_eq!(regional.market.cash, period.state.debtor.account.cash);
        assert!(period.claims.is_empty());
        assert_eq!(observed.route, nodes);
        let money = regional.market.cash
            + regional.farm.cash
            + period
                .state
                .wallets
                .iter()
                .map(|&x| u64::from(x))
                .sum::<u64>();
        let protected_payroll = 6 * period
            .state
            .assignments
            .iter()
            .filter(|&&firm| firm == Some(Firm::Market))
            .count() as u64;
        assert_eq!(
            [
                observed.period.market.cash.wages,
                observed.period.market.cash.procurement.quantity,
                regional.market.stock,
                u64::from(regional.market.price),
                regional.farm.stock,
                regional.market.cash,
                regional.farm.cash,
                regional.blocked_periods,
                regional.market.ledger_seq,
                money - 312,
                protected_payroll,
                u64::from(period.state.wallets[0]),
            ]
            .as_slice(),
            data
        );
        if i == 0 {
            assert!(observed.transfer.is_none());
            supply.set_closed(1, 10, false).unwrap();
        } else {
            assert_eq!(
                observed.transfer,
                Some(SupplierTransfer {
                    market: MarketBranch::Central,
                    amount: 30,
                    sequence: 2
                })
            );
        }
    }
}

#[test]
fn late_shortage_overflow_or_cash_drift_never_commits_wages_or_clock() {
    let (mut supply, mut runtime) = initial(9_007_199_254_740_991);
    supply.set_closed(1, 10, true).unwrap();
    let a = supply.checkpoint();
    let b = runtime.checkpoint();
    assert_eq!(
        supply.advance_linked_payroll(&mut runtime, 300, POLICY, &[]),
        Err(RegionalSupplyError::CounterOverflow)
    );
    assert_eq!(supply.checkpoint(), a);
    assert_eq!(runtime.checkpoint(), b);

    let mut divergent = a.clone();
    divergent.farm.stock += 1;
    supply.restore(divergent).unwrap();
    assert!(matches!(
        supply.advance_linked_payroll(&mut runtime, 300, POLICY, &[]),
        Err(RegionalSupplyError::Account(_))
    ));
    assert_eq!(runtime.checkpoint(), b);

    supply.restore(a).unwrap();
    supply.set_closed(1, 10, false).unwrap();
    let result = supply
        .advance_linked_payroll(&mut runtime, 300, POLICY, &[])
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            result.period.market.cash.wages,
            result.transfer.unwrap().amount
        ),
        (4, 30)
    );
    assert!(
        supply
            .advance_linked_payroll(&mut runtime, 300, POLICY, &[])
            .unwrap()
            .is_none()
    );
}
