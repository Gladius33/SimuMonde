#![cfg(feature = "navigation")]

use simumonde_agents::occupancy::{Occupancy, Rectangle, capacity_for};
use simumonde_agents::spatial::SpatialGrid;

const REFERENCE: &str = include_str!("../../../fixtures/occupancy-boundaries-v0.4.126.tsv");

fn expected(case: u16) -> &'static str {
    let prefix = format!("{case}\t");
    let mut matches = REFERENCE
        .lines()
        .filter_map(|row| row.strip_prefix(&prefix));
    let row = matches.next().expect("pinned case");
    assert!(matches.next().is_none());
    row
}

fn rectangle(x: f64, y: f64, size: f64) -> Rectangle {
    Rectangle {
        x,
        y,
        width: size,
        height: size,
    }
}

fn counts(o: &Occupancy) -> String {
    o.counts()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn decisions(o: &Occupancy, segments: &[([f64; 2], [f64; 2])]) -> String {
    segments
        .iter()
        .map(|&(from, to)| (o.allows(from, to).unwrap() as u8).to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn full(o: &Occupancy, n: usize) -> usize {
    (0..n)
        .filter(|&i| {
            let b = o.building_load(i).unwrap();
            b.occupants >= b.capacity
        })
        .count()
}

#[test]
fn archived_162_incremental_matches_rebuild_for_each_overlapping_move() {
    let capacity = capacity_for("unknown", 12., 12., None).unwrap();
    let places = [
        (rectangle(4., 4., 12.), capacity),
        (rectangle(10., 10., 12.), capacity),
    ];
    let (mut x, mut y) = ([5., 15., 30.], [5., 15., 30.]);
    let mut grid = SpatialGrid::new(100., 100., x.len(), 16.).unwrap();
    grid.rebuild(&x, &y).unwrap();
    let mut occ = Occupancy::new(&places).unwrap();
    occ.rebuild(&grid, &x, &y).unwrap();
    let mut seen = Vec::new();
    for (i, nx, ny) in [
        (0, 11., 11.),
        (1, 25., 25.),
        (2, 16., 16.),
        (0, 4., 4.),
        (2, 90., 90.),
    ] {
        occ.moved([f64::from(x[i]), f64::from(y[i])], [nx, ny])
            .unwrap();
        x[i] = nx as f32;
        y[i] = ny as f32;
        grid.update(i, nx, ny).unwrap();
        let mut rebuilt = Occupancy::new(&places).unwrap();
        rebuilt.rebuild(&grid, &x, &y).unwrap();
        for j in 0..places.len() {
            assert_eq!(occ.building_load(j), rebuilt.building_load(j));
        }
        seen.push(counts(&occ));
    }
    assert_eq!(seen.join(";"), expected(162));
}

#[test]
fn archived_163_overlap_updates_later_gate_and_rebuild() {
    let places = [(rectangle(10., 10., 10.), 1), (rectangle(15., 15., 10.), 1)];
    let mut occ = Occupancy::new(&places).unwrap();
    let mut grid = SpatialGrid::new(100., 100., 1, 16.).unwrap();
    grid.rebuild(&[16.], &[16.]).unwrap();
    occ.rebuild(&grid, &[16.], &[16.]).unwrap();
    let a = full(&occ, places.len());
    occ.moved([16., 16.], [12., 12.]).unwrap();
    let b = full(&occ, places.len());
    let gates = decisions(&occ, &[([30., 30.], [22., 22.]), ([30., 30.], [16., 16.])]);
    grid.rebuild(&[30.], &[30.]).unwrap();
    occ.rebuild(&grid, &[30.], &[30.]).unwrap();
    let c = full(&occ, places.len());
    assert_eq!(format!("{a},{b},{c}\t{gates}"), expected(163));
    assert!(occ.allows([30., 30.], [16., 16.]).unwrap());
}

#[test]
fn archived_164_empty_and_exterior_moves_do_not_increment_occupancy() {
    let mut empty = Occupancy::new(&[]).unwrap();
    let empty_move = empty.allows([0., 0.], [10., 10.]).unwrap() as u8;
    empty.moved([0., 0.], [10., 10.]).unwrap();
    let mut occ = Occupancy::new(&[(rectangle(10., 10., 10.), 1)]).unwrap();
    occ.moved([0., 0.], [5., 5.]).unwrap();
    let outside = counts(&occ);
    occ.moved([5., 5.], [10., 10.]).unwrap();
    let crossing = occ.allows([0., 0.], [20., 20.]).unwrap() as u8;
    occ.moved([10., 10.], [30., 30.]).unwrap();
    assert_eq!(
        format!(
            "{empty_move}\t{}\t{outside}\t{crossing}\t{}",
            empty.counts().count(),
            full(&occ, 1)
        ),
        expected(164),
    );
}

#[test]
fn archived_165_swept_gate_matches_all_endpoint_and_boundary_classes() {
    let mut occ = Occupancy::new(&[(rectangle(10., 10., 10.), 1)]).unwrap();
    occ.moved([0., 0.], [15., 15.]).unwrap();
    let before = occ.checkpoint();
    let crossings = [
        ([0., 15.], [30., 15.]),
        ([15., 0.], [15., 30.]),
        ([0., 0.], [30., 30.]),
        ([0., 9.], [30., 9.]),
        ([0., 10.], [30., 10.]),
        ([15., 15.], [30., 15.]),
        ([0., 0.], [0., 0.]),
    ];
    assert_eq!(decisions(&occ, &crossings), expected(165));
    assert_eq!(occ.checkpoint(), before);
    assert_eq!(counts(&occ), "1");
}

#[test]
fn archived_166_one_departure_reopens_both_overlapping_gates() {
    let places = [(rectangle(10., 10., 10.), 1), (rectangle(18., 10., 10.), 1)];
    let mut occ = Occupancy::new(&places).unwrap();
    occ.moved([0., 0.], [19., 15.]).unwrap();
    let before = occ.allows([15., 15.], [30., 15.]).unwrap() as u8;
    occ.moved([19., 15.], [40., 15.]).unwrap();
    let after = occ.allows([0., 15.], [40., 15.]).unwrap() as u8;
    assert_eq!(
        format!("{before}\t{after}\t{}", full(&occ, 2)),
        expected(166)
    );
}

#[test]
fn archived_167_default_density_and_explicit_limit_match() {
    let defaults = ["farm", "clinic", "market", "homes", "depot", "unknown"]
        .map(|kind| capacity_for(kind, 20., 30., None).unwrap().to_string())
        .join(",");
    let explicit = capacity_for("homes", 20., 30., Some(7)).unwrap();
    assert_eq!(format!("{defaults}\t{explicit}"), expected(167));
}
