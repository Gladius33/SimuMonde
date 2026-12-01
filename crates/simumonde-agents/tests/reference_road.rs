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
