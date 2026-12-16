#![cfg(feature = "navigation")]

use simumonde_agents::occupancy::Rectangle;
use simumonde_agents::spatial::{GridError, SpatialGrid};

#[test]
fn historical_swept_collision_trace() {
    let mut count = 0;
    for line in include_str!("../../../fixtures/spatial-grid-v0.4.126.tsv")
        .lines()
        .skip(1)
    {
        let f: Vec<_> = line.split('\t').collect();
        let n = |i: usize| f[i].parse::<u64>().unwrap();
        let (mut x, mut y) = (vec![1.0f32, 5.0], vec![2.0f32, 2.0]);
        let (mut tx, mut ty) = (9.0, 2.0);
        match f[0] {
            "departure" => tx = 0.0,
            "overlap-out" => {
                x[0] = 4.8;
                tx = 4.0;
            }
            "overlap-in" => {
                x[0] = 4.8;
                tx = 6.0;
            }
            "zero" => tx = 1.0,
            "budget" => {
                x = vec![5.0; 515];
                y = vec![5.0; 515];
                x[0] = 1.0;
                y[0] = 4.1;
                tx = 6.0;
                ty = 4.1;
            }
            "capacity" => {
                x = vec![5.0; 34];
                y = vec![5.0; 34];
                x[33] = 1.0;
            }
            _ => {}
        }
        let mut grid = SpatialGrid::new(20.0, 20.0, x.len(), 4.0).unwrap();
        grid.rebuild(&x, &y).unwrap();
        if f[0] == "moved-away" {
            x[1] = 15.0;
            grid.update(1, 15.0, 2.0).unwrap();
        }
        let fraction = if f[0] == "capacity" {
            f64::from(u8::from(grid.admit(33, 5.0, 5.0, 32).unwrap()))
        } else {
            grid.fraction(0, [f64::from(x[0]), f64::from(y[0])], [tx, ty], &x, &y, 0.6)
                .unwrap()
        };
        assert!((fraction - f[1].parse::<f64>().unwrap()).abs() < 1e-12);
        let m = grid.metrics();
        let d = grid.density();
        assert_eq!(
            [
                m.queries,
                m.checks,
                m.budget_stops,
                m.blocked,
                m.capacity_stops
            ],
            [n(2), n(3), n(4), n(5), n(6)]
        );
        assert_eq!(
            [d.occupied as u64, u64::from(d.max), d.total as u64],
            [n(7), n(8), n(9)]
        );
        count += 1;
    }
    assert_eq!(count, 8);
}

#[test]
fn rectangle_and_incremental_index() {
    let mut grid = SpatialGrid::new(20.0, 20.0, 5, 4.0).unwrap();
    let mut x = [0.0, 4.0, 8.0, 9.0, 21.0];
    let mut y = [0.0, 4.0, 8.0, 9.0, 21.0];
    grid.rebuild(&x, &y).unwrap();
    assert_eq!(grid.key(-1.0, -1.0).unwrap(), 0);
    assert_eq!(grid.key(21.0, 21.0).unwrap(), 35);
    let r = Rectangle {
        x: 4.0,
        y: 4.0,
        width: 4.0,
        height: 4.0,
    };
    assert_eq!(grid.rectangle_count(r, &x, &y).unwrap(), 2);
    x[0] = 6.0;
    y[0] = 6.0;
    grid.update(0, 6.0, 6.0).unwrap();
    assert_eq!(grid.rectangle_count(r, &x, &y).unwrap(), 3);
    assert_eq!(grid.density().total, 5);
    assert_eq!(grid.allocated_bytes(), 4 * (2 * 36 + 3 * 5));
    let before = grid.density();
    assert_eq!(grid.rebuild(&[f32::NAN], &[1.0]), Err(GridError::Geometry));
    assert_eq!(grid.density(), before);
}

#[test]
fn bounded_allocation_and_saturation() {
    assert!(matches!(
        SpatialGrid::new(1e20, 1e20, 1, 4.0),
        Err(GridError::Dimensions)
    ));
    let mut grid = SpatialGrid::new(2400.0, 1600.0, 100_000, 4.0).unwrap();
    assert_eq!(grid.allocated_bytes(), 4 * (2 * 601 * 401 + 300_000));
    let mut x = vec![5.0; 34];
    let y = vec![5.0; 34];
    x[33] = 1.0;
    grid.rebuild(&x, &y).unwrap();
    assert!(!grid.admit(33, 5.0, 5.0, 32).unwrap());
    assert!(grid.admit(0, 5.0, 5.0, 32).unwrap());
    for i in [0, 1] {
        x[i] = 9.0;
        grid.update(i, 9.0, 5.0).unwrap();
    }
    assert!(grid.admit(33, 5.0, 5.0, 32).unwrap());
    assert_eq!(grid.density().total, 34);
}

#[test]
fn archived_283_exact_swept_disc_allows_departure_but_not_tunnelling() {
    let (mut x, y) = ([1., 5.], [2., 2.]);
    let mut g = SpatialGrid::new(20., 20., x.len(), 4.).unwrap();
    g.rebuild(&x, &y).unwrap();
    assert!(g.fraction(0, [1., 2.], [9., 2.], &x, &y, 0.6).unwrap() < 0.5);
    assert_eq!(g.fraction(0, [1., 2.], [0., 2.], &x, &y, 0.6).unwrap(), 1.);
    x[0] = 4.8;
    g.update(0, 4.8, 2.).unwrap();
    assert_eq!(g.fraction(0, [4.8, 2.], [4., 2.], &x, &y, 0.6).unwrap(), 1.);
    assert_eq!(g.fraction(0, [4.8, 2.], [6., 2.], &x, &y, 0.6).unwrap(), 0.);
}

#[test]
fn archived_284_exact_index_removes_then_restores_the_original_blocker() {
    let (mut x, y) = ([1., 5.], [2., 2.]);
    let mut g = SpatialGrid::new(20., 20., x.len(), 4.).unwrap();
    g.rebuild(&x, &y).unwrap();
    x[1] = 15.;
    g.update(1, 15., 2.).unwrap();
    assert_eq!(g.fraction(0, [1., 2.], [9., 2.], &x, &y, 0.6).unwrap(), 1.);
    x[1] = 5.;
    g.update(1, 5., 2.).unwrap();
    assert!(g.fraction(0, [1., 2.], [9., 2.], &x, &y, 0.6).unwrap() < 1.);
}

#[test]
fn archived_290_exact_budget_exhaustion_is_not_a_geometrically_blocked_move() {
    let (mut x, mut y) = (vec![5.0; 515], vec![5.0; 515]);
    x[0] = 1.;
    y[0] = 4.1;
    let mut g = SpatialGrid::new(20., 20., x.len(), 4.).unwrap();
    g.rebuild(&x, &y).unwrap();
    assert_eq!(
        g.fraction(0, [1., 4.1], [6., 4.1], &x, &y, 0.6).unwrap(),
        0.
    );
    let m = g.metrics();
    assert_eq!(
        (m.queries, m.budget_stops, m.checks, m.blocked),
        (1, 1, 513, 0)
    );
}
