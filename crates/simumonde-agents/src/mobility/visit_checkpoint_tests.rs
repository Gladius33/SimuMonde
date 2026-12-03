use super::*;
use crate::LegacyPopulation;
use crate::decision_transaction::{DecisionPlaces, Place};
use crate::mobility::{DecisionFrame, Mobility};
use crate::road::RoadNetwork;

fn world(seed: u32) -> MobilityWorld {
    let mut population = LegacyPopulation::new(2, seed).unwrap();
    population.x.copy_from_slice(&[100.0, 130.0]);
    population.y.fill(100.0);
    population.goal_x.copy_from_slice(&[100.0, 130.0]);
    population.goal_y.fill(100.0);
    population.home_x[1] = 130.0;
    population.home_y[1] = 100.0;
    population.health.fill(100);
    population.energy.fill(50);
    population.hunger.fill(0);
    population.jobs.fill(0);
    population.social[0] = 85;
    population.adjust_household_bond(0, 30);
    let evening = 19.0 * 3600.0;
    population.last_update.fill(evening);
    population.next_decision[0] = evening;
    population.next_decision[1] = evening + 10_000.0;
    population.rng = LegacyRng::new(seed);
    let mobility = Mobility::new(population, RoadNetwork::default(), &[]).unwrap();
    let mut world = MobilityWorld::from_initial_mobility(mobility);
    world.time = evening;
    world.set_observer([100.0, 100.0]).unwrap();
    world
}

fn decide(world: &mut MobilityWorld) {
    let park = Place {
        x: 400.0,
        y: 400.0,
        width: 40.0,
        height: 40.0,
    };
    let frame = DecisionFrame {
        places: DecisionPlaces {
            workplace: None,
            clinic: None,
            food: None,
            park,
            alternative_market_exists: false,
            selected_market_changed: false,
            has_admission_request: false,
        },
        current_market: park,
        market_open: false,
        market_has_stock: false,
        market_accessible: false,
        food_waiting: false,
    };
    world
        .step_with_decisions(0.5, 8.0, &[frame; 2], &mut Vec::new())
        .unwrap();
}

fn assert_same_visit(a: &MobilityWorld, b: &MobilityWorld) {
    let a = a.household_visit_checkpoint();
    let b = b.household_visit_checkpoint();
    assert_eq!(a.visits, b.visits);
    assert_eq!(a.household_bonds, b.household_bonds);
    assert_eq!(a.weather, b.weather);
    assert_eq!(a.decision_rng, b.decision_rng);
    assert_eq!(
        (a.captured_time, a.captured_tick),
        (b.captured_time, b.captured_tick)
    );
    assert_eq!(a.navigation.agents, b.navigation.agents);
    assert_eq!(a.navigation.infrastructure, b.navigation.infrastructure);
}

#[test]
fn fresh_scheduled_world_resumes_visit_bond_deadline_and_same_next_choice() {
    let mut uninterrupted = world(1);
    decide(&mut uninterrupted);
    let p = uninterrupted.mobility().population();
    assert_eq!(p.activity()[0], Activity::Social as u8);
    assert_eq!(p.goal_x()[0], 130.0);
    assert!(p.x()[0] > 100.0 && p.x()[0] < 130.0);
    let saved = uninterrupted.household_visit_checkpoint();
    assert_eq!(saved.household_bonds, [90]);
    let mut resumed = world(2);
    // Make it observable that restore replaces these columns, unlike the
    // navigation-only checkpoint. Non-social needs used by the decision
    // remain in equivalent eligibility bands in both worlds.
    resumed.mobility.population.household_trust[0] = 3;
    resumed.mobility.population.home_x[1] = 2350.0;
    assert_ne!(
        resumed.household_visit_checkpoint().decision_rng,
        saved.decision_rng
    );
    resumed.restore_household_visit_checkpoint(&saved).unwrap();
    assert_same_visit(&uninterrupted, &resumed);

    let mut visited = false;
    for _ in 0..16 {
        assert_eq!(
            uninterrupted.step_with_needs(0.5, 8.0).unwrap(),
            resumed.step_with_needs(0.5, 8.0).unwrap()
        );
        assert_same_visit(&uninterrupted, &resumed);
        let p = resumed.mobility().population();
        if p.next_decision()[0] == resumed.time() {
            assert_eq!(p.household_bond(0), Some(91));
            assert_eq!(p.household_bond(1), Some(91));
            let stream_before = p.rng_state();
            decide(&mut uninterrupted);
            decide(&mut resumed);
            assert_same_visit(&uninterrupted, &resumed);
            assert_ne!(resumed.mobility().population().rng_state(), stream_before);
            visited = true;
            break;
        }
    }
    assert!(visited);
}

#[test]
fn inconsistent_clock_social_or_navigation_data_never_leaks_partial_restore() {
    let mut source = world(1);
    decide(&mut source);
    let wanted = source.household_visit_checkpoint();
    let mut receiver = world(2);
    let original = world(2);
    let mut wrong_clock = wanted.clone();
    wrong_clock.captured_tick += 1;
    assert_eq!(
        receiver.restore_household_visit_checkpoint(&wrong_clock),
        Err(HouseholdVisitError::Clock)
    );
    assert_same_visit(&receiver, &original);
    let mut bad_late_social = wanted.clone();
    bad_late_social.visits[1].social_remainder = f32::NAN;
    assert_eq!(
        receiver.restore_household_visit_checkpoint(&bad_late_social),
        Err(HouseholdVisitError::Visit { slot: 1 })
    );
    assert_same_visit(&receiver, &original);
    let mut bad_bond = wanted.clone();
    bad_bond.household_bonds[0] = 101;
    assert_eq!(
        receiver.restore_household_visit_checkpoint(&bad_bond),
        Err(HouseholdVisitError::Bond)
    );
    assert_same_visit(&receiver, &original);
    let mut invalid_navigation = wanted;
    invalid_navigation.navigation.agents[1].position[0] = f32::NAN;
    assert!(matches!(
        receiver.restore_household_visit_checkpoint(&invalid_navigation),
        Err(HouseholdVisitError::Navigation(_))
    ));
    assert_same_visit(&receiver, &original);
}

