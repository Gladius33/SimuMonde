#![cfg(any(feature = "physiology", feature = "social"))]

use simumonde_agents::driver::{Driver, DriverError};
use simumonde_agents::needs::ActivityContext;
use simumonde_agents::world::{AgentFrame, NeedsWorld, StepError};
use simumonde_core::lod::Lod;
use simumonde_core::scheduler::Config;

const FRAME: AgentFrame = AgentFrame {
    lod: Lod::Near,
    activity: ActivityContext {
        resting_at_destination: false,
        socialising_at_destination: false,
    },
};

#[test]
fn catch_up_matches_direct_steps() {
    let mut driver = Driver::new(NeedsWorld::new(1, 7).unwrap(), Config::default()).unwrap();
    let mut direct = NeedsWorld::new(1, 7).unwrap();
    assert!(driver.advance(0.0, false, 1.0, &[FRAME]).unwrap().is_none());
    driver.advance(1000.0, false, 1.0, &[FRAME]).unwrap();
    assert_eq!(driver.counters().ticks, 4);
    assert_eq!(driver.counters().debt_ms, 600.0);
    driver.advance(1000.0, false, 1.0, &[FRAME]).unwrap();
    for _ in 0..8 {
        direct.step(0.1, 1.0, &[FRAME]).unwrap();
    }
    assert_eq!(driver.world().time(), direct.time());
    assert_eq!(
        driver.world().population().last_update(),
        direct.population().last_update()
    );
    assert_eq!(driver.counters().debt_ms, 200.0);
}

#[test]
fn pause_discards_debt_and_invalid_input_does_not_consume_time() {
    let mut driver = Driver::new(NeedsWorld::new(1, 7).unwrap(), Config::default()).unwrap();
    driver.advance(0.0, false, 1.0, &[FRAME]).unwrap();
    driver.advance(1000.0, false, 1.0, &[FRAME]).unwrap();
    driver.advance(2000.0, true, 1.0, &[FRAME]).unwrap();
    assert_eq!(driver.counters().debt_ms, 0.0);
    assert_eq!(driver.world().tick(), 4);
    assert_eq!(
        driver.advance(2100.0, false, 1.0, &[]),
        Err(DriverError::World(StepError::InvalidFrameCount))
    );
    driver.advance(2100.0, false, 1.0, &[FRAME]).unwrap();
    assert_eq!(driver.world().tick(), 5);
}
