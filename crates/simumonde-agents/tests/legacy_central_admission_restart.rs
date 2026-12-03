#![cfg(feature = "legacy-full")]

use simumonde_agents::{
    admission::Request,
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
#[ignore = "requires an imported archive-generated Central admission checkpoint"]
fn archived_blocked_fifo_keeps_order_through_restart_and_real_checkout() {
    let path = PathBuf::from(std::env::var_os("SIMUMONDE_LEGACY_ADMISSION_PATH").unwrap());
    let mut town = recipient(64);
    let mut link = RegionalHouseholdLink::open_file(&mut town, &path, 0).unwrap();
    let admission = town.admission_checkpoint();
    assert_eq!(admission.capacity_overrides, [(0, 1)]);
    assert_eq!(
        admission.queues,
        [(
            0,
            vec![
                Request {
                    id: 2,
                    first: 86395.25,
                    last: 86398.125
                },
                Request {
                    id: 1,
                    first: 86396.5,
                    last: 86396.5
                },
            ]
        )]
    );
    assert_eq!((town.time(), town.tick()), (86_399.0, 24));
    assert_eq!(town.mobility().population().agent_ids(), [1, 2, 3, 4]);
    assert_eq!(town.mobility().population().wallet(), [102, 4, 4, 47]);

    let blocked = link
        .step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 4], true)
        .unwrap();
    assert!(blocked.service.served.is_empty());
    assert_eq!(link.economy().supply.market.stock, 10);
    assert_eq!(
        town.admission_checkpoint().queues[0]
            .1
            .iter()
            .map(|r| r.id)
            .collect::<Vec<_>>(),
        [2, 1]
    );

    let saved = path.with_extension("blocked");
    link.save_file(&town, &saved).unwrap();
    let mut resumed = recipient(41);
    let mut link = RegionalHouseholdLink::open_file(&mut resumed, &saved, 0).unwrap();
    std::fs::remove_file(saved).unwrap();
    assert_eq!(resumed.admission_checkpoint(), town.admission_checkpoint());
    assert_eq!(resumed.time(), 86_400.0);
    // Expand admission by exactly one place. Slot 1 is processed first,
    // but only the historical FIFO head slot 2 may occupy that space.
    resumed.set_building_limit(0, 2).unwrap();
    let purchase = link
        .step(&mut resumed, 1.0 / 12.0, 1.0, &[FRAME; 4], true)
        .unwrap();
    assert_eq!(purchase.service.served, [2]);
    assert_eq!(resumed.mobility().population().wallet(), [102, 4, 0, 47]);
    assert_eq!(
        resumed.admission_checkpoint().queues[0]
            .1
            .iter()
            .map(|r| r.id)
            .collect::<Vec<_>>(),
        [1]
    );
    let committed = link.economy();
    assert_eq!(
        (committed.supply.market.stock, committed.supply.market.sales),
        (9, 1)
    );
    assert!(
        link.step(&mut resumed, 1.0 / 12.0, 1.0, &[FRAME; 4], true)
            .unwrap()
            .service
            .served
            .is_empty()
    );
    assert_eq!(link.economy().supply.market, committed.supply.market);
}
