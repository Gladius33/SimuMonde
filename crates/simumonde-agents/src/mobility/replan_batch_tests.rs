use super::{Mobility, MobilityError, RoadChange};
use crate::road::{RoadClosureEdit, RoadError, RoadNetwork};
use crate::{LegacyPopulation, ROUTE_CAP};

fn edit(a: u8, b: u8, closed: bool) -> RoadClosureEdit {
    RoadClosureEdit {
        endpoints: (a, b),
        closed,
    }
}

fn world() -> Mobility {
    let mut population = LegacyPopulation::new(3, 1).unwrap();
    population.x.fill(0.0);
    population.y.copy_from_slice(&[690.0, 1030.0, 690.0]);
    let mut road = RoadNetwork::default();
    road.set_closed(0, 1, true).unwrap();
    let mut mobility = Mobility::new(population, road, &[]).unwrap();
    mobility.set_goal(0, [700.0, 690.0]).unwrap();
    mobility.set_goal(1, [700.0, 1030.0]).unwrap();
    mobility.set_goal(2, [0.0, 690.0]).unwrap();
    mobility
}

fn route(mobility: &Mobility, slot: usize) -> Option<&[u8]> {
    let population = mobility.population();
    let count = population.route_count()[slot];
    (count != 255).then(|| {
        let offset = slot * ROUTE_CAP;
        &population.route_nodes()[offset..offset + usize::from(count)]
    })
}

#[test]
fn mixed_road_batch_retries_unreachable_routes_against_the_final_graph() {
    let mut mobility = world();
    assert_eq!(route(&mobility, 0), None);
    assert_eq!(route(&mobility, 1), Some([5, 6].as_slice()));
    assert_eq!(
        mobility.edit_road_closures(&[edit(1, 0, false), edit(5, 6, true)]),
        Ok(RoadChange {
            changed: true,
            replanned: 2
        })
    );
    assert_eq!(route(&mobility, 0), Some([0, 1].as_slice()));
    assert_eq!(route(&mobility, 1), None);
    assert_eq!(route(&mobility, 2), Some([0].as_slice()));

    // Opening an already-open edge in the next batch must not retry the
    // unreachable agent; only a genuine reopening does.
    assert_eq!(
        mobility.edit_road_closures(&[edit(0, 1, false), edit(1, 2, true)]),
        Ok(RoadChange {
            changed: true,
            replanned: 0
        })
    );
    assert_eq!(route(&mobility, 1), None);
    assert_eq!(
        mobility.edit_road_closures(&[edit(6, 5, false)]),
        Ok(RoadChange {
            changed: true,
            replanned: 1
        })
    );
    assert_eq!(route(&mobility, 1), Some([5, 6].as_slice()));
}

#[test]
fn late_invalid_or_duplicate_edit_does_not_apply_reopening_or_replan_routes() {
    let mut mobility = world();
    let counts = mobility.population().route_count().to_vec();
    let cursors = mobility.population().route_cursor().to_vec();
    let nodes = mobility.population().route_nodes().to_vec();
    assert_eq!(
        mobility.edit_road_closures(&[edit(0, 1, false), edit(0, 255, true)]),
        Err(MobilityError::Road(RoadError::Edge))
    );
    assert_eq!(
        mobility.edit_road_closures(&[edit(0, 1, false), edit(1, 0, true)]),
        Err(MobilityError::Road(RoadError::DuplicateEdge))
    );
    assert_eq!(mobility.population().route_count(), counts);
    assert_eq!(mobility.population().route_cursor(), cursors);
    assert_eq!(mobility.population().route_nodes(), nodes);
    assert_eq!(
        mobility.set_road_closed(0, 1, false),
        Ok(RoadChange {
            changed: true,
            replanned: 1
        })
    );
    assert_eq!(route(&mobility, 0), Some([0, 1].as_slice()));
}

#[test]
fn rejecting_an_invalid_route_keeps_other_staged_replans_and_roads_unpublished() {
    use crate::movement::MovementError;
    let mut mobility = world();
    // Agent zero's previously unreachable route can now be staged first.
    // The following agent makes the later closure-based validation fail.
    mobility.population.route_count[1] = (ROUTE_CAP + 1) as u8;
    let saved = mobility.road.closure_checkpoint();
    assert_eq!(
        mobility.edit_road_closures(&[edit(0, 1, false), edit(5, 6, true)]),
        Err(MobilityError::Movement(MovementError::Route))
    );
    assert_eq!(mobility.road.closure_checkpoint(), saved);
    assert_eq!(route(&mobility, 0), None);
}
