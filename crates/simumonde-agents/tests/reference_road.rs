#![cfg(feature = "navigation")]

use simumonde_agents::road::{RoadError, RoadNetwork};

#[test]
fn historical_road_routes() {
    let mut rows = 0;
    for line in include_str!("../../../fixtures/road-routes-v0.4.126.tsv")
        .lines()
        .skip(1)
    {
        let f: Vec<_> = line.split('\t').collect();
        let n = |i: usize| f[i].parse::<f64>().unwrap();
        let mut road = RoadNetwork::default();
        if f[4] != "-" {
            for key in f[4].split(',').map(|s| s.parse::<u8>().unwrap()) {
                road.set_closed(key / 14, key % 14, true).unwrap();
            }
        }
        let route = road.plan([n(0), n(1)], [n(2), n(3)]).unwrap();
        assert_eq!(route.count, f[5].parse::<u8>().unwrap());
        if f[6] != "-" {
            let expected: Vec<u8> = f[6].split(',').map(|s| s.parse().unwrap()).collect();
            assert_eq!(&route.nodes[..usize::from(route.count)], expected);
        }
        assert!((route.distance - n(7)).abs() < 1e-9, "row {rows}");
        rows += 1;
    }
    assert_eq!(rows, 11);
}

#[test]
fn closed_segments_and_isolated_junction() {
    let mut road = RoadNetwork::default();
    assert_eq!(road.path(0, 9).unwrap(), [0, 1, 6, 7, 8, 9]);
    assert!(road.set_closed(1, 0, true).unwrap());
    assert!(!road.set_closed(0, 1, true).unwrap());
    assert!(road.path(0, 9).unwrap().is_empty());
    assert!(road.blocked_leg([350.0, 600.0], [350.0, 800.0]));
    assert!(!road.blocked_leg([0.0, 600.0], [0.0, 800.0]));
    assert!(!road.blocked_leg([350.0, 690.0], [700.0, 690.0]));
    assert!(road.set_closed(0, 1, false).unwrap());
    assert_eq!(road.path(0, 9).unwrap(), [0, 1, 6, 7, 8, 9]);
    assert_eq!(road.set_closed(0, 9, true), Err(RoadError::Edge));
    assert_eq!(road.path(14, 0), Err(RoadError::Node));
}

#[test]
fn stable_junction_lanes_and_geometry() {
    let mut road = RoadNetwork::default();
    let mut lanes = Vec::new();
    for id in 1..=49 {
        let p = road.junction(1, id).unwrap();
        assert_eq!(p, road.junction(1, id).unwrap());
        assert!((688.0..=712.0).contains(&p[0]));
        assert!((678.0..=702.0).contains(&p[1]));
        if !lanes.contains(&p) {
            lanes.push(p);
        }
    }
    assert!(lanes.len() > 10);
    road.set_closed(0, 1, true).unwrap();
    assert_eq!(road.junction(1, 9).unwrap(), [700.0, 690.0]);
    assert_eq!(
        road.plan([f64::NAN, 0.0], [0.0, 0.0]),
        Err(RoadError::Geometry)
    );
}

#[test]
fn archived_case_148_all_road_node_pairs_are_exact_and_independent() {
    use simumonde_agents::road::{ROAD_EDGES, ROAD_NODES};

    let road = RoadNetwork::default();
    let mut keys = std::collections::BTreeSet::new();
    for row in include_str!("../../../fixtures/road-node-paths-v0.4.126.tsv")
        .lines()
        .skip(1)
    {
        let mut cols = row.split('\t');
        let start = cols.next().unwrap().parse::<u8>().unwrap();
        let end = cols.next().unwrap().parse::<u8>().unwrap();
        let expected = cols
            .next()
            .unwrap()
            .split(',')
            .map(|s| s.parse::<u8>().unwrap())
            .collect::<Vec<_>>();
        assert!(cols.next().is_none());
        assert!(keys.insert((start, end)));
        assert_eq!(expected.first(), Some(&start));
        assert_eq!(expected.last(), Some(&end));
        assert!(
            expected.windows(2).all(|p| {
                ROAD_EDGES.contains(&(p[0], p[1])) || ROAD_EDGES.contains(&(p[1], p[0]))
            })
        );
        let original = road.path(start, end).unwrap();
        assert_eq!(original, expected, "path {start} to {end}");
        let mut other = road.path(start, end).unwrap();
        assert_eq!(other, original);
        other[0] = u8::MAX;
        assert_eq!(road.path(start, end).unwrap(), original);
    }
    assert_eq!(keys.len(), ROAD_NODES.len().pow(2));
    assert_eq!(road.path(100, 0), Err(RoadError::Node));
}

