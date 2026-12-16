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
