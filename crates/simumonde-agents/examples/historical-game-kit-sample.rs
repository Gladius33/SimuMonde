//! Produce self-authored example saves; no private archive or domain data.
use simumonde_agents::{
    decision_transaction::{DecisionPlaces, Place},
    mobility::{ClinicWorld, DecisionFrame, MobilityWorld},
    road::RoadNetwork,
};
use std::path::PathBuf;

fn main() -> Result<(), &'static str> {
    let args = std::env::args_os().skip(1).take(3).collect::<Vec<_>>();
    let [start, finish] = args.as_slice() else {
        return Err("usage: historical-game-kit-sample NEW_START_FILE NEW_REFERENCE_FILE");
    };
    let (start, finish) = (PathBuf::from(start), PathBuf::from(finish));
    if start == finish || start.symlink_metadata().is_ok() || finish.symlink_metadata().is_ok() {
        return Err("sample destinations must be distinct and new");
    }
    let venue = Place {
        x: 100.0,
        y: 100.0,
        width: 40.0,
        height: 40.0,
    };
    let world = MobilityWorld::new(2, 55, RoadNetwork::default(), &[])
        .map_err(|_| "invalid sample geometry")?;
    let mut game = ClinicWorld::new(world, venue, 3).map_err(|_| "invalid sample venue")?;
    let frame = DecisionFrame {
        places: DecisionPlaces {
            workplace: None,
            clinic: Some(venue),
            food: None,
            park: venue,
            has_admission_request: false,
            alternative_market_exists: false,
            selected_market_changed: false,
        },
        current_market: venue,
        market_open: false,
        market_has_stock: false,
        market_accessible: false,
        food_waiting: false,
    };
    let step = |game: &mut ClinicWorld, path: &std::path::Path| {
        game.step(0.125, 1.0, &[frame; 2], &mut Vec::new())
            .map_err(|_| "sample step refused")?;
        game.create_service_continuation(path)
            .map_err(|_| "sample checkpoint not confirmed")
    };
    step(&mut game, &start)?;
    step(&mut game, &finish)
}
