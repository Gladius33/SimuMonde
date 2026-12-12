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

#[test]
fn historical_fractional_navigation_rate_and_receipts_survive_reopen() {
    use simumonde_agents::navigation_session::NavigationSpeed;

    let tmp = Scratch::new();
    let path = tmp.0.join("historical-rate");
    let setup = NavigationSetup {
        population: 4,
        seed: 79,
        places: vec![],
    };
    let authored = f64::from_bits(2.75_f64.to_bits() + 1);
    let factor = NavigationSpeed::from_historical_factor(authored).unwrap();
    let neighbor = NavigationSpeed::from_historical_factor(2.75).unwrap();
    assert!(NavigationSpeed::from_factor(authored).is_none());
    for bad in [f64::NAN, f64::INFINITY, 0.249, 8.001] {
        assert!(NavigationSpeed::from_historical_factor(bad).is_none());
    }
    let mut session = NavigationSession::create(&path, setup.clone(), [0., 0.], &[]).unwrap();
    assert_eq!(
        session
            .set_speed("navigation-exact-rate-v2", factor)
            .unwrap(),
        CommandOutcome::Applied(factor)
    );
    let before = fs::read(&path).unwrap();
    assert!(
        session
            .advance_exact_step("navigation-exact-step-v2", 0, neighbor)
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    let reply = AdvanceReply {
        ticks: 1,
        world_tick: 1,
    };
    assert_eq!(
        session
            .advance_exact_step("navigation-exact-step-v2", 0, factor)
            .unwrap(),
        CommandOutcome::Applied(reply)
    );
    let bytes = fs::read(&path).unwrap();
    drop(session);

    let mut session = NavigationSession::open(&path, setup).unwrap();
    assert_eq!(
        session.status().unwrap().speed.multiplier().to_bits(),
        authored.to_bits()
    );
    assert_eq!(
        session.status().unwrap().frame.time_seconds.to_bits(),
        (28_800.0 + 0.1 * authored * 12.0).to_bits()
    );
    let preview = session.preview_checkpoint(&bytes).unwrap();
    assert!(preview.matches_current && preview.speed == factor);
    assert_eq!(
        session
            .published_exact_step_receipt("navigation-exact-step-v2", 0, factor)
            .unwrap()
            .unwrap()
            .world_tick,
        1
    );
    assert!(
        session
            .published_exact_step_receipt("navigation-exact-step-v2", 0, neighbor)
            .is_err()
    );
    assert_eq!(
        session
            .set_speed("navigation-exact-rate-v2", factor)
            .unwrap(),
        CommandOutcome::Replayed(factor)
    );
    assert!(
        session
            .set_speed("navigation-exact-rate-v2", neighbor)
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn offline_navigation_reopens_2048_residents_and_refuses_a_larger_population() {
    let tmp = Scratch::new();
    let path = tmp.0.join("large");
    let setup = NavigationSetup {
        population: 2048,
        seed: 1,
        places: vec![],
    };
    let session = NavigationSession::create(&path, setup.clone(), [0.0, 0.0], &[]).unwrap();
    let original = session.status().unwrap().frame;
    assert_eq!(original.agents.len(), 2048);
    drop(session);
    let reopened = NavigationSession::open(&path, setup.clone()).unwrap();
    assert_eq!(reopened.status().unwrap().frame, original);
    let denied = tmp.0.join("denied");
    assert!(matches!(
        NavigationSession::create(
            &denied,
            NavigationSetup {
                population: 2049,
                ..setup
            },
            [0.0, 0.0],
            &[]
        ),
        Err(NavigationSessionError::InvalidSetup)
    ));
    assert!(!denied.exists());
}

#[test]
fn destination_receipt_survives_restart_without_reapplying_the_old_goal() {
    use simumonde_agents::navigation_session::DestinationReply;

    let tmp = Scratch::new();
    let path = tmp.0.join("world");
    let setup = NavigationSetup {
        population: 4,
        seed: 1,
        places: vec![],
    };
    let first = DestinationReply {
        resident_id: 1,
        goal: [430.0, 350.0],
        world_tick: 0,
    };
    let mut session =
        NavigationSession::create(&path, setup.clone(), [1100.0, 740.0], &[]).unwrap();
    let before = session.navigation_cut().unwrap();
    let unchanged = fs::read(&path).unwrap();
    assert!(matches!(
        session.set_destination("goal-first-resident", 1, [f32::NAN, 1.0], 0),
        Err(CommandError::Apply(NavigationSessionError::InvalidSetup))
    ));
    assert!(matches!(
        session.set_destination("goal-first-resident", 5, first.goal, 0),
        Err(CommandError::Apply(NavigationSessionError::InvalidSetup))
    ));
    assert_eq!(fs::read(&path).unwrap(), unchanged);
    assert_eq!(
        session
            .set_destination("goal-first-resident", 1, first.goal, 0)
            .unwrap(),
        CommandOutcome::Applied(first)
    );
    let after = session.navigation_cut().unwrap();
    assert_eq!((after.tick, after.time), (before.tick, before.time));
    assert_eq!(after.agents[0].goal, first.goal);
    assert_eq!(after.agents[0].position, before.agents[0].position);
    assert_eq!(after.agents[1..], before.agents[1..]);
    session.advance("goal-clock-advance", 100).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(matches!(
        session.set_destination("goal-second-resident", 1, [900.0, 600.0], 0),
        Err(CommandError::Apply(
            NavigationSessionError::DestinationTickChanged
        ))
    ));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    session
        .set_destination("goal-second-resident", 1, [900.0, 600.0], 1)
        .unwrap();
    drop(session);
    let mut reopened = NavigationSession::open(&path, setup).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert_eq!(
        reopened
            .set_destination("goal-first-resident", 1, first.goal, 0)
            .unwrap(),
        CommandOutcome::Replayed(first)
    );
    assert!(matches!(
        reopened.set_destination("goal-first-resident", 1, [900.0, 600.0], 0),
        Err(CommandError::Receipt(ReceiptError::ConflictingPayload))
    ));
    assert_eq!(
        reopened.navigation_cut().unwrap().agents[0].goal,
        [900.0, 600.0]
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn guarded_road_edits_preserve_historical_receipts_and_refuse_stale_new_commands() {
    let tmp = Scratch::new();
    let path = tmp.0.join("world");
    let setup = NavigationSetup {
        population: 4,
        seed: 1,
        places: vec![],
    };
    let mut session =
        NavigationSession::create(&path, setup.clone(), [1100.0, 740.0], &[]).unwrap();
    let original = session.observe_road(0, 9).unwrap();
    assert_eq!(original.route, [0, 1, 6, 7, 8, 9]);
    let close = match session
        .edit_road_at_tick("guarded-close-road-zero", 0, 1, true, 0)
        .unwrap()
    {
        CommandOutcome::Applied(reply) => reply,
        CommandOutcome::Replayed(_) => panic!("a new key must not replay"),
    };
    assert!(close.changed && close.closed);
    assert_eq!(close.world_tick, 0);
    assert!(session.observe_road(0, 9).unwrap().route.is_empty());
    session.advance("guarded-road-advance", 100).unwrap();
    let frozen = fs::read(&path).unwrap();
    assert!(matches!(
        session.edit_road_at_tick("guarded-open-road-one", 0, 1, false, 0),
        Err(CommandError::Apply(
            NavigationSessionError::RoadEditTickChanged
        ))
    ));
    assert_eq!(fs::read(&path).unwrap(), frozen);
    assert!(
        matches!(session.edit_road_at_tick("guarded-open-road-one", 0, 1, false, 1).unwrap(),
        CommandOutcome::Applied(reply) if reply.world_tick == 1 && reply.changed && !reply.closed)
    );
    drop(session);
    let mut reopened = NavigationSession::open(&path, setup).unwrap();
    let open = fs::read(&path).unwrap();
    assert!(reopened.preview_checkpoint(&open).unwrap().matches_current);
    assert_eq!(
        reopened
            .edit_road_at_tick("guarded-close-road-zero", 1, 0, true, 0)
            .unwrap(),
        CommandOutcome::Replayed(close)
    );
    assert!(matches!(
        reopened.edit_road_at_tick("guarded-close-road-zero", 0, 1, true, 1),
        Err(CommandError::Receipt(ReceiptError::ConflictingPayload))
    ));
    assert_eq!(reopened.observe_road(0, 9).unwrap().route, original.route);
    assert_eq!(fs::read(&path).unwrap(), open);
}

#[test]
fn guarded_observer_placement_changes_cadence_without_moving_residents() {
    use simumonde_agents::navigation_session::ObserverPosition;
    use simumonde_core::lod::Lod;

    let tmp = Scratch::new();
    let path = tmp.0.join("world");
    let setup = NavigationSetup {
        population: 4,
        seed: 1,
        places: vec![],
    };
    let population = LegacyPopulation::new(4, 1).unwrap();
    let point = [f64::from(population.x()[0]), f64::from(population.y()[0])];
    let far = [
        if point[0] < 1200.0 { 2400.0 } else { 0.0 },
        if point[1] < 800.0 { 1600.0 } else { 0.0 },
    ];
    let mut session = NavigationSession::create(&path, setup.clone(), far, &[]).unwrap();
    let before = session.navigation_cut().unwrap();
    assert_eq!(
        session.resident_schedule(1).unwrap().next_due_tick,
        Some(50)
    );
    let bytes = fs::read(&path).unwrap();
    assert!(matches!(
        session.set_observer_at_tick("place-observer-near", point, 1),
        Err(CommandError::Apply(
            NavigationSessionError::ObserverTickChanged
        ))
    ));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let first = ObserverPosition {
        world_tick: 0,
        point,
    };
    assert_eq!(
        session
            .set_observer_at_tick("place-observer-near", point, 0)
            .unwrap(),
        CommandOutcome::Applied(first)
    );
    let placed = session.navigation_cut().unwrap();
    assert_eq!(placed.agents, before.agents);
    assert_eq!((placed.tick, placed.time), (before.tick, before.time));
    assert_eq!(placed.observer, point);
    let cadence = session.resident_schedule(1).unwrap();
    assert_eq!((cadence.lod, cadence.next_due_tick), (Lod::Near, Some(1)));
    session.advance("observer-clock-step", 100).unwrap();
    assert!(
        session.resident_schedule(1).unwrap().last_update_seconds > cadence.last_update_seconds
    );
    session
        .set_observer_at_tick("place-observer-distant", far, 1)
        .unwrap();
    drop(session);
    let mut reopened = NavigationSession::open(&path, setup).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(reopened.preview_checkpoint(&bytes).unwrap().matches_current);
    assert_eq!(
        reopened
            .set_observer_at_tick("place-observer-near", point, 0)
            .unwrap(),
        CommandOutcome::Replayed(first)
    );
    assert_eq!(reopened.observer_position().unwrap().point, far);
    assert_eq!(fs::read(&path).unwrap(), bytes);
}
