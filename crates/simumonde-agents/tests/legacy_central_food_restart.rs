#![cfg(feature = "legacy-full")]

use simumonde_agents::{
    decision_transaction::{DecisionPlaces, Place},
    mobility::{DecisionFrame, MobilityWorld, RegionalHouseholdLink},
    occupancy::Rectangle,
    road::RoadNetwork,
};
use std::path::PathBuf;

const CENTRAL: Rectangle = Rectangle {
    x: 830.0,
    y: 850.0,
    width: 190.0,
    height: 120.0,
};
const PLACE: Place = Place {
    x: CENTRAL.x,
    y: CENTRAL.y,
    width: CENTRAL.width,
    height: CENTRAL.height,
};
const FRAME: DecisionFrame = DecisionFrame {
    places: DecisionPlaces {
        workplace: None,
        clinic: None,
        food: None,
        park: PLACE,
        has_admission_request: false,
        alternative_market_exists: false,
        selected_market_changed: false,
    },
    current_market: PLACE,
    market_open: false,
    market_has_stock: false,
    market_accessible: false,
    food_waiting: false,
};

fn recipient(seed: u32) -> MobilityWorld {
    MobilityWorld::new(4, seed, RoadNetwork::default(), &[(CENTRAL, 5700)]).unwrap()
}

#[test]
#[ignore = "requires an imported archive-generated Central food queue checkpoint"]
fn archived_wait_time_precedes_rotation_and_one_purchase_survives_restart() {
    let path = PathBuf::from(std::env::var_os("SIMUMONDE_LEGACY_FOOD_WAIT_PATH").unwrap());
    let mut town = recipient(54);
    let mut link = RegionalHouseholdLink::open_file(&mut town, &path, 0).unwrap();
    let before = link.economy();
    assert_eq!((town.time(), town.tick()), (86_399.0, 24));
    assert_eq!(town.mobility().population().agent_ids(), [1, 2, 3, 4]);
    assert_eq!(town.mobility().population().wallet(), [102, 4, 4, 47]);
    assert_eq!(
        (before.supply.market.cash, before.supply.market.stock),
        (200, 1)
    );
    assert_eq!(before.public.treasury, 124);
    // Tick25 rotates slot1 ahead of slot2 if timestamps tie. The imported
    // older slot2 takes the single unit exactly once instead.
    let first = link
        .step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 4], true)
        .unwrap();
    assert_eq!(first.schedule.tick, 25);
    assert_eq!(first.service.served, [2]);
    assert_eq!(first.service.wait_seconds, 4.75);
    let sold = link.economy();
    assert_eq!(
        (
            sold.supply.market.stock,
            sold.supply.market.sales,
            sold.supply.market.cash
        ),
        (0, 1, 200)
    );
    assert_eq!(sold.public.treasury, 128); // levy, no public subsidy
    assert_eq!(town.mobility().population().wallet(), [102, 4, 0, 47]);
    assert_eq!(sold.market.state.wallets, [102, 4, 0, 47]);

    let transferred = path.with_extension("after-sale");
    link.save_file(&town, &transferred).unwrap();
    let mut resumed = recipient(42);
    let mut link = RegionalHouseholdLink::open_file(&mut resumed, &transferred, 0).unwrap();
    std::fs::remove_file(transferred).unwrap();
    assert_eq!(link.economy(), sold);
    assert!(
        link.step(&mut resumed, 1.0 / 12.0, 1.0, &[FRAME; 4], true)
            .unwrap()
            .service
            .served
            .is_empty()
    );
    assert_eq!(link.economy().supply.market, sold.supply.market);
    assert_eq!(resumed.mobility().population().wallet(), [102, 4, 0, 47]);
}
