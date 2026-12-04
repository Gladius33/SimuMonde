//! Neutral, read-only travel observations; the caller decides which travelers
//! qualify. No need, employment, service, economy or renderer rules are read.

use crate::{
    ROUTE_CAP,
    mobility::{NAVIGATION_CHECKPOINT_VERSION, NavigationCheckpoint},
    navigation_session::MAX_POPULATION,
};
use std::collections::{BTreeMap, BTreeSet};

/// Stable public geometry cutoff for an observed terminal leg (map units).
pub const ARRIVAL_RADIUS: f64 = 18.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TravelObservationError {
    InvalidSnapshot,
    InvalidSelection,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TravelRow {
    pub id: u32,
    pub position: [f32; 2],
    pub goal: [f32; 2],
    pub cursor: u8,
    pub last_update: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TravelFrame {
    time: f64,
    rows: Vec<TravelRow>,
}

impl TravelFrame {
    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn rows(&self) -> &[TravelRow] {
        &self.rows
    }

    /// Keep reachable, unfinished travelers from an explicit set of stable
    /// IDs. The caller supplies eligibility; the native last-step motion
    /// boolean is not a stand-in for the historical activity state.
    pub fn project(
        cut: &NavigationCheckpoint,
        selected: &[u32],
    ) -> Result<Self, TravelObservationError> {
        use TravelObservationError::{InvalidSelection, InvalidSnapshot};
        if cut.version != NAVIGATION_CHECKPOINT_VERSION
            || !cut.time.is_finite()
            || cut.time < 0.0
            || !(1..=usize::from(MAX_POPULATION)).contains(&cut.agents.len())
        {
            return Err(InvalidSnapshot);
        }
        if selected.len() > cut.agents.len() {
            return Err(InvalidSelection);
        }
        let wanted = selected.iter().copied().collect::<BTreeSet<_>>();
        if wanted.len() != selected.len() || wanted.contains(&0) {
            return Err(InvalidSelection);
        }
        let mut by_id = BTreeMap::new();
        for row in &cut.agents {
            if row.id == 0
                || row
                    .position
                    .into_iter()
                    .chain(row.goal)
                    .any(|x| !x.is_finite())
                || !(0.0..=cut.time).contains(&row.last_update)
                || (row.route_count == u8::MAX && row.route_cursor != 0)
                || (row.route_count != u8::MAX
                    && (usize::from(row.route_count) > ROUTE_CAP
                        || row.route_cursor > row.route_count))
                || by_id.insert(row.id, row).is_some()
            {
                return Err(InvalidSnapshot);
            }
        }
        let mut rows = Vec::with_capacity(wanted.len());
        for id in wanted {
            let row = by_id.get(&id).ok_or(InvalidSelection)?;
            if row.route_count == u8::MAX {
                continue;
            }
            let dx = f64::from(row.position[0]) - f64::from(row.goal[0]);
            let dy = f64::from(row.position[1]) - f64::from(row.goal[1]);
            if row.route_cursor == row.route_count
                && dx * dx + dy * dy <= ARRIVAL_RADIUS * ARRIVAL_RADIUS
            {
                continue;
            }
            rows.push(TravelRow {
                id,
                position: row.position,
                goal: row.goal,
                cursor: row.route_cursor,
                last_update: row.last_update,
            });
        }
        Ok(Self {
            time: cut.time,
            rows,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        mobility::NavigationRow, occupancy::AdmissionCheckpoint, road::RoadClosureCheckpoint,
    };

    pub(super) fn sample(
        id: u32,
        position: f32,
        goal: f32,
        count: u8,
        cursor: u8,
    ) -> NavigationRow {
        NavigationRow {
            id,
            position: [position, 0.0],
            goal: [goal, 0.0],
            route_count: count,
            route_cursor: cursor,
            route_nodes: [0; ROUTE_CAP],
            last_update: 0.0,
            moving: false,
        }
    }

    pub(super) fn cut(time: f64, agents: Vec<NavigationRow>) -> NavigationCheckpoint {
        NavigationCheckpoint {
            version: NAVIGATION_CHECKPOINT_VERSION,
            time,
            tick: 0,
            paused: false,
            observer: [0.0; 2],
            configured_places: vec![],
            infrastructure: (
                RoadClosureCheckpoint {
                    version: crate::road::ROAD_CLOSURE_VERSION,
                    closed_edges: vec![],
                },
                AdmissionCheckpoint::default(),
            ),
            agents,
        }
    }

    #[test]
    fn travel_projection_excludes_unreachable_and_arrived_but_keeps_live_waypoints() {
        let c = cut(
            0.0,
            vec![
                sample(9, 0.0, 0.0, 1, 0),
                sample(4, 0.0, 0.0, 255, 0),
                sample(5, 0.0, 18.0, 0, 0),
                sample(2, 0.0, 18.01, 0, 0),
                sample(1, 0.0, 150.0, 1, 0),
            ],
        );
        let out = TravelFrame::project(&c, &[9, 5, 4, 2]).unwrap();
        assert_eq!(out.rows().iter().map(|r| r.id).collect::<Vec<_>>(), [2, 9]);
        assert_eq!(out.time(), 0.0);
    }

    #[test]
    fn travel_projection_rejects_repeated_missing_ids_and_nonfinite_rows() {
        use TravelObservationError::{InvalidSelection, InvalidSnapshot};
        let mut c = cut(
            1.0,
            vec![sample(1, 0.0, 90.0, 0, 0), sample(2, 0.0, 100.0, 0, 0)],
        );
        assert_eq!(TravelFrame::project(&c, &[1, 1]), Err(InvalidSelection));
        assert_eq!(TravelFrame::project(&c, &[3]), Err(InvalidSelection));
        c.agents[1].last_update = f64::NAN;
        assert_eq!(TravelFrame::project(&c, &[1]), Err(InvalidSnapshot));
        c.agents[1].last_update = 0.0;
        c.agents[1].id = 1;
        assert_eq!(TravelFrame::project(&c, &[]), Err(InvalidSnapshot));
    }
}