#[test]
fn disk_save_replaces_and_reopens_a_real_mid_visit_with_same_continuation() {
    let dir = scratch();
    let path = dir.0.join("visit.sm");
    let mut source = world(1);
    source.save_household_visit_file(&path).unwrap();
    let initial = std::fs::read(&path).unwrap();
    decide(&mut source);
    source.set_weather(Weather::Rain);
    source.save_household_visit_file(&path).unwrap();
    assert_ne!(std::fs::read(&path).unwrap(), initial);
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    let framed = simumonde_core::command_checkpoint::load(&path).unwrap();
    assert_eq!(&framed.state[..10], b"SMVISD02\x02\x00");

    let mut resumed = world(2);
    resumed.recover_household_visit_file(&path).unwrap();
    assert_eq!(resumed.weather(), Weather::Rain);
    assert_same_visit(&source, &resumed);
    let mut visited = false;
    for _ in 0..16 {
        let uninterrupted = source.step_with_needs(0.5, 8.0).unwrap();
        assert_eq!(resumed.step_with_needs(0.5, 8.0).unwrap(), uninterrupted);
        assert_same_visit(&source, &resumed);
        let p = resumed.mobility().population();
        if p.next_decision()[0] == resumed.time() {
            assert_eq!(p.household_bond(1), Some(91));
            let original_rng = p.rng_state();
            decide(&mut source);
            decide(&mut resumed);
            assert_same_visit(&source, &resumed);
            assert_ne!(resumed.mobility().population().rng_state(), original_rng);
            visited = true;
            break;
        }
    }
    assert!(visited);
}

#[test]
fn valid_container_cannot_hide_malformed_late_row_lengths_or_section_clock() {
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
    let dir = scratch();
    let path = dir.0.join("visit.sm");
    let mut source = world(1);
    decide(&mut source);
    source.save_household_visit_file(&path).unwrap();
    let framed = command_checkpoint::load(&path).unwrap();
    let mut receiver = world(2);
    let before = world(2);

    let mut bad_late_row = framed.state.clone();
    let remainder = bad_late_row.len() - 26 + 13;
    bad_late_row[remainder..remainder + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    command_checkpoint::save(&path, &bad_late_row, &CommandReceipts::default()).unwrap();
    let malformed = std::fs::read(&path).unwrap();
    assert!(matches!(
        receiver.recover_household_visit_file(&path),
        Err(HouseholdVisitFileError::Visit(HouseholdVisitError::Visit {
            slot: 1
        }))
    ));
    assert_eq!(std::fs::read(&path).unwrap(), malformed);
    assert_same_visit(&receiver, &before);

    let mut bad_lengths = framed.state.clone();
    bad_lengths[30..34].copy_from_slice(&u32::MAX.to_le_bytes());
    command_checkpoint::save(&path, &bad_lengths, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        receiver.recover_household_visit_file(&path),
        Err(HouseholdVisitFileError::TooLarge)
    ));
    assert_same_visit(&receiver, &before);

    let mut bad_weather = framed.state.clone();
    bad_weather[42] = 3;
    command_checkpoint::save(&path, &bad_weather, &CommandReceipts::default()).unwrap();
    receiver.set_weather(Weather::Cloudy);
    assert!(matches!(
        receiver.recover_household_visit_file(&path),
        Err(HouseholdVisitFileError::Weather)
    ));
    assert_eq!(receiver.weather(), Weather::Cloudy);
    receiver.set_weather(Weather::Clear);
    assert_same_visit(&receiver, &before);

    let mut bad_clock = framed.state;
    bad_clock[10..18].copy_from_slice(&0_u64.to_le_bytes());
    command_checkpoint::save(&path, &bad_clock, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        receiver.recover_household_visit_file(&path),
        Err(HouseholdVisitFileError::Visit(HouseholdVisitError::Clock))
    ));
    assert_same_visit(&receiver, &before);
}

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch() -> Scratch {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    loop {
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("simumonde-visit-{}-{id}", std::process::id()));
        match std::fs::create_dir(&path) {
            Ok(()) => return Scratch(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => panic!("cannot create household visit test directory: {error}"),
        }
    }
}

#[test]
fn legacy_visit_file_resumes_with_explicit_clear_weather_default() {
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
    let dir = scratch();
    let path = dir.0.join("legacy-visit.sm");
    let mut source = world(1);
    decide(&mut source);
    source.save_household_visit_file(&path).unwrap();
    let framed = command_checkpoint::load(&path).unwrap();
    // Independently write the previous inner layout under the core CRC,
    // with an unchanged navigation section and no weather byte.
    let mut legacy = framed.state;
    legacy[..10].copy_from_slice(b"SMVISD01\x01\x00");
    legacy.remove(42);
    command_checkpoint::save(&path, &legacy, &CommandReceipts::default()).unwrap();

    let mut receiver = world(2);
    receiver.set_weather(Weather::Rain);
    receiver.recover_household_visit_file(&path).unwrap();
    assert_eq!(receiver.weather(), Weather::Clear);
    assert_same_visit(&source, &receiver);
    assert_eq!(
        source.step_with_needs(0.5, 8.0).unwrap(),
        receiver.step_with_needs(0.5, 8.0).unwrap()
    );
    assert_same_visit(&source, &receiver);
}
