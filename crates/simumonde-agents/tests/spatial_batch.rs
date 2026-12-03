#![cfg(feature = "navigation")]

use simumonde_agents::occupancy::Rectangle;
use simumonde_agents::spatial::{GridError, SpatialGrid, SpatialUpdate};

const X: [f32; 5] = [1.0, 2.0, 3.0, 21.0, 22.0];
const Y: [f32; 5] = [1.0; 5];
const AREA: Rectangle = Rectangle {
    x: -15.0,
    y: -15.0,
    width: 120.0,
    height: 120.0,
};

fn index() -> SpatialGrid {
    let mut grid = SpatialGrid::new(100.0, 100.0, 8, 10.0).unwrap();
    grid.rebuild(&X, &Y).unwrap();
    grid
}

fn update(slot: usize, x: f64, y: f64) -> SpatialUpdate {
    SpatialUpdate { slot, x, y }
}

fn candidates(grid: &SpatialGrid, x: &[f32]) -> Vec<usize> {
    let mut out = Vec::new();
    grid.rectangle_candidates_into(AREA, x, &Y, &mut out)
        .unwrap();
    out
}

#[test]
fn sparse_batch_preserves_sequential_cell_and_candidate_order() {
    let mut batch = index();
    let mut sequential = index();
    let changes = [
        update(0, 23.0, 1.0),
        update(1, 24.0, 1.0),
        update(3, -2.0, 1.0),
        update(2, 4.0, 1.0), // Same cell: membership and ordering are unchanged.
    ];
    batch.update_batch(&changes).unwrap();
    let mut after = X;
    for change in changes {
        sequential.update(change.slot, change.x, change.y).unwrap();
        after[change.slot] = change.x as f32;
    }
    assert_eq!(batch.density(), sequential.density());
    assert_eq!(batch.metrics(), sequential.metrics());
    let expected = [3, 2, 1, 0, 4];
    assert_eq!(candidates(&batch, &after), expected);
    assert_eq!(candidates(&sequential, &after), expected);
    assert_eq!(batch.rectangle_count(AREA, &after, &Y), Ok(X.len()));
    // A later move removes an intrusive-list middle node successfully.
    batch.update(0, 6.0, 1.0).unwrap();
    after[0] = 6.0;
    assert_eq!(candidates(&batch, &after), [0, 3, 2, 1, 4]);
}

#[test]
fn rejected_sparse_batches_preserve_membership_order_counts_and_metrics() {
    let mut grid = index();
    assert_eq!(grid.admit(0, 21.0, 1.0, 2), Ok(false));
    let before_metrics = grid.metrics();
    let before_density = grid.density();
    let before_candidates = candidates(&grid, &X);
    let would_move = update(0, 23.0, 1.0);

    for (bad_update, expected) in [
        (update(5, 5.0, 1.0), GridError::Slot), // Allocated but inactive slot.
        (update(0, 6.0, 1.0), GridError::DuplicateSlot),
        (update(1, f64::NAN, 1.0), GridError::Geometry),
        (update(2, 1.0, f64::INFINITY), GridError::Geometry),
    ] {
        assert_eq!(grid.update_batch(&[would_move, bad_update]), Err(expected));
        assert_eq!(grid.density(), before_density);
        assert_eq!(candidates(&grid, &X), before_candidates);
        assert_eq!(grid.metrics(), before_metrics);
    }
    assert_eq!(grid.update_batch(&[]), Ok(()));
    assert_eq!(grid.metrics(), before_metrics);
}