#[test]
fn archived_238_closed_barrier_contact_and_evacuation_are_directional() {
    // All six exact calls in archived road-closure.test.mjs case 238.
    for (from, to, edge, expected) in [
        ([900.0, 600.0], [900.0, 800.0], (1, 2), true),
        ([700.0, 600.0], [700.0, 800.0], (1, 2), false),
        ([700.0, 690.0], [900.0, 690.0], (1, 2), true),
        ([900.0, 690.0], [700.0, 690.0], (1, 2), false),
        ([900.0, 690.0], [900.0, 800.0], (1, 2), true),
        ([600.0, 850.0], [800.0, 850.0], (1, 6), true),
    ] {
        let mut road = RoadNetwork::default();
        assert!(road.set_closed(edge.0, edge.1, true).unwrap());
        assert_eq!(road.blocked_leg(from, to), expected, "{from:?} → {to:?}");
    }
}

fn restored_position(at: [f32; 2]) -> simumonde_agents::mobility::MobilityWorld {
    use simumonde_agents::mobility::MobilityWorld;
    let mut world = MobilityWorld::new(1, 1, RoadNetwork::default(), &[]).unwrap();
    let mut cut = world.navigation_checkpoint();
    let row = &mut cut.agents[0];
    row.position = at;
    row.goal = at;
    row.moving = false;
    row.route_count = 0;
    row.route_cursor = 0;
    row.route_nodes.fill(0);
    world.restore_navigation_checkpoint(&cut).unwrap();
    world
}

#[test]
fn archived_242_goal_is_bounded_before_measuring() {
    let mut world = restored_position([2390.0, 690.0]);
    let first = world.navigation_checkpoint();
    assert!(world.set_goal(0, [2500.0, 690.0]).is_err());
    assert!(world.set_legacy_clamped_goal(0, [f64::NAN, 690.0]).is_err());
    assert!(
        world
            .set_legacy_clamped_goal(0, [2500.0, f64::INFINITY])
            .is_err()
    );
    assert!(world.set_legacy_clamped_goal(1, [2500.0, 690.0]).is_err());
    let last = world.navigation_checkpoint();
    assert_eq!(last.agents, first.agents);
    assert_eq!((last.tick, last.time), (first.tick, first.time));

    assert_eq!(
        world.set_legacy_clamped_goal(0, [2500.0, 690.0]).unwrap(),
        10.0
    );
    let bounded = world.navigation_checkpoint();
    assert_eq!(bounded.agents[0].goal, [2400.0, 690.0]);
    assert_eq!(bounded.agents[0].position, [2390.0, 690.0]);
    assert_eq!((bounded.tick, bounded.time), (first.tick, first.time));
}

