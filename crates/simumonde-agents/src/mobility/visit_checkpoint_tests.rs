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
