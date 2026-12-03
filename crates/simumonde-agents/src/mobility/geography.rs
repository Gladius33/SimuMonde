//! Observed v0.4.126 geography for navigation without service/economy features.

use super::{Mobility, MobilityWorld, ScheduleError};
use crate::{
    occupancy::Rectangle,
    road::{RoadError, RoadNetwork, RoadRoute},
};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoricalLayout {
    Base,
    EastMarket,
}

#[derive(Debug, Clone, Copy)]
pub struct HistoricalPlace {
    pub id: &'static str,
    pub rectangle: Rectangle,
    /// `None` means this is an open destination, not an admission building.
    pub default_capacity: Option<u32>,
}

const fn place(
    id: &'static str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    default_capacity: Option<u32>,
) -> HistoricalPlace {
    HistoricalPlace {
        id,
        rectangle: Rectangle {
            x,
            y,
            width,
            height,
        },
        default_capacity,
    }
}

const PLACES: [HistoricalPlace; 7] = [
    place("farm", 420.0, 340.0, 200.0, 130.0, Some(2166)),
    place("clinic", 1290.0, 770.0, 190.0, 130.0, Some(2470)),
    place("market", 830.0, 850.0, 190.0, 120.0, Some(5700)),
    place("homes", 1650.0, 280.0, 215.0, 150.0, Some(1612)),
    place("depot", 1790.0, 1180.0, 215.0, 125.0, Some(1791)),
    place("park", 950.0, 265.0, 205.0, 160.0, None),
    place("market-east", 1800.0, 780.0, 190.0, 120.0, Some(5700)),
];

/// Rejected dispatches never replace the resident's existing route or queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoricalDispatchError {
    Layout,
    Resident,
    Place,
    Closed,
    Unreachable,
    Planning(RoadError),
}

/// Maximum requests staged by one scheduled-world dispatch transaction.
pub const MAX_HISTORICAL_DISPATCH_REQUESTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoricalDispatchRequest<'a> {
    pub resident_id: u32,
    pub place_id: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoricalBatchDispatchError {
    Layout,
    TooManyRequests,
    DuplicateResident {
        index: usize,
    },
    Trip {
        index: usize,
        reason: HistoricalDispatchError,
    },
}

struct StagedTrip {
    slot: usize,
    goal: [f32; 2],
    route: RoadRoute,
}

impl HistoricalLayout {
    fn admission_places(self) -> impl Iterator<Item = (Rectangle, u32)> {
        self.places()
            .iter()
            .filter_map(|place| place.default_capacity.map(|cap| (place.rectangle, cap)))
    }

