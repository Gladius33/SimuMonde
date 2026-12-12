#![cfg(feature = "navigation")]

use simumonde_agents::ROUTE_CAP;
use simumonde_agents::movement::{MovementError, MovementInput, MovementPlan};
use simumonde_agents::road::RoadNetwork;

fn direct() -> MovementInput {
    MovementInput {
        position: [1100.0, 740.0],
        goal: [1120.0, 740.0],
        route_count: 0,
        route_cursor: 0,
        nodes: [0; ROUTE_CAP],
        elapsed: 4.0,
        physical: false,
        population: 1,
        agent_id: 1,
        previous_final_leg: true,
    }
}

#[test]
fn historical_primary_movement_trace() {
    let mut count = 0;
    for line in include_str!("../../../fixtures/primary-movement-v0.4.126.tsv")
        .lines()
        .skip(1)
    {
        let f: Vec<_> = line.split('\t').collect();
        let n = |i: usize| f[i].parse::<f64>().unwrap();
        let mut road = RoadNetwork::default();
        if n(10) != 0.0 {
            road.set_closed(0, 1, true).unwrap();
        }
        let mut input = direct();
        input.position = [n(1) as f32, n(2) as f32];
        input.goal = [n(3) as f32, n(4) as f32];
        input.route_count = n(5) as u8;
        input.route_cursor = n(6) as u8;
        input.nodes[0] = n(7) as u8;
        input.elapsed = n(8);
        input.physical = n(9) != 0.0;
        input.previous_final_leg =
            input.route_count != 255 && input.route_cursor >= input.route_count;
        let result = MovementPlan::new(input, &road)
            .unwrap()
            .commit(n(11))
            .unwrap();
        assert_eq!(
            result.position.map(f32::to_bits),
            [n(12) as f32, n(13) as f32].map(f32::to_bits),
            "{}",
            f[0]
        );
        assert_eq!(result.route_cursor, n(14) as u8);
        assert_eq!(result.moving, n(15) != 0.0);
        count += 1;
    }
    assert_eq!(count, 11);
}

#[test]
fn arrival_and_conservative_idle_time() {
    let road = RoadNetwork::default();
    let mut input = direct();
    let result = MovementPlan::new(input, &road)
        .unwrap()
        .commit(1.0)
        .unwrap();
    assert!(result.arrived && result.at_destination);
    assert_eq!(result.direct_arrival_seconds, 0.0);
    input.elapsed = 20.0;
    let result = MovementPlan::new(input, &road)
        .unwrap()
        .commit(1.0)
        .unwrap();
    assert_eq!(result.position, input.goal);
    assert_eq!(result.direct_arrival_seconds, 20.0 - 20.0 / 1.8);
    input.previous_final_leg = false;
    let result = MovementPlan::new(input, &road)
        .unwrap()
        .commit(1.0)
        .unwrap();
    assert_eq!(result.direct_arrival_seconds, 0.0);
}

#[test]
fn reject_invalid_route_and_fraction() {
    let road = RoadNetwork::default();
    let mut input = direct();
    input.route_count = 13;
    assert!(matches!(
        MovementPlan::new(input, &road),
        Err(MovementError::Route)
    ));
    let plan = MovementPlan::new(direct(), &road).unwrap();
    assert_eq!(plan.commit(f64::NAN), Err(MovementError::Fraction));
    input = direct();
    input.elapsed = f64::INFINITY;
    assert!(matches!(
        MovementPlan::new(input, &road),
        Err(MovementError::Time)
    ));
}

#[test]
fn archived_long_commute_route_and_direct_movement_match() {
    // v0.4.126 case 149: direct resident movement, not an ordinary scheduler tick.
    let road = RoadNetwork::default();
    let position = [1800.0, 300.0];
    let goal = [430.0, 350.0];
    let route = road
        .plan(position.map(f64::from), goal.map(f64::from))
        .unwrap();
    assert_eq!(route.count, 4);
    let used_nodes = &route.nodes[..usize::from(route.count)];
    assert!(
        used_nodes
            .iter()
            .all(|node| { usize::from(*node) < simumonde_agents::road::ROAD_NODES.len() })
    );
    assert_eq!(used_nodes, [12, 3, 2, 1]);
    assert!(route.distance > 1300.0 && route.count >= 2);
    assert!((route.distance - 2_384.720_994_468_247).abs() < 1e-9);
    let moved = MovementPlan::new(
        MovementInput {
            position,
            goal,
            route_count: route.count,
            route_cursor: 0,
            nodes: route.nodes,
            elapsed: 30.0,
            physical: false,
            population: 10,
            agent_id: 1,
            previous_final_leg: false,
        },
        &road,
    )
    .unwrap()
    .commit(1.0)
    .unwrap();
    assert_eq!(moved.position.map(f32::to_bits), [0x44dd_417a, 0x437f_11bd]);
    assert_eq!(moved.route_cursor, 0);
    assert!(moved.route_cursor <= route.count);
    assert!(moved.moving && !moved.at_destination);
    let delta = [
        f64::from(moved.position[0] - position[0]),
        f64::from(moved.position[1] - position[1]),
    ];
    assert!(delta[0].hypot(delta[1]) <= 54.1);
}
