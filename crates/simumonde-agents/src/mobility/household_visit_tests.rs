use super::*;
use crate::decision::Activity;
use crate::decision_transaction::{DecisionPlaces, Place};
use simumonde_core::rng::LegacyRng;

fn two_agents() -> LegacyPopulation {
    let mut population = LegacyPopulation::new(2, 1).unwrap();
    population.x.fill(100.0);
    population.y.fill(100.0);
    population.goal_x.fill(100.0);
    population.goal_y.fill(100.0);
    population.health.fill(100);
    population.energy.fill(50);
    population.hunger.fill(0);
    population.jobs.fill(0);
    population
}

fn schedule(population: LegacyPopulation) -> MobilityWorld {
    let mobility = Mobility::new(population, RoadNetwork::default(), &[]).unwrap();
    let mut world = MobilityWorld::from_initial_mobility(mobility);
    world.set_observer([100.0, 100.0]).unwrap();
    world
}

#[test]
fn scheduled_social_reconsideration_matches_archived_threshold_and_travel_observations() {
    let fixture = include_str!("../../../../fixtures/household-reconsideration-v0.4.126.tsv");
    let mut observations = 0;
    for line in fixture.lines().skip(1) {
        let row: Vec<_> = line.split('\t').collect();
        let mut population = two_agents();
        let start = 28_800.0;
        population.social[0] = row[1].parse().unwrap();
        population.x[1] = row[2].parse().unwrap();
        population.goal_x[1] = population.x[1];
        population.activity[0] = row[4].parse().unwrap();
        population.next_decision[0] = start + 1000.0;
        let mut world = schedule(population);
        world.set_goal(0, [row[3].parse().unwrap(), 100.0]).unwrap();
        // One scheduled slice after this slot's recorded last update
        // reproduces the observed elapsed time fed to its old agent step.
        world.time = start + row[5].parse::<f64>().unwrap() - 6.0;
        world.step_with_needs(0.5, 1.0).unwrap();
        let result = world.mobility().population();
        assert_eq!(
            result.social()[0],
            row[6].parse::<u8>().unwrap(),
            "{}",
            row[0]
        );
        assert_eq!(
            result.next_decision()[0] - start,
            row[7].parse::<f64>().unwrap(),
            "{}",
            row[0]
        );
        assert_eq!(
            result.household_bond(0),
            Some(row[8].parse::<u8>().unwrap()),
            "{}",
            row[0]
        );
        observations += 1;
    }
    assert_eq!(observations, 6);
}

#[test]
fn evening_decision_walks_to_partner_then_shared_progress_allows_reconsideration() {
    let mut population = two_agents();
    population.x[1] = 130.0;
    population.goal_x[1] = 130.0;
    population.home_x[1] = 130.0;
    population.home_y[1] = 100.0;
    population.social[0] = 85;
    population.adjust_household_bond(0, 30);
    let evening = 19.0 * 3600.0;
    population.last_update.fill(evening);
    population.next_decision[0] = evening;
    population.next_decision[1] = evening + 10_000.0;
    population.rng = LegacyRng::new(1); // deterministic evening social choice
    let mut world = schedule(population);
    world.time = evening;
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
    let mut cancelled = Vec::new();
    world
        .step_with_decisions(0.5, 8.0, &[frame; 2], &mut cancelled)
        .unwrap();
    let p = world.mobility().population();
    assert_eq!(p.activity()[0], Activity::Social as u8);
    assert_eq!([p.goal_x()[0], p.goal_y()[0]], [130.0, 100.0]);
    assert!(p.x()[0] > 100.0 && p.x()[0] < 130.0);
    assert_eq!(p.household_bond(0), Some(90));
    let until = p.next_decision()[0];
    assert!(until > world.time());

    // Continue actual movement and needs without asking the decision gate
    // again; the preexisting deadline remains visible until the visit fulfils.
    let mut fulfilled = false;
    for _ in 0..16 {
        world.step_with_needs(0.5, 8.0).unwrap();
        let p = world.mobility().population();
        if p.next_decision()[0] == world.time() {
            assert!((p.x()[0] - 130.0).abs() <= 2.0);
            assert!(p.social()[0] > 85);
            assert_eq!(p.household_bond(0), Some(91));
            assert_eq!(p.household_bond(1), Some(91));
            assert!(world.time() < until);
            fulfilled = true;
            break;
        }
        assert_eq!(p.next_decision()[0], until);
    }
    assert!(fulfilled);
}

#[test]
fn scheduled_home_rest_deadline_matches_archive_observations() {
    let fixture = include_str!("../../../../fixtures/home-rest-deadline-v0.4.126.tsv");
    let mut cases = 0;
    for line in fixture.lines().skip(1) {
        let row: Vec<_> = line.split('\t').collect();
        let mut population = two_agents();
        let start = 28_800.0;
        population.x[1] = 750.0;
        population.y[1] = 900.0;
        population.goal_x[1] = 750.0;
        population.goal_y[1] = 900.0;
        population.energy[0] = row[1].parse().unwrap();
        population.social[0] = 80;
        population.activity[0] = row[3].parse().unwrap();
        population.next_decision[0] = start + 1_000.0;
        let mut world = schedule(population);
        world.set_goal(0, [row[2].parse().unwrap(), 100.0]).unwrap();
        world.time = start + row[4].parse::<f64>().unwrap() - 6.0;
        world.step_with_needs(0.5, 1.0).unwrap();
        let result = world.mobility().population();
        assert_eq!(
            result.energy()[0],
            row[5].parse::<u8>().unwrap(),
            "{}",
            row[0]
        );
        assert_eq!(
            result.next_decision()[0] - start,
            row[6].parse::<f64>().unwrap(),
            "{}",
            row[0]
        );
        cases += 1;
    }
    assert_eq!(cases, 6);
}

#[test]
fn night_decision_returns_home_before_extending_the_rest_deadline() {
    let mut population = two_agents();
    population.x[1] = 750.0;
    population.y[1] = 900.0;
    population.goal_x[1] = 750.0;
    population.goal_y[1] = 900.0;
    population.home_x[0] = 130.0;
    population.home_y[0] = 100.0;
    population.energy[0] = 95;
    population.social[0] = 100;
    let night = 23.0 * 3600.0;
    population.last_update.fill(night);
    population.next_decision[0] = night;
    population.next_decision[1] = night + 10_000.0;
    let mut world = schedule(population);
    world.time = night;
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
    let p = world.mobility().population();
    assert_eq!(p.activity()[0], Activity::Rest as u8);
    assert_eq!([p.goal_x()[0], p.goal_y()[0]], [130.0, 100.0]);
    assert!(p.x()[0] > 100.0 && p.x()[0] < 128.0);
    let planned_decision = p.next_decision()[0];

    let mut settled = false;
    for _ in 0..8 {
        world.step_with_needs(0.5, 8.0).unwrap();
        let p = world.mobility().population();
        if (p.x()[0] - 130.0).abs() <= 18.0 {
            assert_eq!(p.next_decision()[0], world.time() + 400.0);
            let elapsed_deadline = p.next_decision()[0];
            world.step_with_needs(0.5, 8.0).unwrap();
            assert!(world.mobility().population().next_decision()[0] > elapsed_deadline);
            assert_eq!(
                world.mobility().population().next_decision()[0],
                world.time() + 400.0
            );
            settled = true;
            break;
        }
        assert_eq!(p.next_decision()[0], planned_decision);
    }
    assert!(settled);
}
