#![cfg(feature = "navigation")]

use simumonde_agents::road::{RoadClosureEdit, RoadError, RoadNetwork};

fn edit(a: u8, b: u8, closed: bool) -> RoadClosureEdit {
    RoadClosureEdit {
        endpoints: (a, b),
        closed,
    }
}

#[test]
fn road_work_batch_reopens_detours_and_changes_only_named_roads() {
    let mut roads = RoadNetwork::default();
    roads.set_closed(8, 13, true).unwrap();
    assert_eq!(roads.path(1, 2).unwrap(), [1, 2]);
    assert_eq!(roads.path(3, 4).unwrap(), [3, 4]);
    assert_eq!(
        roads.edit_closures(&[edit(2, 1, true), edit(3, 4, true)]),
        Ok(true)
    );
    assert_eq!(roads.path(1, 2).unwrap(), [1, 6, 7, 2]);
    assert!(roads.path(3, 4).unwrap().is_empty());
    assert_eq!(
        roads.edit_closures(&[edit(1, 2, false), edit(4, 3, false)]),
        Ok(true)
    );
    assert_eq!(roads.path(1, 2).unwrap(), [1, 2]);
    assert_eq!(roads.path(3, 4).unwrap(), [3, 4]);
    assert_eq!(roads.closure_checkpoint().closed_edges, [(8, 13)]);
    assert_eq!(roads.edit_closures(&[]), Ok(false));
}

#[test]
fn late_invalid_or_reversed_duplicate_edits_do_not_apply_earlier_changes() {
    let mut roads = RoadNetwork::default();
    roads.set_closed(1, 2, true).unwrap();
    let before = roads.closure_checkpoint();
    let detour = roads.path(1, 2).unwrap();
    let reopen = edit(2, 1, false);
    assert_eq!(
        roads.edit_closures(&[reopen, edit(9, 255, true)]),
        Err(RoadError::Edge)
    );
    assert_eq!(
        roads.edit_closures(&[reopen, edit(1, 2, true)]),
        Err(RoadError::DuplicateEdge)
    );
    assert_eq!(
        roads.edit_closures(&[reopen, edit(1, 2, false)]),
        Err(RoadError::DuplicateEdge)
    );
    assert_eq!(roads.closure_checkpoint(), before);
    assert_eq!(roads.path(1, 2).unwrap(), detour);
}
