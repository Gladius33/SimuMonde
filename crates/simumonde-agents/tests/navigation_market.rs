#![cfg(all(feature = "navigation", feature = "economy"))]

use simumonde_agents::LegacyPopulation;
use simumonde_agents::food_queue::{
    EastMarketStaffCycle, FoodError, FoodMarket, MarketAvailability, MarketBranch, MarketCashCycle,
    MarketOperatingState, MarketPeriodCheckpoint, MarketPeriodPolicy, MarketPeriodRuntime,
    MarketPeriodState, WholesaleSupplier,
};
use simumonde_agents::mobility::MobilityWorld;
use simumonde_agents::navigation_market::{
    NavigationMarket, NavigationMarketCheckpoint, NavigationMarketError,
};
use simumonde_agents::navigation_session::NavigationSetup;
use simumonde_agents::road::RoadNetwork;
use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{IndexedClaim, PayrollSettlement},
};

const POLICY: MarketPeriodPolicy = MarketPeriodPolicy {
    cash: MarketCashCycle {
        branch: MarketBranch::Central,
        open: true,
        connected: true,
    },
    staffing: MarketOperatingState {
        east: MarketAvailability::Absent,
        central: MarketAvailability::Open,
    },
};

fn before_boundary() -> (NavigationSetup, NavigationMarketCheckpoint) {
    let setup = NavigationSetup {
        population: 3,
        seed: 1,
        places: vec![],
    };
    let p = LegacyPopulation::new(3, 1).unwrap();
    let start = [p.x()[0], p.y()[0]];
    let mut world = MobilityWorld::new(3, 1, RoadNetwork::default(), &[]).unwrap();
    world.set_goal(0, [start[0] + 30.0, start[1]]).unwrap();
    world.set_observer(start.map(f64::from)).unwrap();

    let mut nav = world.navigation_checkpoint();
    nav.time = 29_099.0;
    for agent in &mut nav.agents {
        agent.last_update = nav.time;
    }

    let mut market = MarketPeriodRuntime::from_checkpoint(MarketPeriodCheckpoint {
        state: MarketPeriodState {
            branch: MarketBranch::Central,
            clock: EastMarketStaffCycle::new(28_800),
            market: FoodMarket {
                cash: 30,
                stock: 10,
                price: 4,
                ledger_seq: 0,
                sales: 0,
            },
            supplier: WholesaleSupplier {
                stock: 100,
                cash: 0,
            },
            debtor: PayrollSettlement {
                firm: Firm::Market,
                account: ArrearsAccount {
                    cash: 30,
                    wages_paid: 0,
                    ledger_seq: 0,
                    cursor: 0,
                },
                liquidating: false,
            },
            wallets: vec![0; 3],
            assignments: vec![Some(Firm::Market), None, None],
            east_work_seconds: vec![0.0; 3],
            east_working: vec![false; 3],
            credits: vec![0.0; 3],
            remainders: vec![0.0; 3],
        },
        claims: vec![IndexedClaim {
            firm: Firm::Market,
            slot: 1,
            due: 7,
        }],
    })
    .unwrap();
    assert!(market.advance(29_099, POLICY, &[]).unwrap().is_none());
    (
        setup,
        NavigationMarketCheckpoint {
            navigation: nav,
            market: market.checkpoint(),
        },
    )
}

fn same(a: &NavigationMarketCheckpoint, b: &NavigationMarketCheckpoint) {
    assert_eq!(a.market, b.market);
    assert_eq!(a.navigation.tick, b.navigation.tick);
    assert_eq!(a.navigation.time, b.navigation.time);
    assert_eq!(a.navigation.agents, b.navigation.agents);
    assert_eq!(a.navigation.infrastructure, b.navigation.infrastructure);
}

#[test]
fn one_timestamp_moves_the_agent_and_pays_at_the_boundary_only_once() {
    let (setup, before) = before_boundary();
    let mut owner = NavigationMarket::from_checkpoint(setup.clone(), before.clone()).unwrap();
    let step = owner.advance_to(29_100, POLICY, &[]).unwrap().unwrap();
    assert_eq!(step.navigation.time, 29_100.0);
    assert_eq!(step.navigation.tick, 1);
    assert_eq!(step.market.unwrap().market.cash.wages, 7);
    let joined = owner.checkpoint();
    assert!(joined.navigation.agents[0].position[0] > before.navigation.agents[0].position[0]);
    assert_eq!(joined.market.state.clock.last_period(), owner.time());
    assert_eq!(joined.market.state.wallets, [0, 7, 0]);
    assert!(joined.market.claims.is_empty());
    assert_eq!(
        joined.market.state.market.cash
            + joined.market.state.supplier.cash
            + u64::from(joined.market.state.wallets[1]),
        30
    );

    let mut restarted = NavigationMarket::from_checkpoint(setup, joined.clone()).unwrap();
    assert!(restarted.advance_to(29_100, POLICY, &[]).unwrap().is_none());
    same(&restarted.checkpoint(), &joined);
    let next = restarted.advance_to(29_101, POLICY, &[]).unwrap().unwrap();
    assert_eq!(next.navigation.tick, 2);
    assert!(next.market.is_none());
    assert_eq!(restarted.checkpoint().market.state.wallets, [0, 7, 0]);
}

#[test]
fn late_market_rejection_rolls_back_motion_balances_and_both_phases() {
    let (setup, before) = before_boundary();
    let mut owner = NavigationMarket::from_checkpoint(setup.clone(), before.clone()).unwrap();
    assert_eq!(
        owner.advance_to(29_100, POLICY, &[99]),
        Err(NavigationMarketError::Market(FoodError))
    );
    assert_eq!(owner.time(), 29_099);
    same(&owner.checkpoint(), &before);
    assert_eq!(
        owner.advance_to(29_101, POLICY, &[]),
        Err(NavigationMarketError::Time)
    );
    same(&owner.checkpoint(), &before);

    let mut unaligned = before;
    unaligned.navigation.time = 29_098.0;
    for agent in &mut unaligned.navigation.agents {
        agent.last_update = 29_098.0;
    }
    assert!(matches!(
        NavigationMarket::from_checkpoint(setup, unaligned),
        Err(NavigationMarketError::Phase)
    ));
    assert!(
        owner
            .advance_to(29_100, POLICY, &[])
            .unwrap()
            .unwrap()
            .market
            .is_some()
    );
}

#[path = "navigation_market/disk.rs"]
mod disk;

#[path = "navigation_market/session.rs"]
mod session;
