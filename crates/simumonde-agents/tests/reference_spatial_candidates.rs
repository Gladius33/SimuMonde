#![cfg(feature = "navigation")]

use simumonde_agents::occupancy::Rectangle;
use simumonde_agents::spatial::{GridError, SpatialGrid};

#[test]
fn historical_rectangle_candidates_preserve_order() {
    let mut x = [0.0, 4.0, 4.0, 8.0, 7.9, 12.0, 16.0, 16.0];
    let mut y = [0.0, 4.0, 4.0, 4.0, 7.9, 12.0, 16.0, 4.0];
    let mut grid = SpatialGrid::new(16.0, 16.0, x.len(), 4.0).unwrap();
    grid.rebuild(&x, &y).unwrap();
    let mut out = Vec::with_capacity(x.len());
    let mut cases = 0;
    for line in include_str!("../../../fixtures/rectangle-candidates-v0.4.126.tsv")
        .lines()
        .skip(1)
    {
        let v: Vec<&str> = line.split('\t').collect();
        let name = v[0];
        if name == "moved" {
            x[0] = 4.0;
            y[0] = 4.0;
            grid.update(0, 4.0, 4.0).unwrap();
        } else if name == "rebuilt" {
            grid.rebuild(&x, &y).unwrap();
        }
        let r = Rectangle {
            x: v[1].parse().unwrap(),
            y: v[2].parse().unwrap(),
            width: v[3].parse().unwrap(),
            height: v[4].parse().unwrap(),
        };
        let expected: Vec<usize> = if v[5] == "-" {
            vec![]
        } else {
            v[5].split(',').map(|s| s.parse().unwrap()).collect()
        };
        grid.rectangle_candidates_into(r, &x, &y, &mut out)
            .unwrap();
        assert_eq!(out, expected, "{name}");
        assert_eq!(out.len(), grid.rectangle_count(r, &x, &y).unwrap());
        cases += 1;
    }
    assert_eq!(cases, 8);
}

#[test]
fn invalid_rectangle_does_not_change_reusable_buffer() {
    let mut grid = SpatialGrid::new(16.0, 16.0, 1, 4.0).unwrap();
    grid.rebuild(&[0.0], &[0.0]).unwrap();
    let mut out = vec![42];
    let r = Rectangle {
        x: f64::NAN,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };
    assert_eq!(
        grid.rectangle_candidates_into(r, &[0.0], &[0.0], &mut out),
        Err(GridError::Geometry)
    );
    assert_eq!(out, vec![42]);
    assert_eq!(
        grid.rectangle_candidates_into(r, &[], &[], &mut out),
        Err(GridError::Capacity)
    );
    assert_eq!(out, vec![42]);
}
