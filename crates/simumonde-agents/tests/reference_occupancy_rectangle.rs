#![cfg(feature = "navigation")]

use simumonde_agents::occupancy::Rectangle;
use simumonde_agents::spatial::{RectangleCandidates, SpatialGrid};

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rectangle {
    Rectangle {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn archived_161_exact_rectangle_count_and_order_after_move() {
    // Measured independently on the SHA-pinned archived occupancy.test.mjs case.
    let mut x = [-2., 0., 4., 8., 12., 16., 20., 99., 100., 102., 12., 8.];
    let mut y = [4., 0., 4., 8., 12., 16., 20., 99., 100., 102., 8., 12.];
    let mut grid = SpatialGrid::new(100., 100., x.len(), 4.).unwrap();
    grid.rebuild(&x, &y).unwrap();
    let cases: [(Rectangle, &[usize]); 6] = [
        (rect(0., 0., 100., 100.), &[1, 2, 3, 10, 11, 4, 5, 6, 7, 8]),
        (rect(4., 4., 8., 8.), &[2, 3, 10, 11, 4]),
        (rect(3., 3., 10., 10.), &[2, 3, 10, 11, 4]),
        (
            rect(-3., -3., 110., 110.),
            &[1, 0, 2, 3, 10, 11, 4, 5, 6, 7, 9, 8],
        ),
        (rect(99., 99., 3., 3.), &[7, 9, 8]),
        (rect(4., 4., 8., 8.), &[2, 0, 3, 10, 11, 4]),
    ];
    let mut dynamic = Vec::new();
    for (i, (r, expected)) in cases.into_iter().enumerate() {
        if i == 5 {
            grid.update(0, 8., 8.).unwrap();
            x[0] = 8.;
            y[0] = 8.;
        }
        let mut fixed = [usize::MAX; 12];
        assert_eq!(
            grid.rectangle_count(r, &x, &y).unwrap(),
            expected.len(),
            "case {i}"
        );
        grid.rectangle_candidates_into(r, &x, &y, &mut dynamic)
            .unwrap();
        assert_eq!(dynamic, expected, "case {i}");
        assert_eq!(
            grid.rectangle_candidates_slice(r, &x, &y, &mut fixed)
                .unwrap(),
            RectangleCandidates::Written {
                written: expected.len()
            },
            "case {i}"
        );
        assert_eq!(&fixed[..expected.len()], expected, "case {i}");
        assert!(
            fixed[expected.len()..]
                .iter()
                .all(|&slot| slot == usize::MAX)
        );
    }
}

#[test]
fn fixed_rectangle_candidates_refuse_capacity_and_bad_geometry_without_writes() {
    use simumonde_agents::spatial::GridError;

    let x = [2., 2., 8.];
    let y = [2., 2., 8.];
    let mut grid = SpatialGrid::new(10., 10., x.len(), 4.).unwrap();
    grid.rebuild(&x, &y).unwrap();
    let mut short = [73, 91];
    assert_eq!(
        grid.rectangle_candidates_slice(rect(0., 0., 10., 10.), &x, &y, &mut short),
        Ok(RectangleCandidates::NeedCapacity { required: 3 })
    );
    for r in [
        rect(0., 0., -1., 1.),
        rect(0., 0., 1., f64::NAN),
        rect(f64::MAX, 0., f64::MAX, 1.),
    ] {
        assert_eq!(
            grid.rectangle_candidates_slice(r, &x, &y, &mut short),
            Err(GridError::Geometry)
        );
    }
    assert_eq!(
        grid.rectangle_candidates_slice(rect(0., 0., 10., 10.), &x[..2], &y, &mut short),
        Err(GridError::Capacity)
    );
    assert_eq!(short, [73, 91]);
    assert_eq!(
        grid.rectangle_candidates_slice(rect(5., 5., 0., 0.), &x, &y, &mut short),
        Ok(RectangleCandidates::Written { written: 0 })
    );
    assert_eq!(short, [73, 91]);
    assert_eq!(
        grid.rectangle_candidates_slice(rect(2., 2., 0., 0.), &x, &y, &mut short),
        Ok(RectangleCandidates::Written { written: 2 })
    );
    assert_eq!(short, [1, 0]);
}

#[test]
fn archived_257_exact_rectangle_excludes_same_cell_and_tracks_move() {
    let (mut x, y) = ([10., 9., 20.], [10., 10., 20.]);
    let mut grid = SpatialGrid::new(100., 100., x.len(), 4.).unwrap();
    grid.rebuild(&x, &y).unwrap();
    let r = rect(10., 10., 10., 10.);
    assert_eq!(grid.key(10., 10.), grid.key(9., 10.));
    let mut out = [usize::MAX; 3];
    for expected in [&[0, 2][..], &[0, 1, 2][..]] {
        assert_eq!(
            grid.rectangle_candidates_slice(r, &x, &y, &mut out)
                .unwrap(),
            RectangleCandidates::Written {
                written: expected.len()
            }
        );
        let candidates = &mut out[..expected.len()];
        candidates.sort_unstable();
        assert_eq!(candidates, expected);
        if expected.len() == 2 {
            assert_eq!(out[2], usize::MAX);
            grid.update(1, 12., 10.).unwrap();
            x[1] = 12.;
        }
    }
}

#[test]
fn archived_287_exact_far_edges_clamp_to_historical_cell_keys() {
    let grid = SpatialGrid::new(20., 20., 2, 4.).unwrap();
    assert_eq!(grid.key(-1., -1.).unwrap(), 0);
    assert_eq!(grid.key(21., 21.).unwrap(), 35);
}

#[test]
fn archived_291_exact_density_after_both_cross_cell_moves() {
    use simumonde_agents::spatial::Density;
    let mut grid = SpatialGrid::new(20., 20., 3, 4.).unwrap();
    let density = |occupied, max, total| Density {
        occupied,
        max,
        total,
    };
    assert_eq!(grid.density(), density(0, 0, 0));
    grid.rebuild(&[1., 2., 9.], &[1., 2., 9.]).unwrap();
    assert_eq!(grid.density(), density(2, 2, 3));
    grid.update(1, 9., 9.).unwrap();
    assert_eq!(grid.density(), density(2, 2, 3));
    grid.update(0, 9., 9.).unwrap();
    assert_eq!(grid.density(), density(1, 3, 3));
}