    /// Canonical historical catalogue order, including the park.
    pub fn places(self) -> &'static [HistoricalPlace] {
        match self {
            Self::Base => &PLACES[..6],
            Self::EastMarket => &PLACES,
        }
    }

    /// The stable native occupancy index, not the catalogue index (the
    /// park is filtered out). Returns None for an absent or open place.
    pub fn admission_index(self, id: &str) -> Option<usize> {
        self.places()
            .iter()
            .filter(|place| place.default_capacity.is_some())
            .position(|place| place.id == id)
    }

    /// Create a real historical-map navigation owner. This does not create
    /// markets/accounts, services or historical decision policy.
    pub fn create_world(self, count: usize, seed: u32) -> Result<MobilityWorld, ScheduleError> {
        let buildings: Vec<_> = self.admission_places().collect();
        MobilityWorld::new(count, seed, RoadNetwork::default(), &buildings)
    }

    /// Send a stable resident ID toward the center of the selected named place,
    /// against the current graph and destination's effective capacity. A
    /// closed building or disconnected route leaves the previous trip and
    /// admission requests unchanged. A full but open place remains a valid
    /// target and uses the real admission queue on arrival. No clock tick,
    /// goods transfer, accounting or new road topology is performed.
    pub fn dispatch_to_place(
        self,
        world: &mut MobilityWorld,
        resident_id: u32,
        place_id: &str,
    ) -> Result<RoadRoute, HistoricalDispatchError> {
        let m = &mut world.mobility;
        self.check_layout(m)?;
        let trip = self.stage_trip(m, resident_id, place_id)?;
        m.install_planned_goal(trip.slot, trip.goal, trip.route);
        Ok(trip.route)
    }

    /// Install a bounded set of distinct residents' trips at one clock
    /// boundary. Routes are staged against the same live topology and
    /// capacity policy, and returned in input order. Any failed request
    /// leaves every resident's old trip and admissions unchanged.
    pub fn dispatch_batch(
        self,
        world: &mut MobilityWorld,
        requests: &[HistoricalDispatchRequest<'_>],
    ) -> Result<Vec<RoadRoute>, HistoricalBatchDispatchError> {
        use HistoricalBatchDispatchError::{DuplicateResident, Layout, TooManyRequests, Trip};
        if requests.len() > MAX_HISTORICAL_DISPATCH_REQUESTS {
            return Err(TooManyRequests);
        }
        let m = &mut world.mobility;
        self.check_layout(m).map_err(|_| Layout)?;
        let mut staged = Vec::with_capacity(requests.len());
        let mut seen = BTreeSet::new();
        for (index, request) in requests.iter().enumerate() {
            if !seen.insert(request.resident_id) {
                return Err(DuplicateResident { index });
            }
            staged.push(
                self.stage_trip(m, request.resident_id, request.place_id)
                    .map_err(|reason| Trip { index, reason })?,
            );
        }
        let mut routes = Vec::with_capacity(staged.len());
        for trip in staged {
            m.install_planned_goal(trip.slot, trip.goal, trip.route);
            routes.push(trip.route);
        }
        Ok(routes)
    }

    fn check_layout(self, m: &Mobility) -> Result<(), HistoricalDispatchError> {
        if m.occupancy
            .configured_places()
            .map(place_key)
            .eq(self.admission_places().map(place_key))
        {
            Ok(())
        } else {
            Err(HistoricalDispatchError::Layout)
        }
    }

    fn stage_trip(
        self,
        m: &Mobility,
        resident_id: u32,
        place_id: &str,
    ) -> Result<StagedTrip, HistoricalDispatchError> {
        use HistoricalDispatchError::{Closed, Layout, Place, Planning, Resident, Unreachable};
        let place = self
            .places()
            .iter()
            .find(|place| place.id == place_id)
            .ok_or(Place)?;
        let p = m.population();
        let slot = p
            .agent_ids()
            .binary_search(&resident_id)
            .map_err(|_| Resident)?;
        if let Some(index) = self.admission_index(place_id)
            && m.occupancy.building_load(index).ok_or(Layout)?.capacity == 0
        {
            return Err(Closed);
        }
        let r = place.rectangle;
        let goal = [(r.x + r.width / 2.0) as f32, (r.y + r.height / 2.0) as f32];
        let from = [f64::from(p.x()[slot]), f64::from(p.y()[slot])];
        let route = m.road.plan(from, goal.map(f64::from)).map_err(Planning)?;
        if route.count == 255 {
            return Err(Unreachable);
        }
        Ok(StagedTrip { slot, goal, route })
    }
}

