use super::{
    tests::{FRAME, fixture},
    *,
};
use crate::{
    food_queue::fiscal::TaxableFirm,
    mobility::{Mobility, RegionalHouseholdFileError},
    occupancy::Rectangle,
    road::RoadNetwork,
    wage::claim_index::IndexedClaim,
};

const EAST: Rectangle = Rectangle {
    x: 1800.0,
    y: 780.0,
    width: 190.0,
    height: 120.0,
};

fn east_inputs() -> (MobilityWorld, RegionalEssentialCheckpoint) {
    let (old, central) = fixture();
    let mut population = old.mobility.population;
    population.x.copy_from_slice(&[1816.0, 1876.0]);
    population.y.copy_from_slice(&[800.0, 850.0]);
    population.goal_x.copy_from_slice(&population.x);
    population.goal_y.copy_from_slice(&population.y);
    population.jobs[0] = 3;
    population.employer[0] = 5;
    let mobility = Mobility::new(population, RoadNetwork::default(), &[(EAST, 5)]).unwrap();
    let mut world = MobilityWorld::from_initial_mobility(mobility);
    world.time = 86_399.0;
    world.set_observer([1816.0, 800.0]).unwrap();

    let mut region = central.economy();
    region.supply.branch = MarketBranch::East;
    region.market.state.branch = MarketBranch::East;
    region.market.state.debtor.firm = Firm::EastMarket;
    region.market.state.assignments[0] = Some(Firm::EastMarket);
    region.market.claims = vec![
        IndexedClaim {
            firm: Firm::Market,
            slot: 0,
            due: 9,
        },
        IndexedClaim {
            firm: Firm::EastMarket,
            slot: 0,
            due: 4,
        },
    ];
    (world, region)
}

fn bind(
    world: &MobilityWorld,
    state: RegionalEssentialCheckpoint,
) -> Result<RegionalHouseholdLink, RegionalHouseholdError> {
    RegionalHouseholdLink::bind_for_branch(
        world,
        RegionalEssentialFile::from_checkpoint(state).unwrap(),
        MarketBranch::East,
        world.mobility.population().agent_ids(),
        0,
        0,
        0,
    )
}

#[test]
fn east_wage_and_procurement_feed_east_fifo_and_preserve_employer_on_reopen() {
    let (mut town, state) = east_inputs();
    let mut link = bind(&town, state).unwrap();
    let outcome = link
        .step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
        .unwrap();
    let RegionalEssentialAdvance::Committed(period) = outcome.regional else {
        panic!("expected East period")
    };
    assert_eq!(period.essential.wages, [0; 2]);
    assert_eq!(period.regional.regional.period.market.cash.wages, 4);
    assert_eq!(
        period
            .regional
            .regional
            .period
            .market
            .cash
            .procurement
            .quantity,
        10
    );
    assert_eq!(town.mobility.population().hunger()[0], 15);
    let joined = link.economy();
    assert_eq!(
        joined.market.state.assignments,
        [Some(Firm::EastMarket), None]
    );
    assert_eq!(joined.market.state.wallets, [0, 100]);
    assert_eq!(
        joined.market.state.wallets,
        town.mobility.population().wallet()
    );
    assert_eq!(joined.supply.market, joined.market.state.market);
    assert_eq!(joined.supply.market.stock, 9);
    assert_eq!(joined.supply.market.cash, 187);
    assert_eq!(joined.supply.market.sales, 1);
    assert_eq!(joined.public.treasury, 127);
    assert_eq!(joined.public.ledger_seq, 4);
    assert_eq!(
        joined.market.claims,
        [IndexedClaim {
            firm: Firm::Market,
            slot: 0,
            due: 9
        }]
    );

    let path = std::env::temp_dir().join(format!(
        "simumonde-east-joined-352-{}.bin",
        std::process::id()
    ));
    link.save_file(&town, &path).unwrap();
    let mut receiver = MobilityWorld::new(2, 1, RoadNetwork::default(), &[(EAST, 5)]).unwrap();
    assert!(matches!(
        RegionalHouseholdLink::open_file(&mut receiver, &path, 0),
        Err(RegionalHouseholdFileError::Link(
            RegionalHouseholdError::Alignment
        ))
    ));
    assert_eq!(receiver.time(), 28_800.0);
    let mut reopened =
        RegionalHouseholdLink::open_file_for_branch(&mut receiver, &path, 0, MarketBranch::East)
            .unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(receiver.mobility.population().employer(), [5, 0]);
    assert_eq!(reopened.economy(), joined);
    let next = reopened
        .step(&mut receiver, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
        .unwrap();
    assert_eq!(next.regional, RegionalEssentialAdvance::ObservedOnly);
    assert_eq!(reopened.economy().supply, joined.supply);
    assert_eq!(reopened.economy().public, joined.public);
}

#[test]
fn wrong_employer_cash_scope_and_late_frame_do_not_prematurely_commit_east() {
    let (mut town, state) = east_inputs();
    assert!(matches!(
        RegionalHouseholdLink::bind(
            &town,
            RegionalEssentialFile::from_checkpoint(state.clone()).unwrap(),
            town.mobility.population().agent_ids(),
            0,
            0,
            0
        ),
        Err(RegionalHouseholdError::Alignment),
    ));
    town.mobility.population.employer[0] = 3;
    assert!(matches!(
        bind(&town, state.clone()),
        Err(RegionalHouseholdError::Alignment)
    ));
    town.mobility.population.employer[0] = 5;
    let mut two_balances = state.clone();
    two_balances.other_market = Some(TaxableFirm {
        firm: Firm::Market,
        cash: 20,
        operating: true,
    });
    assert!(matches!(
        bind(&town, two_balances),
        Err(RegionalHouseholdError::Alignment)
    ));

    let mut link = bind(&town, state.clone()).unwrap();
    let mut invalid = [FRAME; 2];
    invalid[1].places.park.width = -1.0;
    assert_eq!(
        link.step(&mut town, 1.0 / 12.0, 1.0, &invalid, true),
        Err(RegionalHouseholdError::Schedule(
            ScheduleError::DecisionInput
        ))
    );
    assert_eq!(town.time(), 86_399.0);
    assert_eq!(town.mobility.population().wallet(), [0, 100]);
    assert_eq!(link.economy(), state);
    assert!(link.queue.waiting().is_empty());
}
