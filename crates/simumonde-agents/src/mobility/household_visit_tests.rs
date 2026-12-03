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

#[test]
fn scheduled_weather_is_observable_but_clear_and_rain_match_archived_night_motion() {
    use crate::mobility::{UnknownWeather, Weather};

    fn night_world(label: &str) -> MobilityWorld {
        let start = 23.0 * 3600.0;
        let mut p = two_agents();
        p.x[1] = 750.0;
        p.y[1] = 900.0;
        p.goal_x[1] = 750.0;
        p.goal_y[1] = 900.0;
        p.home_x[0] = 130.0;
        p.home_y[0] = 100.0;
        p.energy.fill(95);
        p.social.fill(100);
        p.last_update.fill(start);
        p.next_decision.copy_from_slice(&[start, start + 10_000.0]);
        let mut world = schedule(p);
        world.time = start;
        world.set_weather_label(label).unwrap();
        world
    }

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
    let mut clear = night_world("clair");
    let mut rain = night_world("pluie");
    assert_eq!(clear.weather(), Weather::Clear);
    assert_eq!(rain.weather(), Weather::Rain);
    assert_eq!(rain.set_weather_label("neige"), Err(UnknownWeather));
    assert_eq!(rain.weather(), Weather::Rain);
    assert_eq!(Weather::from_saved_label(Some("neige")), Weather::Clear);
    assert_eq!(Weather::from_saved_label(Some("nuageux")), Weather::Cloudy);

    let fixture = include_str!("../../../../fixtures/weather-scheduled-v0.4.126.tsv");
    let rows: Vec<_> = fixture
        .lines()
        .skip(1)
        .map(|row| row.split('\t').collect::<Vec<_>>())
        .collect();
    let (observed_clear, observed_rain) = rows.split_at(6);
    assert_eq!(observed_rain.len(), 6);
    for (a, b) in observed_clear.iter().zip(observed_rain) {
        assert_eq!(&a[1..], &b[1..]);
        let left = clear
            .step_with_decisions(0.5, 8.0, &[frame; 2], &mut Vec::new())
            .unwrap();
        let right = rain
            .step_with_decisions(0.5, 8.0, &[frame; 2], &mut Vec::new())
            .unwrap();
        assert_eq!(left, right);
        assert_eq!(
            clear.navigation_checkpoint().agents,
            rain.navigation_checkpoint().agents
        );
        for (world, expected) in [(&clear, a), (&rain, b)] {
            let p = world.mobility().population();
            assert_eq!(world.weather().historical_label(), expected[0]);
            assert_eq!(world.tick(), expected[1].parse::<u64>().unwrap());
            assert_eq!(p.x()[0], expected[2].parse::<f32>().unwrap());
            assert_eq!(p.y()[0], expected[3].parse::<f32>().unwrap());
            assert_eq!(p.activity()[0], expected[4].parse::<u8>().unwrap());
            assert_eq!(p.energy()[0], expected[5].parse::<u8>().unwrap());
            assert_eq!(
                p.next_decision()[0] - 23.0 * 3600.0,
                expected[6].parse::<f64>().unwrap()
            );
        }
    }
}

#[test]
fn read_only_preview_matches_scheduled_fallback_goal_and_archived_first_motion() {
    use crate::decision_transaction::DecisionDestination;

    let fixture = include_str!("../../../../fixtures/household-destination-preview-v0.4.126.tsv");
    let park = Place {
        x: 950.0,
        y: 265.0,
        width: 205.0,
        height: 160.0,
    };
    let places = DecisionPlaces {
        workplace: None,
        clinic: None,
        food: None,
        park,
        alternative_market_exists: false,
        selected_market_changed: false,
        has_admission_request: false,
    };
    let frame = DecisionFrame {
        places,
        current_market: park,
        market_open: false,
        market_has_stock: false,
        market_accessible: false,
        food_waiting: false,
    };
    let evening = 19.0 * 3600.0;
    let mut cases = 0;
    for line in fixture.lines().skip(1) {
        let row: Vec<_> = line.split('\t').collect();
        let count = row[1].parse().unwrap();
        let slot: usize = row[2].parse().unwrap();
        let mut p = LegacyPopulation::new(count, 1).unwrap();
        p.rng = LegacyRng::new(1);
        p.x.fill(800.0);
        p.y.fill(900.0);
        p.goal_x.fill(800.0);
        p.goal_y.fill(900.0);
        p.x[slot] = 100.0;
        p.y[slot] = 100.0;
        p.goal_x[slot] = 100.0;
        p.goal_y[slot] = 100.0;
        p.home_x[slot] = 130.0;
        p.home_y[slot] = 115.0;
        if let Some(partner) = p.household_partner(slot) {
            p.home_x[partner] = 141.0;
            p.home_y[partner] = 120.0;
            p.adjust_household_bond(slot, row[3].parse::<i32>().unwrap() - 60);
        }
        p.health.fill(100);
        p.hunger.fill(0);
        p.energy.fill(50);
        p.energy[slot] = row[4].parse().unwrap();
        p.social.fill(80);
        p.social[slot] = row[5].parse().unwrap();
        p.jobs.fill(0);
        p.last_update.fill(evening);
        p.next_decision.fill(evening + 1000.0);
        p.next_decision[slot] = evening;
        let mut world = schedule(p);
        world.time = evening;
        let before = world.household_visit_checkpoint();
        let before_rng = world.mobility().population().rng_state();
        let p = world.mobility().population();
        let preview = p
            .preview_agent_decision(slot, evening + 6.0, places)
            .unwrap();
        assert_eq!(
            p.preview_agent_decision(slot, evening + 6.0, places)
                .unwrap(),
            preview
        );
        assert_eq!(p.rng_state(), before_rng);
        assert_eq!(
            world.navigation_checkpoint().agents,
            before.navigation.agents
        );
        assert_eq!(world.household_visit_checkpoint().visits, before.visits);
        assert!(!preview.retained);
        let destination = match row[6] {
            "home" => DecisionDestination::Home,
            "partner" => DecisionDestination::PartnerHome { slot: slot ^ 1 },
            "park" => DecisionDestination::Park,
            _ => panic!("unexpected fixture destination"),
        };
        let goal = [
            row[8].parse::<f32>().unwrap(),
            row[9].parse::<f32>().unwrap(),
        ];
        assert_eq!(preview.destination, destination, "{}", row[0]);
        assert_eq!(
            preview.activity as u8,
            row[7].parse::<u8>().unwrap(),
            "{}",
            row[0]
        );
        assert_eq!(preview.goal, goal, "{}", row[0]);

        world
            .step_with_decisions(0.5, 1.0, &vec![frame; count], &mut Vec::new())
            .unwrap();
        let p = world.mobility().population();
        assert_eq!(p.activity()[slot], preview.activity as u8, "{}", row[0]);
        assert_eq!(
            [p.goal_x()[slot], p.goal_y()[slot]],
            preview.goal,
            "{}",
            row[0]
        );
        assert_eq!(
            [p.x()[slot], p.y()[slot]],
            [
                row[10].parse::<f32>().unwrap(),
                row[11].parse::<f32>().unwrap()
            ],
            "{}",
            row[0]
        );
        cases += 1;
    }
    assert_eq!(cases, 6);
}
