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
#[ignore = "requires an imported archive-generated journey"]
fn archived_waypoint_progress_survives_two_native_reopens() {
    let path = PathBuf::from(std::env::var_os("SIMUMONDE_LEGACY_JOURNEY_PATH").unwrap());
    let mut town = recipient(54);
    let mut link = RegionalHouseholdLink::open_file(&mut town, &path, 0).unwrap();
    let before = link.economy();
    let p = town.mobility().population();
    assert_eq!((town.time(), town.tick()), (86_392.0, 24));
    assert_eq!((p.route_count()[1], p.route_cursor()[1]), (3, 1));
    assert_eq!(p.route_nodes()[12..15], [1, 6, 7]);
    assert_eq!((p.x()[1], p.y()[1]), (700.0, 691.8));
    let wallets = p.wallet().to_vec();
    link.step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 4], true)
        .unwrap();
    let p = town.mobility().population();
    assert_eq!((p.route_cursor()[1], p.x()[1], p.y()[1]), (1, 700.0, 693.6));
    let split = path.with_extension("after-first");
    link.save_file(&town, &split).unwrap();
    let mut resumed = recipient(42);
    let mut fresh = RegionalHouseholdLink::open_file(&mut resumed, &split, 0).unwrap();
    std::fs::remove_file(split).unwrap();
    for (world, owner) in [(&mut town, &mut link), (&mut resumed, &mut fresh)] {
        owner
            .step(world, 1.0 / 12.0, 1.0, &[FRAME; 4], true)
            .unwrap();
        let p = world.mobility().population();
        assert_eq!((world.time(), world.tick()), (86_394.0, 26));
        assert_eq!(
            (p.route_cursor()[1], p.x()[1], p.y()[1]),
            (1, 700.0, 695.39996)
        );
        assert_eq!(p.wallet(), wallets);
        assert_eq!(owner.economy().supply.market, before.supply.market);
        assert_eq!(owner.economy().public, before.public);
    }
}
