#![cfg(feature = "navigation")]

use simumonde_agents::LegacyPopulation;
use simumonde_agents::mobility::MobilityWorld;
use simumonde_agents::mobility_observation::observe_mobility;
use simumonde_agents::navigation_session::{
    AdvanceReply, NavigationSession, NavigationSessionError, NavigationSetup,
};
use simumonde_agents::road::RoadNetwork;
use simumonde_core::command_receipts::ReceiptError;
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-navigation-session-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn one_receipt_advances_the_real_world_once_across_reopen() {
    const KEY: &str = "navigation-tick-01";
    let tmp = Scratch::new();
    let path = tmp.0.join("world");
    let setup = NavigationSetup {
        population: 4,
        seed: 1,
        places: vec![],
    };
    let population = LegacyPopulation::new(4, 1).unwrap();
    let start = [population.x()[0], population.y()[0]];
    let observer = start.map(f64::from);
    let goal = [start[0] + 30.0, start[1]];
    let mut reference = MobilityWorld::new(4, 1, RoadNetwork::default(), &[]).unwrap();
    reference.set_observer(observer).unwrap();
    reference.set_goal(0, goal).unwrap();
    let first = AdvanceReply {
        ticks: 4,
        world_tick: 4,
    };
    {
        let mut session =
            NavigationSession::create(&path, setup.clone(), observer, &[(0, goal)]).unwrap();
        assert_eq!(
            session.status().unwrap().frame,
            observe_mobility(&reference)
        );
        assert_eq!(
            session.advance(KEY, 650).unwrap(),
            CommandOutcome::Applied(AdvanceReply { ..first })
        );
        for _ in 0..4 {
            reference.step(0.1, 1.0).unwrap();
        }
        let status = session.status().unwrap();
        assert_eq!(status.frame, observe_mobility(&reference));
        assert!(status.frame.agents[0].x > start[0]);
        assert_eq!(status.clock.debt_ms, 250.0);
    }
    let bytes = fs::read(&path).unwrap();
    let mut session = NavigationSession::open(&path, setup).unwrap();
    assert_eq!(
        session.advance(KEY, 650).unwrap(),
        CommandOutcome::Replayed(first)
    );
    assert!(matches!(
        session.advance(KEY, 651),
        Err(CommandError::Receipt(ReceiptError::ConflictingPayload))
    ));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(
        session.status().unwrap().frame,
        observe_mobility(&reference)
    );

    assert_eq!(
        session.advance("navigation-tick-02", 50).unwrap(),
        CommandOutcome::Applied(AdvanceReply {
            ticks: 3,
            world_tick: 7
        })
    );
    for _ in 0..3 {
        reference.step(0.1, 1.0).unwrap();
    }
    assert_eq!(
        session.status().unwrap().frame,
        observe_mobility(&reference)
    );
    assert_eq!(session.status().unwrap().clock.debt_ms, 0.0);
}

#[test]
fn invalid_command_or_setup_keeps_committed_bytes_and_key_retryable() {
    const KEY: &str = "navigation-tick-01";
    let tmp = Scratch::new();
    let path = tmp.0.join("world");
    let setup = NavigationSetup {
        population: 4,
        seed: 1,
        places: vec![],
    };
    let mut session =
        NavigationSession::create(&path, setup.clone(), [1100.0, 740.0], &[]).unwrap();
    let saved = fs::read(&path).unwrap();
    assert!(matches!(
        session.advance(KEY, 1001),
        Err(CommandError::Apply(NavigationSessionError::InvalidElapsed))
    ));
    assert_eq!(session.status().unwrap().frame.tick, 0);
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert!(matches!(
        NavigationSession::open(&path, NavigationSetup { seed: 2, ..setup }),
        Err(NavigationSessionError::InvalidSetup)
    ));
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert_eq!(
        session.advance(KEY, 100).unwrap(),
        CommandOutcome::Applied(AdvanceReply {
            ticks: 1,
            world_tick: 1
        })
    );
}