fn place_key((rect, capacity): (Rectangle, u32)) -> ([f64; 4], u32) {
    ([rect.x, rect.y, rect.width, rect.height], capacity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            for _ in 0..128 {
                let seq = NEXT.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "simumonde-historical-layout-{}-{seq}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => panic!("cannot reserve geography fixture directory: {error}"),
                }
            }
            panic!("exhausted geography fixture directory attempts");
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn archived_base_and_east_catalogues_bind_real_admission_slots() {
        let fixture = include_str!("../../../../fixtures/historical-place-geography-v0.4.126.tsv");
        let mut actual = Vec::new();
        for (label, layout) in [
            ("base", HistoricalLayout::Base),
            ("east", HistoricalLayout::EastMarket),
        ] {
            let world = layout.create_world(2, 1).unwrap();
            let occupancy = world.mobility().occupancy();
            let mut buildings = 0;
            for place in layout.places() {
                let r = place.rectangle;
                let capacity = place
                    .default_capacity
                    .map_or_else(|| "-".into(), |cap| cap.to_string());
                actual.push(format!(
                    "{label}\t{}\t{}\t{}\t{}\t{}\t{capacity}",
                    place.id, r.x, r.y, r.width, r.height
                ));
                if let Some(cap) = place.default_capacity {
                    assert_eq!(layout.admission_index(place.id), Some(buildings));
                    let (configured, limit) = occupancy.configured_places().nth(buildings).unwrap();
                    assert_eq!(limit, cap);
                    assert_eq!(
                        [
                            configured.x,
                            configured.y,
                            configured.width,
                            configured.height
                        ],
                        [r.x, r.y, r.width, r.height]
                    );
                    buildings += 1;
                } else {
                    assert_eq!(layout.admission_index(place.id), None);
                }
            }
            assert_eq!(occupancy.configured_places().len(), buildings);
        }
        assert_eq!(HistoricalLayout::Base.admission_index("market-east"), None);
        assert_eq!(
            HistoricalLayout::EastMarket.admission_index("unlisted"),
            None
        );
        assert_eq!(actual, fixture.lines().skip(1).collect::<Vec<_>>());
    }

    #[test]
    fn historical_dispatch_installs_detour_survives_isolation_and_resumes_real_motion() {
        let map = HistoricalLayout::EastMarket;
        let mut world = map.create_world(1, 1).unwrap();
        let mut setup = world.navigation_checkpoint();
        setup.observer = [700.0, 0.0];
        setup.agents[0].position = [700.0, 0.0];
        setup.agents[0].goal = [700.0, 0.0];
        setup.agents[0].route_count = 0;
        setup.agents[0].route_cursor = 0;
        world.restore_navigation_checkpoint(&setup).unwrap();
        let mut actual = Vec::new();
        let mut dispatch = |phase: &str, id: &str, world: &mut MobilityWorld| {
            let previous = world.navigation_state_bytes().unwrap();
            let (kind, nodes) = match map.dispatch_to_place(world, 1, id) {
                Ok(route) => (
                    "installed",
                    route.nodes[..usize::from(route.count)]
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(","),
                ),
                Err(failure) => {
                    assert_eq!(world.navigation_state_bytes().unwrap(), previous);
                    let kind = match failure {
                        HistoricalDispatchError::Closed => "closed",
                        HistoricalDispatchError::Unreachable => "unreachable",
                        other => panic!("unexpected failure: {other:?}"),
                    };
                    (kind, "-".to_owned())
                }
            };
            let p = world.mobility().population();
            actual.push(format!(
                "{phase}\t{id}\t{kind}\t{nodes}\t{}\t{}\t{}",
                p.goal_x()[0],
                p.goal_y()[0],
                p.route_count()[0]
            ));
        };

        // Misbound map, unknown residents and unknown places fail closed.
        let before = world.navigation_state_bytes().unwrap();
        assert_eq!(
            HistoricalLayout::Base.dispatch_to_place(&mut world, 1, "market"),
            Err(HistoricalDispatchError::Layout)
        );
        assert_eq!(
            map.dispatch_to_place(&mut world, 2, "market"),
            Err(HistoricalDispatchError::Resident)
        );
        assert_eq!(
            map.dispatch_to_place(&mut world, 1, "missing"),
            Err(HistoricalDispatchError::Place)
        );
        assert_eq!(world.navigation_state_bytes().unwrap(), before);

        dispatch("central", "market", &mut world);
        dispatch("east", "market-east", &mut world);
        world.set_road_closed(1, 2, true).unwrap();
        dispatch("east-detour", "market-east", &mut world);
        world.set_road_closed(1, 10, true).unwrap();
        dispatch("isolation", "market", &mut world);
        let east = map.admission_index("market-east").unwrap();
        world.set_building_limit(east, 0).unwrap();
        dispatch("closed-east", "market-east", &mut world);

        let temp = Scratch::new();
        let path = temp.0.join("dispatch.bin");
        world.save_navigation_file(&path).unwrap();
        let mut resumed = map.create_world(1, 99).unwrap();
        resumed.recover_navigation_file(&path).unwrap();
        dispatch("restored-isolation", "market", &mut resumed);
        for w in [&mut world, &mut resumed] {
            w.set_road_closed(1, 10, false).unwrap();
            w.reset_building_limit(east).unwrap();
        }
        dispatch("reopened-east", "market-east", &mut resumed);
        map.dispatch_to_place(&mut world, 1, "market-east").unwrap();
        assert_eq!(
            resumed.step(0.5, 8.0).unwrap(),
            world.step(0.5, 8.0).unwrap()
        );
        assert_eq!(
            resumed.navigation_state_bytes().unwrap(),
            world.navigation_state_bytes().unwrap()
        );
        let p = resumed.mobility().population();
        actual.push(format!(
            "motion\t{}\t{}\t{}\t{}\t{}",
            resumed.tick(),
            resumed.time(),
            p.x()[0],
            p.y()[0],
            p.route_cursor()[0]
        ));
        let expected = include_str!("../../../../fixtures/historical-place-dispatch-v0.4.126.tsv");
        assert_eq!(actual, expected.lines().skip(1).collect::<Vec<_>>());
    }

    #[test]
    fn simultaneous_regional_dispatch_matches_live_detours_and_checkpoint_continuation() {
        let map = HistoricalLayout::EastMarket;
        let mut world = map.create_world(2, 1).unwrap();
        let mut setup = world.navigation_checkpoint();
        setup.observer = [700.0, 860.0];
        for (row, y) in setup.agents.iter_mut().zip([1030.0, 690.0]) {
            row.position = [700.0, y];
            row.goal = row.position;
            row.route_count = 0;
            row.route_cursor = 0;
        }
        world.restore_navigation_checkpoint(&setup).unwrap();
        let central = HistoricalDispatchRequest {
            resident_id: 1,
            place_id: "market",
        };
        let east = HistoricalDispatchRequest {
            resident_id: 2,
            place_id: "market-east",
        };
        let mut actual = Vec::new();
        let mut capture = |phase: &str, w: &MobilityWorld| {
            let state = w.navigation_checkpoint();
            for row in state.agents {
                let route = if row.route_count == 0 {
                    "-".to_owned()
                } else {
                    row.route_nodes[..usize::from(row.route_count)]
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(",")
                };
                actual.push(format!(
                    "{phase}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{route}",
                    row.id,
                    state.tick,
                    state.time,
                    row.goal[0],
                    row.goal[1],
                    row.position[0],
                    row.position[1],
                    row.route_cursor
                ));
            }
        };
        let mut isolated = map.create_world(2, 2).unwrap();
        isolated.restore_navigation_checkpoint(&setup).unwrap();
        // Keep the first origin connected while isolating the second origin
        // at node 1. Its rejection must not publish the first valid trip.
        for (a, b) in [(0, 1), (1, 2), (1, 6), (1, 10)] {
            isolated.set_road_closed(a, b, true).unwrap();
        }
        let before = isolated.navigation_state_bytes().unwrap();
        assert_eq!(
            map.dispatch_batch(&mut isolated, &[central, east]),
            Err(HistoricalBatchDispatchError::Trip {
                index: 1,
                reason: HistoricalDispatchError::Unreachable,
            })
        );
        assert_eq!(isolated.navigation_state_bytes().unwrap(), before);
        let first = map.dispatch_batch(&mut world, &[central, east]).unwrap();
        assert_eq!([first[0].count, first[1].count], [0, 3]);
        capture("open", &world);
        world.set_road_closed(2, 3, true).unwrap();
        // Reversed input order must still return Eastern then Central.
        let detour = map.dispatch_batch(&mut world, &[east, central]).unwrap();
        assert_eq!([detour[0].count, detour[1].count], [5, 2]);
        capture("detour", &world);

        world.step(0.5, 8.0).unwrap();
        capture("first", &world);
        let temp = Scratch::new();
        let path = temp.0.join("simultaneous.bin");
        world.save_navigation_file(&path).unwrap();
        let mut resumed = map.create_world(2, 98).unwrap();
        resumed.recover_navigation_file(&path).unwrap();
        assert_eq!(
            resumed.step(0.5, 8.0).unwrap(),
            world.step(0.5, 8.0).unwrap()
        );
        assert_eq!(
            resumed.navigation_state_bytes().unwrap(),
            world.navigation_state_bytes().unwrap()
        );
        capture("second", &resumed);
        let fixture =
            include_str!("../../../../fixtures/historical-simultaneous-dispatch-v0.4.126.tsv");
        assert_eq!(actual, fixture.lines().skip(1).collect::<Vec<_>>());
    }

    #[test]
    fn late_failed_dispatch_preserves_existing_live_admission_and_both_trips() {
        use HistoricalBatchDispatchError::{DuplicateResident, TooManyRequests, Trip};
        let map = HistoricalLayout::EastMarket;
        let mut world = map.create_world(2, 1).unwrap();
        let mut setup = world.navigation_checkpoint();
        setup.observer = [829.0, 870.0];
        setup.agents[0].position = [829.0, 870.0];
        setup.agents[0].goal = [845.0, 870.0];
        setup.agents[1].position = [850.0, 890.0];
        setup.agents[1].goal = [850.0, 890.0];
        for row in &mut setup.agents {
            row.route_count = 0;
            row.route_cursor = 0;
        }
        world.restore_navigation_checkpoint(&setup).unwrap();
        let central = map.admission_index("market").unwrap();
        let east = map.admission_index("market-east").unwrap();
        world.set_building_limit(central, 1).unwrap();
        world.step(0.1, 1.0).unwrap();
        assert!(world.mobility().occupancy().has_waiting(0));
        world.set_building_limit(east, 0).unwrap();

        let park = HistoricalDispatchRequest {
            resident_id: 1,
            place_id: "park",
        };
        let late_east = HistoricalDispatchRequest {
            resident_id: 2,
            place_id: "market-east",
        };
        let before = world.navigation_state_bytes().unwrap();
        assert_eq!(
            map.dispatch_batch(&mut world, &[park, late_east]),
            Err(Trip {
                index: 1,
                reason: HistoricalDispatchError::Closed
            })
        );
        assert_eq!(
            map.dispatch_batch(&mut world, &[park, park]),
            Err(DuplicateResident { index: 1 })
        );
        let oversized = [park; MAX_HISTORICAL_DISPATCH_REQUESTS + 1];
        assert_eq!(
            map.dispatch_batch(&mut world, &oversized),
            Err(TooManyRequests)
        );
        assert_eq!(world.navigation_state_bytes().unwrap(), before);
        assert!(world.mobility().occupancy().has_waiting(0));

        world.reset_building_limit(east).unwrap();
        assert_eq!(
            map.dispatch_batch(&mut world, &[park, late_east])
                .unwrap()
                .len(),
            2
        );
        assert!(!world.mobility().occupancy().has_waiting(0));
        assert_eq!(world.mobility().population().goal_x()[1], 1895.0);
    }

    #[test]
    fn east_closure_blocks_crossing_after_restart_and_reopening_restores_its_default() {
        let expanded = HistoricalLayout::EastMarket;
        let central = expanded.admission_index("market").unwrap();
        let east = expanded.admission_index("market-east").unwrap();
        let mut world = expanded.create_world(2, 1).unwrap();
        let mut setup = world.navigation_checkpoint();
        setup.observer = [1799.0, 821.0];
        for (slot, (position, goal)) in [
            ([1799.0, 821.0], [1805.0, 821.0]),
            ([850.0, 870.0], [850.0, 870.0]),
        ]
        .into_iter()
        .enumerate()
        {
            let row = &mut setup.agents[slot];
            row.position = position;
            row.goal = goal;
            row.route_count = 0;
            row.route_cursor = 0;
        }
        world.restore_navigation_checkpoint(&setup).unwrap();
        world.set_building_limit(east, 0).unwrap();
        let mut actual = Vec::new();
        let mut capture = |phase: &str, w: &MobilityWorld| {
            let m = w.mobility();
            let p = m.population();
            let a = m.occupancy().building_load(central).unwrap();
            let b = m.occupancy().building_load(east).unwrap();
            actual.push(format!(
                "{phase}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                w.tick(),
                w.time(),
                p.x()[0],
                p.y()[0],
                a.capacity,
                a.occupants,
                b.capacity,
                b.occupants
            ));
        };
        capture("closed", &world);
        world.step(0.1, 1.0).unwrap();
        capture("blocked", &world);
        let temp = Scratch::new();
        let path = temp.0.join("east.bin");
        world.save_navigation_file(&path).unwrap();

        let mut base = HistoricalLayout::Base.create_world(2, 41).unwrap();
        let before = base.navigation_state_bytes().unwrap();
        assert!(base.recover_navigation_file(&path).is_err());
        assert_eq!(base.navigation_state_bytes().unwrap(), before);
        let mut reopened = expanded.create_world(2, 42).unwrap();
        reopened.recover_navigation_file(&path).unwrap();
        assert_eq!(
            reopened.navigation_state_bytes().unwrap(),
            world.navigation_state_bytes().unwrap()
        );
        capture("restored", &reopened);

        // A separate restored branch remains physically blocked until reset.
        reopened.step(0.1, 1.0).unwrap();
        assert_eq!(reopened.mobility().population().x()[0], 1799.0);
        reopened.recover_navigation_file(&path).unwrap();
        reopened.reset_building_limit(east).unwrap();
        reopened.step(0.5, 1.0).unwrap();
        capture("reopened", &reopened);
        let fixture = include_str!("../../../../fixtures/historical-east-admission-v0.4.126.tsv");
        assert_eq!(actual, fixture.lines().skip(1).collect::<Vec<_>>());
    }
}