#[test]
fn archived_241_alternate_access_is_exact_after_native_reopen() {
    use simumonde_agents::mobility::MobilityWorld;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    let mut world = restored_position([525.0, 700.0]);
    for (a, b) in [(1, 2), (1, 6), (1, 10), (0, 1)] {
        world.set_road_closed(a, b, true).unwrap();
    }
    let distance = world.set_legacy_clamped_goal(0, [1600.0, 1030.0]).unwrap();
    assert!((distance - 1_273.530_453_912_395_2).abs() < 1e-9);
    let saved = world.navigation_checkpoint();
    let row = saved.agents[0];
    assert_eq!(row.goal, [1600.0, 1030.0]);
    assert_eq!(row.route_count, 3);
    assert_eq!(row.route_cursor, 0);
    assert_eq!(&row.route_nodes[..3], [6, 7, 8]);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("simumonde-road-241-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("navigation.bin");
    world.save_navigation_file(&path).unwrap();
    let bytes = fs::read(&path).unwrap();

    let mut copy = MobilityWorld::new(1, 1, RoadNetwork::default(), &[]).unwrap();
    copy.recover_navigation_file(&path).unwrap();
    assert_eq!(copy.navigation_checkpoint().agents, saved.agents);
    assert_eq!(copy.road_closure_checkpoint(), saved.infrastructure.0);
    assert_eq!(
        copy.set_legacy_clamped_goal(0, [1600.0, 1030.0]).unwrap(),
        distance
    );
    let rebuilt = copy.navigation_checkpoint();
    assert_eq!(rebuilt.agents, saved.agents);
    assert_eq!((rebuilt.tick, rebuilt.time), (saved.tick, saved.time));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    drop(copy);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn archived_239_blocked_destination_routes_again_after_native_reopen() {
    use simumonde_agents::mobility::MobilityWorld;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    let mut world = restored_position([700.0, 690.0]);
    world.set_goal(0, [900.0, 690.0]).unwrap();
    let closed = world.set_road_closed(1, 2, true).unwrap();
    assert!(closed.changed && closed.replanned == 1);
    let waiting = world.navigation_checkpoint();
    assert_eq!(waiting.agents[0].route_count, u8::MAX);
    assert_eq!(waiting.agents[0].goal, [900.0, 690.0]);
    assert_eq!(waiting.agents[0].position, [700.0, 690.0]);

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("simumonde-road-239-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("navigation.bin");
    world.save_navigation_file(&path).unwrap();
    let saved = fs::read(&path).unwrap();

    let mut copy = MobilityWorld::new(1, 1, RoadNetwork::default(), &[]).unwrap();
    copy.recover_navigation_file(&path).unwrap();
    assert_eq!(copy.navigation_checkpoint().agents, waiting.agents);
    assert_eq!(copy.road_closure_checkpoint(), waiting.infrastructure.0);

    let reopened = copy.set_road_closed(1, 2, false).unwrap();
    assert!(reopened.changed && reopened.replanned == 1);
    let route = copy.navigation_checkpoint();
    assert_eq!(route.agents[0].route_count, 0);
    assert_eq!(route.agents[0].route_cursor, 0);
    assert_eq!(route.agents[0].goal, waiting.agents[0].goal);
    assert_eq!(route.agents[0].position, waiting.agents[0].position);
    assert_eq!((route.tick, route.time), (waiting.tick, waiting.time));
    assert_ne!(route.infrastructure.0, waiting.infrastructure.0);
    assert_eq!(fs::read(&path).unwrap(), saved);
    drop(copy);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn archived_301_distributed_access_covers_every_junction() {
    use simumonde_agents::road::ROAD_NODES;
    use std::collections::BTreeSet;

    // Derived from the pinned spatial suite and its agent-43 probe.
    let probe = [
        ([12.0, 702.0], 28),
        ([712.0, 702.0], 49),
        ([1112.0, 702.0], 49),
        ([1612.0, 702.0], 49),
        ([2400.0, 702.0], 28),
        ([12.0, 1042.0], 28),
        ([712.0, 1042.0], 49),
        ([1112.0, 1042.0], 49),
        ([1612.0, 1042.0], 49),
        ([2400.0, 1042.0], 28),
        ([712.0, 12.0], 28),
        ([712.0, 1600.0], 28),
        ([1612.0, 12.0], 28),
        ([1612.0, 1600.0], 28),
    ];
    assert_eq!(probe.len(), ROAD_NODES.len());
    let road = RoadNetwork::default();
    for (node, (agent_43, distinct)) in probe.into_iter().enumerate() {
        let node = u8::try_from(node).unwrap();
        let points: Vec<_> = (1..=1000)
            .map(|id| road.junction(node, id).unwrap())
            .collect();
        let lanes: BTreeSet<_> = points
            .iter()
            .map(|&[x, y]| {
                assert!((0.0..=2400.0).contains(&x) && (0.0..=1600.0).contains(&y));
                [x.to_bits(), y.to_bits()]
            })
            .collect();
        assert_eq!(lanes.len(), distinct, "junction {node}");
        assert_eq!(points[42], agent_43, "junction {node}");
        assert_eq!(road.junction(node, 43).unwrap(), agent_43);
    }
}

#[test]
fn archived_302_junction_lane_and_closed_geometry_survive_native_reopen() {
    use simumonde_agents::ROUTE_CAP;
    use simumonde_agents::mobility::MobilityWorld;
    use simumonde_agents::movement::{MovementInput, MovementPlan};
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    let make = || MobilityWorld::new(100, 93, RoadNetwork::default(), &[]).unwrap();
    let mut world = make();
    let target = |world: &MobilityWorld| {
        let mut road = RoadNetwork::default();
        road.restore_closures(&world.road_closure_checkpoint())
            .unwrap();
        let mut nodes = [0; ROUTE_CAP];
        nodes[0] = 1;
        MovementPlan::new(
            MovementInput {
                position: [680.0, 690.0],
                goal: [760.0, 690.0],
                route_count: 1,
                route_cursor: 0,
                nodes,
                elapsed: 60.0,
                physical: false,
                population: 100,
                agent_id: 43,
                previous_final_leg: false,
            },
            &road,
        )
        .unwrap()
        .desired()
    };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("simumonde-road-302-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for (name, expected) in [("open", [712.0, 702.0]), ("closed", [700.0, 690.0])] {
        if name == "closed" {
            assert!(world.set_road_closed(1, 2, true).unwrap().changed);
        }
        let path = dir.join(name);
        let actual = target(&world);
        for (coordinate, reference) in actual.into_iter().zip(expected) {
            assert!((coordinate - reference).abs() < 1e-9);
        }
        world.save_navigation_file(&path).unwrap();
        let bytes = fs::read(&path).unwrap();
        let mut resumed = make();
        resumed.recover_navigation_file(&path).unwrap();
        assert_eq!(
            resumed.road_closure_checkpoint(),
            world.road_closure_checkpoint()
        );
        assert_eq!(target(&resumed), actual);
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    fs::remove_dir_all(dir).unwrap();
}
