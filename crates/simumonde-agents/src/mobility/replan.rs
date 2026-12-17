//! Selective, staged route changes after road closures or reopening.

use super::{Mobility, MobilityError};
use crate::ROUTE_CAP;
use crate::movement::MovementError;
use crate::road::{ROAD_NODES, RoadClosureEdit, RoadNetwork};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoadChange {
    pub changed: bool,
    pub replanned: usize,
}

impl Mobility {
    /// Stage affected routes against the new topology before publishing any
    /// mutation. Reopening retries unreachable routes only; closing preserves
    /// unaffected journeys. Existing admission requests are not discarded.
    pub fn set_road_closed(
        &mut self,
        a: u8,
        b: u8,
        closed: bool,
    ) -> Result<RoadChange, MobilityError> {
        self.edit_road_closures(&[RoadClosureEdit {
            endpoints: (a, b),
            closed,
        }])
    }

    /// Apply a sparse batch of road edits and replan against the final graph.
    /// Newly closed edges affect only remaining, intersecting route segments
    /// and eligible direct routes; a real reopening retries unreachable
    /// journeys. Each route is staged at most once, and invalid edits or
    /// planning errors leave both the old graph and all old routes intact.
    pub fn edit_road_closures(
        &mut self,
        edits: &[RoadClosureEdit],
    ) -> Result<RoadChange, MobilityError> {
        let mut road = self.road.clone();
        let changed = road.edit_closures(edits).map_err(MobilityError::Road)?;
        if !changed {
            return Ok(RoadChange {
                changed: false,
                replanned: 0,
            });
        }
        let previous = self.road.closure_checkpoint();
        let mut new_closures = RoadNetwork::default();
        let mut closed_edges = Vec::new();
        let mut reopened = false;
        for &RoadClosureEdit {
            endpoints: (a, b),
            closed,
        } in edits
        {
            let edge = (a.min(b), a.max(b));
            let was_closed = previous.closed_edges.binary_search(&edge).is_ok();
            if closed && !was_closed {
                new_closures
                    .set_closed(a, b, true)
                    .map_err(MobilityError::Road)?;
                closed_edges.push(edge);
            }
            reopened |= !closed && was_closed;
        }
        closed_edges.sort_unstable();
        let p = &self.population;
        let mut staged = Vec::new();
        for slot in 0..p.count() {
            let count = p.route_count[slot];
            let cursor = usize::from(p.route_cursor[slot]);
            let from = [f64::from(p.x[slot]), f64::from(p.y[slot])];
            let goal = [f64::from(p.goal_x[slot]), f64::from(p.goal_y[slot])];
            let affected = if count == 255 {
                reopened
            } else if closed_edges.is_empty() {
                false
            } else {
                let count = usize::from(count);
                if count > ROUTE_CAP || cursor > count {
                    return Err(MobilityError::Movement(MovementError::Route));
                }
                if cursor >= count {
                    let dx = from[0] - goal[0];
                    let dy = from[1] - goal[1];
                    dx * dx + dy * dy > 4.0
                } else {
                    let offset = slot * ROUTE_CAP;
                    let nodes = &p.route_nodes[offset..offset + count];
                    if nodes.iter().any(|&n| usize::from(n) >= ROAD_NODES.len()) {
                        return Err(MobilityError::Movement(MovementError::Route));
                    }
                    let first = ROAD_NODES[usize::from(nodes[cursor])];
                    let last = ROAD_NODES[usize::from(nodes[count - 1])];
                    new_closures.blocked_leg(from, first)
                        || new_closures.blocked_leg(last, goal)
                        || (cursor.max(1)..count).any(|k| {
                            let (u, v) = (nodes[k - 1], nodes[k]);
                            closed_edges.binary_search(&(u.min(v), u.max(v))).is_ok()
                        })
                }
            };
            if affected {
                let route = road.plan(from, goal).map_err(MobilityError::Road)?;
                staged.push((slot, route));
            }
        }
        let replanned = staged.len();
        self.road = road;
        let p = &mut self.population;
        for (slot, route) in staged {
            p.route_count[slot] = route.count;
            p.route_cursor[slot] = 0;
            if route.count != 255 {
                let offset = slot * ROUTE_CAP;
                let len = usize::from(route.count);
                p.route_nodes[offset..offset + len].copy_from_slice(&route.nodes[..len]);
            }
        }
        Ok(RoadChange {
            changed: true,
            replanned,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LegacyPopulation;

    #[test]
    fn historical_road_changes_preserve_unaffected_routes() {
        let fixture = include_str!("../../../../fixtures/road-replan-v0.4.126.tsv");
        let mut cases = 0;
        for line in fixture.lines().skip(1) {
            let fields: Vec<_> = line.split('\t').collect();
            let name = fields[0];
            let v: Vec<u16> = fields[1..15].iter().map(|s| s.parse().unwrap()).collect();
            let mut road = RoadNetwork::default();
            if v[5] != 255 {
                road.set_closed(v[5] as u8, v[6] as u8, true).unwrap();
            }
            let mut p = LegacyPopulation::new(1, 1).unwrap();
            p.x[0] = f32::from(v[0]);
            p.y[0] = f32::from(v[1]);
            let mut world = Mobility::new(p, road, &[]).unwrap();
            world
                .set_goal(0, [f32::from(v[2]), f32::from(v[3])])
                .unwrap();
            world.population.route_cursor[0] = v[4] as u8;
            let effect = world
                .set_road_closed(v[7] as u8, v[8] as u8, v[9] != 0)
                .unwrap();
            assert_eq!(effect.changed, v[10] != 0, "{name}");
            assert_eq!(effect.replanned, usize::from(v[11]), "{name}");
            let p = world.population();
            assert_eq!(p.route_count[0], v[12] as u8, "{name}");
            assert_eq!(p.route_cursor[0], v[13] as u8, "{name}");
            assert_eq!(
                [p.goal_x[0], p.goal_y[0]],
                [f32::from(v[2]), f32::from(v[3])]
            );
            if fields[15] != "-" {
                let expected: Vec<u8> = fields[15].split(',').map(|s| s.parse().unwrap()).collect();
                assert_eq!(
                    &p.route_nodes[..expected.len()],
                    expected.as_slice(),
                    "{name}"
                );
            }
            cases += 1;
        }
        assert_eq!(cases, 8);
    }

    #[test]
    fn archived_235_only_the_affected_journey_is_replanned() {
        let mut p = LegacyPopulation::new(2, 1).unwrap();
        p.x.copy_from_slice(&[700.0, 1600.0]);
        p.y.fill(690.0);
        let mut world = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        world.set_goal(0, [1600.0, 690.0]).unwrap();
        world.set_goal(1, [2400.0, 690.0]).unwrap();
        let unaffected = world.population().route_nodes[ROUTE_CAP..2 * ROUTE_CAP].to_vec();
        let close = world.set_road_closed(1, 2, true).unwrap();
        assert_eq!(close.replanned, 1);
        assert!(close.changed);
        assert_eq!(
            world.population().route_nodes[ROUTE_CAP..2 * ROUTE_CAP],
            unaffected
        );
        let open = world.set_road_closed(1, 2, false).unwrap();
        assert!(open.changed);
        assert_eq!(close.replanned + open.replanned, 1);
    }

    #[test]
    fn archived_237_closing_the_direct_segment_invalidates_the_journey() {
        let mut p = LegacyPopulation::new(1, 1).unwrap();
        p.x[0] = 700.0;
        p.y[0] = 690.0;
        let mut world = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        world.set_goal(0, [900.0, 690.0]).unwrap();
        assert_eq!(world.population().route_count[0], 0);
        assert_eq!(world.set_road_closed(1, 2, true).unwrap().replanned, 1);
        assert_eq!(world.population().route_count[0], 255);
    }

    #[test]
    fn invalid_edge_or_route_leaves_network_and_routes_unchanged() {
        let mut p = LegacyPopulation::new(2, 1).unwrap();
        p.x.fill(0.0);
        p.y.fill(690.0);
        let mut world = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        world.set_goal(0, [700.0, 690.0]).unwrap();
        world.set_goal(1, [700.0, 690.0]).unwrap();
        world.population.route_count[1] = 13;
        assert!(world.set_road_closed(0, 9, true).is_err());
        assert!(world.set_road_closed(0, 1, true).is_err());
        assert!(!world.road.any_closed());
        assert_eq!(world.population.route_count, vec![2, 13]);
        assert_eq!(world.population.route_cursor, vec![0, 0]);
    }
}

#[cfg(test)]
#[path = "replan_batch_tests.rs"]
mod batch_tests;

#[cfg(test)]
mod archived_evacuation {
    use crate::LegacyPopulation;
    use crate::mobility::{Mobility, MobilityFrame};
    use crate::road::RoadNetwork;

    #[test]
    fn archived_240_evacuates_the_closed_segment_then_turns_north() {
        let mut rows = include_str!("../../../../fixtures/road-evacuation-v0.4.126.tsv")
            .lines()
            .skip(1);
        let mut p = LegacyPopulation::new(1, 1).unwrap();
        p.x[0] = 850.0;
        p.y[0] = 690.0;
        let mut world = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        world.set_goal(0, [1600.0, 690.0]).unwrap();
        assert_eq!(world.set_road_closed(1, 2, true).unwrap().replanned, 1);

        let assert_row = |w: &Mobility, at: f64, row: &str| {
            let f = row.split('\t').collect::<Vec<_>>();
            assert_eq!(f.len(), 5);
            let p = w.population();
            assert_eq!(at, f[0].parse::<f64>().unwrap());
            assert_eq!(p.x[0].to_bits(), f[1].parse::<f32>().unwrap().to_bits());
            assert_eq!(p.y[0].to_bits(), f[2].parse::<f32>().unwrap().to_bits());
            assert_eq!(p.route_cursor[0], f[3].parse::<u8>().unwrap());
            let nodes = f[4]
                .split(',')
                .map(|s| s.parse::<u8>().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(&p.route_nodes[..usize::from(p.route_count[0])], nodes);
        };

        let mut cursor_time = world.population().last_update[0];
        assert_row(&world, cursor_time, rows.next().unwrap());
        for (tick, now) in [(1, 28_900.0), (2, 28_901.0)] {
            let p = world.population();
            // The archival test calls _agentStep directly, before World.step
            // has initialized the spatial grid and enabled physical caps.
            let frame = MobilityFrame {
                now,
                elapsed: now - cursor_time,
                tick,
                lod_stride: 1,
                physical: false,
                was_moving: tick != 1,
                previous_final_leg: p.route_cursor[0] >= p.route_count[0],
                radius: 0.6,
                cell_limit: 32,
            };
            assert!(world.advance(0, frame).unwrap().outcome.moving);
            // Mobility::advance consumes the passed time but does not own it.
            assert_eq!(world.population().last_update[0], 28_800.0);
            cursor_time = now;
            assert_row(&world, cursor_time, rows.next().unwrap());
        }
        assert!(rows.next().is_none());
    }
}
