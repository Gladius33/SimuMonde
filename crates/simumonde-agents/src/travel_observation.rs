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

/// Limit an offline observation batch. No per-entity store grows beyond one frame.
pub const MAX_TRAVEL_FRAMES: usize = 4096;
const LONG_EPISODE_SECONDS: f64 = 300.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TravelTraceError {
    NonIncreasingTime,
    RegressedResidentUpdate,
    TooManyFrames,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TravelSummary {
    pub active: usize,
    pub unchanged_without_update: u64,
    pub unchanged_with_update: u64,
    pub longest_observed_seconds: f64,
    pub ended_episodes: u64,
    pub ended_episodes_at_least_300_seconds: u64,
}

#[derive(Clone, Copy)]
struct Episode {
    row: TravelRow,
    start: f64,
    last: f64,
}

#[derive(Default)]
pub struct TravelObserver {
    active: BTreeMap<u32, Episode>,
    last_time: Option<f64>,
    samples: usize,
    summary: TravelSummary,
}

impl TravelObserver {
    pub fn summary(&self) -> TravelSummary {
        self.summary
    }

    /// Observe external samples without inserting a simulation step. A row
    /// that disappears contributes only its last witnessed span, not the
    /// unseen time until the next sample. A resident present in consecutive
    /// observations cannot have an earlier last-update instant in the second.
    /// This is a consistency check, not a proof of shared lineage. Invalid
    /// times leave the complete tracker unmodified.
    pub fn observe(&mut self, frame: &TravelFrame) -> Result<TravelSummary, TravelTraceError> {
        if self.last_time.is_some_and(|time| frame.time <= time) {
            return Err(TravelTraceError::NonIncreasingTime);
        }
        if self.samples == MAX_TRAVEL_FRAMES {
            return Err(TravelTraceError::TooManyFrames);
        }
        if frame.rows.iter().any(|row| {
            self.active
                .get(&row.id)
                .is_some_and(|episode| row.last_update < episode.row.last_update)
        }) {
            return Err(TravelTraceError::RegressedResidentUpdate);
        }
        let mut previous = std::mem::take(&mut self.active);
        for &row in &frame.rows {
            let old = previous.remove(&row.id);
            let episode = match old {
                Some(episode)
                    if episode.row.position == row.position
                        && episode.row.goal == row.goal
                        && episode.row.cursor == row.cursor =>
                {
                    if row.last_update > episode.row.last_update {
                        self.summary.unchanged_with_update += 1;
                    } else {
                        self.summary.unchanged_without_update += 1;
                    }
                    self.summary.longest_observed_seconds = self
                        .summary
                        .longest_observed_seconds
                        .max(frame.time - episode.start);
                    Episode {
                        row,
                        start: episode.start,
                        last: frame.time,
                    }
                }
                old => {
                    if let Some(episode) = old {
                        self.close(episode);
                    }
                    Episode {
                        row,
                        start: frame.time,
                        last: frame.time,
                    }
                }
            };
            self.active.insert(row.id, episode);
        }
        for episode in previous.into_values() {
            self.close(episode);
        }
        self.samples += 1;
        self.last_time = Some(frame.time);
        self.summary.active = self.active.len();
        Ok(self.summary())
    }

    fn close(&mut self, episode: Episode) {
        self.summary.ended_episodes += 1;
        if episode.last - episode.start >= LONG_EPISODE_SECONDS {
            self.summary.ended_episodes_at_least_300_seconds += 1;
        }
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

    #[test]
    fn travel_observer_closes_progress_without_crediting_unseen_gaps() {
        let row = sample(1, 0.0, 100.0, 1, 0);
        let mut tracker = TravelObserver::default();
        for (t, position, select) in [
            (0.0, 0.0, true),
            (3600.0, 0.0, true),
            (7200.0, 10.0, true),
            (10800.0, 10.0, false),
        ] {
            let mut here = row;
            here.position[0] = position;
            let ids: &[u32] = if select { &[1] } else { &[] };
            tracker
                .observe(&TravelFrame::project(&cut(t, vec![here]), ids).unwrap())
                .unwrap();
        }
        assert_eq!(
            tracker.summary(),
            TravelSummary {
                active: 0,
                unchanged_without_update: 1,
                unchanged_with_update: 0,
                longest_observed_seconds: 3600.0,
                ended_episodes: 2,
                ended_episodes_at_least_300_seconds: 1,
            }
        );
        let mut fine = TravelObserver::default();
        fine.observe(&TravelFrame::project(&cut(0.0, vec![row]), &[1]).unwrap())
            .unwrap();
        fine.observe(&TravelFrame::project(&cut(300.0, vec![row]), &[1]).unwrap())
            .unwrap();
        fine.observe(&TravelFrame::project(&cut(600.0, vec![row]), &[]).unwrap())
            .unwrap();
        assert_eq!(fine.summary().longest_observed_seconds, 300.0);
        assert_eq!(fine.summary().ended_episodes_at_least_300_seconds, 1);
    }

    #[test]
    fn travel_observer_refuses_a_later_frame_with_a_rewound_resident_atomically() {
        let mut first = sample(1, 0.0, 100.0, 1, 0);
        let mut second = sample(2, 0.0, 110.0, 1, 0);
        first.last_update = 10.0;
        second.last_update = 10.0;
        let mut tracker = TravelObserver::default();
        let initial = TravelFrame::project(&cut(10.0, vec![first, second]), &[1, 2]).unwrap();
        let prior = tracker.observe(&initial).unwrap();

        // The first resident would progress, but the second row has rewound.
        // Neither receipt, episode, accepted timestamp nor sample budget can change.
        first.position[0] = 4.0;
        first.last_update = 20.0;
        second.last_update = 9.0;
        let bad = TravelFrame::project(&cut(20.0, vec![first, second]), &[1, 2]).unwrap();
        assert_eq!(
            tracker.observe(&bad),
            Err(TravelTraceError::RegressedResidentUpdate)
        );
        assert_eq!(tracker.summary(), prior);
        assert_eq!(tracker.last_time, Some(10.0));
        assert_eq!(tracker.samples, 1);
        assert_eq!(tracker.active[&1].row.position, [0.0, 0.0]);

        second.last_update = 20.0;
        let retry = TravelFrame::project(&cut(20.0, vec![first, second]), &[1, 2]).unwrap();
        let actual = tracker.observe(&retry).unwrap();
        let mut uninterrupted = TravelObserver::default();
        uninterrupted.observe(&initial).unwrap();
        assert_eq!(actual, uninterrupted.observe(&retry).unwrap());
        assert_eq!(
            (actual.ended_episodes, actual.unchanged_with_update),
            (1, 1)
        );

        // A disappeared resident does not create an unobserved lineage claim.
        let absent = TravelFrame::project(&cut(30.0, vec![first, second]), &[1]).unwrap();
        tracker.observe(&absent).unwrap();
        second.last_update = 0.0;
        let returned = TravelFrame::project(&cut(40.0, vec![first, second]), &[1, 2]).unwrap();
        assert_eq!(tracker.observe(&returned).unwrap().active, 2);
    }

    #[test]
    fn travel_observer_distinguishes_updates_and_rejects_repeated_time_atomically() {
        let mut row = sample(1, 0.0, 100.0, 1, 0);
        let mut tracker = TravelObserver::default();
        for time in [0.0, 240.0, 480.0] {
            if time == 480.0 {
                row.last_update = time;
            }
            let frame = TravelFrame::project(&cut(time, vec![row]), &[1]).unwrap();
            let witness = tracker.observe(&frame).unwrap();
            assert_eq!(
                tracker.observe(&frame),
                Err(TravelTraceError::NonIncreasingTime)
            );
            assert_eq!(tracker.summary(), witness);
        }
        let out = tracker.summary();
        assert_eq!(
            (out.unchanged_without_update, out.unchanged_with_update),
            (1, 1)
        );
        assert_eq!(out.longest_observed_seconds, 480.0);
    }
}
