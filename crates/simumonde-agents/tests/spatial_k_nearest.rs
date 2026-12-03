#![cfg(feature = "navigation")]

use simumonde_agents::spatial::{GridError, SpatialGrid};

#[test]
fn k_nearest_matches_brute_force_with_ties_and_closed_boundaries() {
    let x = [-5.0, 0.0, 5.0, 0.0, 0.0, 4.0, -4.0, 2.0, 0.0];
    let y = [0.0, -5.0, 0.0, 5.0, 0.0, 4.0, -4.0, 0.0, 0.0];
    let mut grid = SpatialGrid::new(10.0, 10.0, x.len(), 3.0).unwrap();
    grid.rebuild(&x, &y).unwrap();
    let mut output = Vec::with_capacity(x.len());
    let original_capacity = output.capacity();
    for center in [[0.0, 0.0], [1.0, -1.0], [21.0, 19.0], [f64::MAX / 2.0, 0.0]] {
        for radius in [0.0, 4.999, 5.0, 1e-200, f64::MAX] {
            for k in [0, 1, 2, 4, 8, usize::MAX] {
                let mut expected: Vec<_> = x
                    .iter()
                    .zip(&y)
                    .enumerate()
                    .map(|(slot, (&x, &y))| {
                        (
                            slot,
                            (f64::from(x) - center[0]).hypot(f64::from(y) - center[1]),
                        )
                    })
                    .filter(|&(_, distance)| distance <= radius)
                    .collect();
                expected.sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
                let expected: Vec<_> = expected.into_iter().take(k).map(|(slot, _)| slot).collect();
                grid.k_nearest_within(center, radius, &x, &y, k, &mut output)
                    .unwrap();
                assert_eq!(output, expected);
                assert_eq!(output.capacity(), original_capacity);
            }
        }
    }
    grid.k_nearest_within([0.0, 0.0], 5.0, &x, &y, 4, &mut output)
        .unwrap();
    assert_eq!(output, [4, 8, 7, 0]);
}

#[test]
fn invalid_queries_keep_output_and_zero_k_reuses_allocation() {
    let grid = SpatialGrid::new(10.0, 10.0, 0, 3.0).unwrap();
    let mut output = vec![5, 6];
    let capacity = output.capacity();
    let before = grid.metrics();
    assert_eq!(
        grid.k_nearest_within([0.0; 2], -1.0, &[], &[], 0, &mut output),
        Err(GridError::Geometry)
    );
    assert_eq!(
        grid.k_nearest_within([0.0; 2], 1.0, &[0.0], &[], 0, &mut output),
        Err(GridError::Capacity)
    );
    assert_eq!(
        grid.k_nearest_within([0.0; 2], 1.0, &[0.0], &[0.0], 5, &mut output),
        Err(GridError::Capacity)
    );
    assert_eq!(output, [5, 6]);
    assert_eq!(
        grid.k_nearest_within([0.0; 2], 1.0, &[], &[], 0, &mut output),
        Ok(())
    );
    assert!(output.is_empty());
    assert_eq!(output.capacity(), capacity);
    assert_eq!(grid.metrics(), before);
}
