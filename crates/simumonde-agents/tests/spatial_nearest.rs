#![cfg(feature = "navigation")]

use simumonde_agents::spatial::{GridError, SpatialGrid};

#[test]
fn circular_radius_includes_edge_but_not_rectangle_corners_and_breaks_ties_by_slot() {
    let x = [8.0, 0.0, 9.0, 20.0];
    let y = [5.0, 5.0, 9.0, 20.0];
    let mut grid = SpatialGrid::new(30.0, 30.0, x.len(), 5.0).unwrap();
    grid.rebuild(&x, &y).unwrap();
    let mut scratch = vec![99];
    assert_eq!(
        grid.nearest_within([4.0, 5.0], 4.0, &x, &y, &mut scratch),
        Ok(Some(0))
    );
    // Neither tied point is inside this smaller disc.
    assert_eq!(
        grid.nearest_within([4.0, 5.0], 3.99, &x, &y, &mut scratch),
        Ok(None)
    );
    // Slot 2 lies in the lower-right corner of the AABB, but outside its disc.
    assert_eq!(
        grid.nearest_within([12.0, 12.0], 3.1, &x, &y, &mut scratch),
        Ok(None)
    );
    assert!(scratch.contains(&2));
    assert_eq!(
        grid.nearest_within([9.0, 9.0], 0.0, &x, &y, &mut scratch),
        Ok(Some(2))
    );
    assert_eq!(
        grid.nearest_within([9.0, 9.1], 0.0, &x, &y, &mut scratch),
        Ok(None)
    );
    assert_eq!(
        grid.nearest_within([0.0, 0.0], 1.0, &x, &y, &mut scratch),
        Ok(None)
    );
}

#[test]
fn agrees_with_brute_force_for_grid_boundaries_off_map_and_large_queries() {
    let x: Vec<_> = (0..100).map(|i| ((i * 13) % 29) as f32 - 9.0).collect();
    let y: Vec<_> = (0..100).map(|i| ((i * 19) % 31) as f32 - 11.0).collect();
    let mut grid = SpatialGrid::new(16.0, 16.0, x.len(), 4.0).unwrap();
    grid.rebuild(&x, &y).unwrap();
    let mut scratch = Vec::new();
    for center in [
        [-8.0, -9.0],
        [0.0, 0.0],
        [8.0, 12.0],
        [17.0, 18.0],
        [f64::MAX / 2.0, 0.0],
    ] {
        for radius in [0.0, 1.0, 4.0, 5.0, 13.0, 1e-200, f64::MAX] {
            let expected = x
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
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
                .map(|(slot, _)| slot);
            assert_eq!(
                grid.nearest_within(center, radius, &x, &y, &mut scratch),
                Ok(expected)
            );
        }
    }
}

#[test]
fn rejects_bad_inputs_without_touching_scratch_or_metrics() {
    let grid = SpatialGrid::new(10.0, 10.0, 0, 2.0).unwrap();
    let mut scratch = vec![19];
    let metrics = grid.metrics();
    for (center, radius) in [
        ([0.0, 0.0], -1.0),
        ([0.0, 0.0], f64::INFINITY),
        ([f64::NAN, 1.0], 1.0),
    ] {
        assert_eq!(
            grid.nearest_within(center, radius, &[], &[], &mut scratch),
            Err(GridError::Geometry)
        );
        assert_eq!(scratch, [19]);
    }
    assert_eq!(
        grid.nearest_within([0.0; 2], 1.0, &[0.0], &[], &mut scratch),
        Err(GridError::Capacity)
    );
    assert_eq!(scratch, [19]);
    assert_eq!(grid.metrics(), metrics);
    assert_eq!(
        grid.nearest_within([0.0; 2], 2.0, &[], &[], &mut scratch),
        Ok(None)
    );
    assert!(scratch.is_empty());
}
