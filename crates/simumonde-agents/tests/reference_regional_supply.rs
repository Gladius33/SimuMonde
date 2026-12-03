#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::food_queue::{
    FoodMarket, MarketBranch, WholesaleSupplier,
    regional_supply::{
        RegionalSupply, RegionalSupplyCheckpoint, RegionalSupplyError, SupplierTransfer,
    },
};
use simumonde_agents::road::RoadNetwork;
use simumonde_agents::wage::{
    Firm,
    claim_index::{ClaimIndex, PayrollReserves},
};

fn initial() -> RegionalSupplyCheckpoint {
    RegionalSupplyCheckpoint {
        branch: MarketBranch::Central,
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { stock: 50, cash: 0 },
        market: FoodMarket {
            stock: 10,
            price: 2,
            cash: 40,
            ledger_seq: 0,
            sales: 0,
        },
        blocked_periods: 0,
    }
}

fn reserve() -> PayrollReserves {
    ClaimIndex::new(2).unwrap().reserves(&[None; 2]).unwrap()
}

#[test]
fn legacy_farm_isolation_checkpoint_and_reopened_shipment_match_reference() {
    // Measured via v0.4.126 regional-supply.test.mjs. Native restore
    // preserves its full typed slice, not unrelated legacy World fields.
    let rows = include_str!("../../../fixtures/regional-supply-reopen-v0.4.126.tsv")
        .lines()
        .skip(1);
    let mut operator = RegionalSupply::from_checkpoint(initial()).unwrap();
    let payroll = reserve();
    operator.set_closed(1, 10, true).unwrap();
    for row in rows {
        let cells: Vec<_> = row.split('\t').collect();
        let data: Vec<u64> = cells[2..]
            .iter()
            .map(|column| column.parse().unwrap())
            .collect();
        let route = if cells[1] == "-" {
            vec![]
        } else {
            cells[1]
                .split(',')
                .map(|node| node.parse::<u8>().unwrap())
                .collect()
        };
        let report = operator.restock(true, true, &payroll).unwrap();
        let current = operator.checkpoint();
        assert_eq!(report.route, route);
        assert_eq!(
            [
                report.procurement.quantity,
                current.market.stock,
                u64::from(current.market.price),
                current.farm.stock,
                current.market.cash,
                current.farm.cash,
                current.blocked_periods,
                current.market.ledger_seq,
                current.market.cash + current.farm.cash - 40,
            ]
            .as_slice(),
            data
        );
        if cells[0] == "blocked" {
            assert_eq!(report.procurement.blocked_demand, 40);
            assert!(report.transfer.is_none());
            operator = RegionalSupply::from_checkpoint(current.clone()).unwrap();
            assert_eq!(operator.checkpoint(), current);
            operator.set_closed(1, 10, false).unwrap();
        } else {
            assert_eq!(
                report.transfer,
                Some(SupplierTransfer {
                    market: MarketBranch::Central,
                    amount: 40,
                    sequence: 1
                })
            );
        }
    }
}

#[test]
fn alternate_route_delivers_only_surplus_and_failed_counter_changes_nothing() {
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Market, 0, 7).unwrap();
    let payroll = claims.reserves(&[Some(Firm::Market), None]).unwrap();
    let mut operator = RegionalSupply::from_checkpoint(initial()).unwrap();
    operator.set_closed(1, 6, true).unwrap();
    assert_eq!(operator.supply_route().unwrap(), [10, 1, 2, 7, 6]); // reference detour
    let trade = operator.restock(true, true, &payroll).unwrap();
    assert_eq!(trade.procurement.quantity, 27);
    let current = operator.checkpoint();
    assert_eq!(
        (
            current.market.cash,
            current.farm.cash,
            current.blocked_periods
        ),
        (13, 27, 0)
    );

    let mut blocked = RegionalSupply::from_checkpoint(RegionalSupplyCheckpoint {
        blocked_periods: 9_007_199_254_740_991,
        ..initial()
    })
    .unwrap();
    blocked.set_closed(1, 10, true).unwrap();
    let before = blocked.checkpoint();
    assert_eq!(
        blocked.restock(true, true, &payroll),
        Err(RegionalSupplyError::CounterOverflow)
    );
    assert_eq!(blocked.checkpoint(), before);
    let mut invalid = before.clone();
    invalid.closures.closed_edges.push((10, 1));
    assert!(blocked.restore(invalid).is_err());
    assert_eq!(blocked.checkpoint(), before);
    assert_eq!(
        blocked
            .restock(false, true, &payroll)
            .unwrap()
            .procurement
            .blocked_demand,
        0
    );
    assert_eq!(blocked.checkpoint(), before);
}
