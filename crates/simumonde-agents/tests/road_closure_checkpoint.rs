#![cfg(feature = "navigation")]

use simumonde_agents::road::{ROAD_CLOSURE_VERSION, RoadClosureCheckpoint, RoadError, RoadNetwork};

fn checkpoint(closed_edges: &[(u8, u8)]) -> RoadClosureCheckpoint {
    RoadClosureCheckpoint {
        version: ROAD_CLOSURE_VERSION,
        closed_edges: closed_edges.to_vec(),
    }
}

#[test]
fn restores_canonical_closures_and_invalidates_warm_detours_on_reopen() {
    let mut before = RoadNetwork::default();
    assert!(before.set_closed(13, 8, true).unwrap());
    assert!(before.set_closed(2, 1, true).unwrap());
    let saved = before.closure_checkpoint();
    assert_eq!(saved, checkpoint(&[(1, 2), (8, 13)]));

    let mut restored = RoadNetwork::default();
    assert_eq!(restored.path(1, 2).unwrap(), [1, 2]);
    assert_eq!(
        restored.restore_closures(&checkpoint(&[(13, 8), (2, 1)])),
        Ok(true)
    );
    assert_eq!(restored.closure_checkpoint(), saved);
    assert_eq!(restored.path(1, 2).unwrap(), [1, 6, 7, 2]);
    assert_eq!(restored.path(13, 8).unwrap(), []);
    assert_eq!(restored.restore_closures(&saved), Ok(false));

    assert_eq!(restored.restore_closures(&checkpoint(&[])), Ok(true));
    assert!(!restored.any_closed());
    assert_eq!(restored.path(1, 2).unwrap(), [1, 2]);
    assert_eq!(restored.path(13, 8).unwrap(), [13, 8]);
}

#[test]
fn invalid_closures_leave_the_previous_graph_and_routes_intact() {
    let mut roads = RoadNetwork::default();
    roads.set_closed(1, 2, true).unwrap();
    let before = roads.closure_checkpoint();
    let detour = roads.path(1, 2).unwrap();
    let invalid = [
        (checkpoint(&[(8, 13), (13, 8)]), RoadError::DuplicateEdge),
        (checkpoint(&[(8, 13), (8, 13)]), RoadError::DuplicateEdge),
        (checkpoint(&[(8, 13), (255, 0)]), RoadError::Edge),
        (checkpoint(&[(8, 13), (1, 3)]), RoadError::Edge),
        (checkpoint(&[(8, 13), (1, 1)]), RoadError::Edge),
        (
            RoadClosureCheckpoint {
                version: ROAD_CLOSURE_VERSION + 1,
                closed_edges: vec![(8, 13)],
            },
            RoadError::ClosureVersion,
        ),
    ];
    for (saved, expected) in invalid {
        assert_eq!(roads.restore_closures(&saved), Err(expected));
        assert_eq!(roads.closure_checkpoint(), before);
        assert_eq!(roads.path(1, 2).unwrap(), detour);
        assert_eq!(roads.path(13, 8).unwrap(), [13, 8]);
    }
}
