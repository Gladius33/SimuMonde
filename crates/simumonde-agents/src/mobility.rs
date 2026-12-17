//! Compose the existing movement, collision and admission primitives.
//! This navigation-only owner keeps derived indexes and coordinates in sync.

mod environment;
pub mod geography;
pub use environment::{UnknownWeather, Weather};
pub mod infrastructure_codec;
mod replan;
pub use replan::RoadChange;
mod scheduled;
#[cfg(feature = "legacy-full")]
pub use scheduled::{
    ClinicPlannedOutcome, ClinicServiceCut, ClinicServiceCutError, ClinicServiceFileError,
    ClinicWorld, DecisionFrame, HOUSEHOLD_MARKET_CHECKPOINT_VERSION,
    HOUSEHOLD_TOWN_CHECKPOINT_VERSION, HOUSEHOLD_TWO_MARKET_CHECKPOINT_VERSION,
    HouseholdEmploymentRow, HouseholdFoodService, HouseholdFoodVisit, HouseholdJobAssignment,
    HouseholdJobAssignmentEffect, HouseholdJobAssignmentError, HouseholdJobRelease,
    HouseholdJobReleaseError, HouseholdMarketCheckpoint, HouseholdMarketCheckpointError,
    HouseholdMarketFileError, HouseholdMarketOffer, HouseholdMarketOutlet, HouseholdMarketRow,
    HouseholdTownCapacityReport, HouseholdTownCheckpoint, HouseholdTownError,
    HouseholdTownFileError, HouseholdTownFunding, HouseholdTownPaidWorkError,
    HouseholdTownPaidWorkTick, HouseholdTownPayrollError, HouseholdTownPayrollFileError,
    HouseholdTownPayrollTick, HouseholdTownWorkTick, HouseholdTwoMarketCheckpoint,
    HouseholdWorkPeriod, MAX_REGIONAL_SCENARIO_RESIDENTS, RegionalHouseholdError,
    RegionalHouseholdFileError, RegionalHouseholdLink, RegionalHouseholdScenario,
    RegionalHouseholdScenarioError, RegionalHouseholdTick, RegionalHouseholdWorkTick,
    RegionalTownComparison, RegionalTownRevision, RegionalTwoMarketRetail,
    RegionalTwoMarketRetailTick, WorkplaceFileError,
};
pub use scheduled::{
    MobilityTick, MobilityWorld, NAVIGATION_CHECKPOINT_VERSION, NavigationCheckpoint,
    NavigationCheckpointError, NavigationFileError, NavigationRow, ScheduleError,
};

#[cfg(all(feature = "social", feature = "behavior"))]
pub use scheduled::{
    HOUSEHOLD_PLAYBACK_VERSION, HOUSEHOLD_VISIT_CHECKPOINT_VERSION, HouseholdVisitCheckpoint,
    HouseholdVisitError, HouseholdVisitFileError, HouseholdVisitRow, IndependentRestMeter,
    MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS, REST_ENERGY_VERSION,
};

#[cfg(all(feature = "social", feature = "behavior"))]
pub use scheduled::{ScheduledHomeChangeError, ScheduledSocialVisit, ScheduledSocialVisitError};

use crate::LegacyPopulation;
use crate::detour::{DetourContext, Refusal};
use crate::movement::{MovementError, MovementInput, MovementOutcome, MovementPlan};
use crate::occupancy::{CapacityChange, Occupancy, OccupancyError, Rectangle};
use crate::road::{RoadError, RoadNetwork};
use crate::spatial::{GridError, SpatialGrid};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobilityError {
    Movement(MovementError),
    Occupancy(OccupancyError),
    Grid(GridError),
    Road(RoadError),
    Context,
}

#[derive(Debug, Clone, Copy)]
pub struct MobilityFrame {
    pub now: f64,
    pub elapsed: f64,
    pub tick: u64,
    pub lod_stride: u64,
    pub physical: bool,
    pub was_moving: bool,
    pub previous_final_leg: bool,
    pub radius: f64,
    pub cell_limit: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobilityStep {
    pub outcome: MovementOutcome,
    pub primary_refusal: Option<Refusal>,
    pub detoured: bool,
    pub detour_deferred: bool,
    pub steep_detour: bool,
}

/// Reference movement counters, independent of renderer and service economy.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MobilityMetrics {
    pub move_attempts: u64,
    pub move_blocked: u64,
    pub blocked_primary_budget: u64,
    pub blocked_primary_capacity: u64,
    pub blocked_primary_collision: u64,
    pub detours: u64,
    pub steep_detours: u64,
    pub detours_deferred: u64,
    pub arrivals: u64,
    pub wait_agent_seconds: f64,
    pub destination_agent_seconds: f64,
    #[cfg(feature = "behavior")]
    pub arrivals_activity: [u64; 7],
    #[cfg(feature = "behavior")]
    pub food_move_blocked: u64,
}

pub struct Mobility {
    population: LegacyPopulation,
    #[cfg(all(feature = "social", feature = "behavior"))]
    rest_energy: Option<Vec<IndependentRestMeter>>,
    #[cfg(all(feature = "social", feature = "behavior"))]
    household_playback_rate: Option<f64>,
    road: RoadNetwork,
    grid: SpatialGrid,
    occupancy: Occupancy,
    metrics: MobilityMetrics,
}

impl Mobility {
    pub fn new(
        population: LegacyPopulation,
        road: RoadNetwork,
        places: &[(Rectangle, u32)],
    ) -> Result<Self, MobilityError> {
        let mut grid = SpatialGrid::new(2400.0, 1600.0, population.count(), 4.0)
            .map_err(MobilityError::Grid)?;
        grid.rebuild(population.x(), population.y())
            .map_err(MobilityError::Grid)?;
        let mut occupancy = Occupancy::new(places).map_err(MobilityError::Occupancy)?;
        occupancy
            .rebuild(&grid, population.x(), population.y())
            .map_err(MobilityError::Occupancy)?;
        Ok(Self {
            population,
            #[cfg(all(feature = "social", feature = "behavior"))]
            rest_energy: None,
            #[cfg(all(feature = "social", feature = "behavior"))]
            household_playback_rate: None,
            road,
            grid,
            occupancy,
            metrics: MobilityMetrics::default(),
        })
    }

    pub fn population(&self) -> &LegacyPopulation {
        &self.population
    }

    pub fn occupancy(&self) -> &Occupancy {
        &self.occupancy
    }

    pub fn grid(&self) -> &SpatialGrid {
        &self.grid
    }

    pub fn metrics(&self) -> MobilityMetrics {
        self.metrics
    }

    pub fn reset_metrics(&mut self) {
        self.metrics = MobilityMetrics::default();
        self.grid.reset_metrics();
    }

    /// Change admission capacity immediately. A zero limit closes new entries
    /// and clears waiting requests. Existing occupants can still leave.
    pub fn set_building_limit(&mut self, place: usize, limit: u32) -> Result<(), MobilityError> {
        self.occupancy
            .set_limit(place, limit)
            .map_err(MobilityError::Occupancy)
    }

    /// Restore the building limit configured when the world was created.
    pub fn reset_building_limit(&mut self, place: usize) -> Result<(), MobilityError> {
        self.occupancy
            .reset_limit(place)
            .map_err(MobilityError::Occupancy)
    }

    /// Apply capacity edits to the live admission state atomically.
    /// An invalid or duplicate place leaves all limits and queues unchanged.
    pub fn change_building_limits(
        &mut self,
        changes: &[CapacityChange],
    ) -> Result<(), MobilityError> {
        self.occupancy
            .change_limits(changes)
            .map_err(MobilityError::Occupancy)
    }

    /// Install a new goal and route together, cancelling obsolete admission requests.
    pub fn set_goal(&mut self, slot: usize, goal: [f32; 2]) -> Result<(), MobilityError> {
        self.install_goal_and_measure(slot, goal).map(drop)
    }

    /// Reproduce the archived destination contract: measure the route to the
    /// bounded, rounded goal before installing both. Non-finite values are
    /// rejected, and the normal native goal method remains strict.
    pub fn set_legacy_clamped_goal(
        &mut self,
        slot: usize,
        goal: [f64; 2],
    ) -> Result<f64, MobilityError> {
        if !goal.into_iter().all(f64::is_finite) {
            return Err(MobilityError::Road(RoadError::Geometry));
        }
        let bounded = [
            goal[0].clamp(0.0, 2400.0) as f32,
            goal[1].clamp(0.0, 1600.0) as f32,
        ];
        self.install_goal_and_measure(slot, bounded)
    }

    fn install_goal_and_measure(
        &mut self,
        slot: usize,
        goal: [f32; 2],
    ) -> Result<f64, MobilityError> {
        let p = &self.population;
        if slot >= p.count() {
            return Err(MobilityError::Movement(MovementError::Agent));
        }
        let from = [f64::from(p.x[slot]), f64::from(p.y[slot])];
        let route = self
            .road
            .plan(from, goal.map(f64::from))
            .map_err(MobilityError::Road)?;
        self.install_planned_goal(slot, goal, route);
        Ok(route.distance)
    }

    fn install_planned_goal(&mut self, slot: usize, goal: [f32; 2], route: crate::road::RoadRoute) {
        let p = &mut self.population;
        p.goal_x[slot] = goal[0];
        p.goal_y[slot] = goal[1];
        p.route_count[slot] = route.count;
        p.route_cursor[slot] = 0;
        let offset = slot * crate::ROUTE_CAP;
        p.route_nodes[offset..offset + crate::ROUTE_CAP].copy_from_slice(&route.nodes);
        self.occupancy.cancel(slot as u32);
    }

    /// Gate a proposed leg. A blocked request is an intentional queue effect,
    /// not an error. All inputs have been validated by advance.
    fn attempt(
        &mut self,
        slot: usize,
        from: [f64; 2],
        to: [f64; 2],
        frame: MobilityFrame,
        detour: bool,
    ) -> Result<f64, Refusal> {
        // Only a sidestep checks the full endpoint before swept collision.
        if detour
            && !self
                .grid
                .admit(
                    slot,
                    f64::from(to[0] as f32),
                    f64::from(to[1] as f32),
                    frame.cell_limit,
                )
                .expect("owned grid and validated coordinates")
        {
            return Err(Refusal::Capacity);
        }
        let mut fraction = 1.0;
        if frame.physical {
            let before = self.grid.metrics().budget_stops;
            fraction = self
                .grid
                .fraction(
                    slot,
                    from,
                    to,
                    self.population.x(),
                    self.population.y(),
                    frame.radius,
                )
                .expect("owned grid and validated geometry");
            if fraction == 0.0 {
                return Err(if self.grid.metrics().budget_stops != before {
                    Refusal::Budget
                } else {
                    Refusal::Collision
                });
            }
        }
        let endpoint = [
            (from[0] + (to[0] - from[0]) * fraction) as f32,
            (from[1] + (to[1] - from[1]) * fraction) as f32,
        ]
        .map(f64::from);
        // A partial swept move may end outside a saturated intended cell.
        // Cell admission also applies to agents outside the physical LOD.
        if !self
            .grid
            .admit(slot, endpoint[0], endpoint[1], frame.cell_limit)
            .expect("owned grid and validated coordinates")
        {
            return Err(Refusal::Capacity);
        }
        if !self
            .occupancy
            .admit(slot as u32, from, endpoint, frame.now)
            .expect("validated time and geometry")
        {
            return Err(Refusal::Capacity);
        }
        Ok(fraction)
    }

    /// Advance a single slot. The caller supplies scheduling and decision context.
    /// Invalid inputs are rejected before touching coordinates, queues or counters.
    pub fn advance(
        &mut self,
        slot: usize,
        frame: MobilityFrame,
    ) -> Result<MobilityStep, MobilityError> {
        if !frame.now.is_finite()
            || frame.now < 0.0
            || !matches!(frame.lod_stride, 1 | 5 | 50)
            || !(0.0..=2400.0).contains(&frame.radius)
            || frame.cell_limit == 0
        {
            return Err(MobilityError::Context);
        }
        let p = &self.population;
        if slot >= p.count() {
            return Err(MobilityError::Movement(MovementError::Agent));
        }
        let offset = slot * crate::ROUTE_CAP;
        let mut nodes = [0; crate::ROUTE_CAP];
        nodes.copy_from_slice(&p.route_nodes[offset..offset + crate::ROUTE_CAP]);
        let plan = MovementPlan::new(
            MovementInput {
                position: [p.x[slot], p.y[slot]],
                goal: [p.goal_x[slot], p.goal_y[slot]],
                route_count: p.route_count[slot],
                route_cursor: p.route_cursor[slot],
                nodes,
                elapsed: frame.elapsed,
                physical: frame.physical,
                population: p.count(),
                agent_id: p.agent_ids[slot],
                previous_final_leg: frame.previous_final_leg,
            },
            &self.road,
        )
        .map_err(MobilityError::Movement)?;
        let from = plan.origin();
        let mut refusal = None;
        let mut detoured = false;
        let mut deferred = false;
        let mut steep = false;
        let mut outcome = plan.commit(0.0).expect("constant fraction");
        if plan.attempts_movement() {
            match self.attempt(slot, from, plan.desired(), frame, false) {
                Ok(fraction) => outcome = plan.commit(fraction).expect("validated fraction"),
                Err(reason) => {
                    refusal = Some(reason);
                    let context = DetourContext {
                        slot,
                        tick: frame.tick,
                        lod_stride: frame.lod_stride,
                        physical: frame.physical,
                        was_moving: frame.was_moving,
                        network_closed: self.road.any_closed(),
                        refusal: reason,
                    };
                    let result = plan
                        .detour(context, |candidate| {
                            let fraction = self
                                .attempt(slot, from, candidate.point, frame, true)
                                .ok()?;
                            Some([
                                (from[0] + (candidate.point[0] - from[0]) * fraction) as f32,
                                (from[1] + (candidate.point[1] - from[1]) * fraction) as f32,
                            ])
                        })
                        .expect("validated LOD stride");
                    deferred = result.deferred;
                    steep = result.steep;
                    if let Some(endpoint) = result.endpoint {
                        outcome = plan.commit_detour(endpoint);
                        detoured = true;
                    }
                }
            }
        }
        let to = outcome.position.map(f64::from);
        if outcome.moving {
            self.occupancy
                .moved(from, to)
                .expect("derived counts match owned positions");
            self.grid
                .update(slot, to[0], to[1])
                .expect("owned grid and validated position");
            self.occupancy
                .admitted(slot as u32, from, to)
                .expect("validated geometry");
        }
        let p = &mut self.population;
        p.x[slot] = outcome.position[0];
        p.y[slot] = outcome.position[1];
        p.route_cursor[slot] = outcome.route_cursor;
        #[cfg(feature = "behavior")]
        {
            p.state[slot] = u8::from(outcome.moving);
        }
        if outcome.moving {
            self.occupancy
                .cancel_distant(
                    slot as u32,
                    to,
                    [f64::from(p.goal_x[slot]), f64::from(p.goal_y[slot])],
                    40.0,
                )
                .expect("validated geometry");
        }
        let m = &mut self.metrics;
        if plan.attempts_movement() {
            m.move_attempts += 1;
            if !outcome.moving {
                m.move_blocked += 1;
                match refusal {
                    Some(Refusal::Budget) => m.blocked_primary_budget += 1,
                    Some(Refusal::Capacity) => m.blocked_primary_capacity += 1,
                    _ => m.blocked_primary_collision += 1,
                }
                #[cfg(feature = "behavior")]
                if p.activity[slot] == 4 {
                    m.food_move_blocked += 1;
                }
            }
        }
        m.detours += u64::from(detoured);
        m.steep_detours += u64::from(steep);
        m.detours_deferred += u64::from(deferred);
        if outcome.arrived {
            m.arrivals += 1;
            #[cfg(feature = "behavior")]
            if let Some(count) = m.arrivals_activity.get_mut(usize::from(p.activity[slot])) {
                *count += 1;
            }
        }
        let elapsed = frame.elapsed.clamp(0.0, 86_400.0);
        if outcome.at_destination {
            m.destination_agent_seconds += elapsed;
        } else if !outcome.moving {
            m.wait_agent_seconds += elapsed;
        }
        Ok(MobilityStep {
            outcome,
            primary_refusal: refusal,
            detoured,
            detour_deferred: deferred,
            steep_detour: steep,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> MobilityFrame {
        MobilityFrame {
            now: 28_810.0,
            elapsed: 10.0,
            tick: 1,
            lod_stride: 1,
            physical: false,
            was_moving: false,
            previous_final_leg: true,
            radius: 2.0,
            cell_limit: 8,
        }
    }

    fn world(limit: u32) -> Mobility {
        let mut p = LegacyPopulation::new(1, 1).unwrap();
        p.x[0] = 100.0;
        p.y[0] = 100.0;
        let mut world = Mobility::new(
            p,
            RoadNetwork::default(),
            &[(
                Rectangle {
                    x: 110.0,
                    y: 90.0,
                    width: 40.0,
                    height: 20.0,
                },
                limit,
            )],
        )
        .unwrap();
        world.set_goal(0, [200.0, 100.0]).unwrap();
        world
    }

    #[test]
    fn commits_position_grid_and_occupancy_together() {
        let mut world = world(1);
        let step = world.advance(0, frame()).unwrap();
        assert_eq!(step.outcome.position, [118.0, 100.0]);
        assert_eq!(world.population().x(), &[118.0]);
        assert_eq!(world.occupancy().counts().collect::<Vec<_>>(), vec![1]);
        assert_eq!(world.grid().density().total, 1);
        assert!(step.primary_refusal.is_none());
    }

    #[test]
    fn closed_building_refuses_and_defers_detour() {
        let mut world = world(0);
        let step = world.advance(0, frame()).unwrap();
        assert_eq!(step.primary_refusal, Some(Refusal::Capacity));
        assert!(step.detour_deferred);
        assert_eq!(world.population().x(), &[100.0]);
        assert_eq!(world.occupancy().counts().collect::<Vec<_>>(), vec![0]);
    }

    #[test]
    fn invalid_context_does_not_change_indexes_or_position() {
        let mut world = world(1);
        let before = world.grid().metrics();
        let mut input = frame();
        input.now = f64::NAN;
        assert_eq!(world.advance(0, input), Err(MobilityError::Context));
        assert_eq!(world.population().x(), &[100.0]);
        assert_eq!(world.grid().metrics(), before);
        assert_eq!(world.occupancy().counts().collect::<Vec<_>>(), vec![0]);
    }

    #[cfg(feature = "behavior")]
    #[test]
    fn archived_299_classifies_arrivals_and_does_not_restore_metrics() {
        let start = || {
            let mut world = MobilityWorld::new(1, 1, RoadNetwork::default(), &[]).unwrap();
            let mut initial = world.navigation_checkpoint();
            initial.agents[0].position = [1100.0, 740.0];
            initial.agents[0].goal = [1120.0, 740.0];
            initial.agents[0].last_update = initial.time;
            initial.agents[0].moving = false;
            initial.agents[0].route_count = 0;
            initial.agents[0].route_cursor = 0;
            world.restore_navigation_checkpoint(&initial).unwrap();
            world.mobility.population.activity[0] = 3;
            world
        };
        let mut world = start();
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let scratch = loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-arrival-299-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => break path,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("create test directory: {error}"),
            }
        };
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let scratch = Cleanup(scratch);
        for row in include_str!("../../../fixtures/arrival-metrics-v0.4.126.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<u64> = row
                .split('\t')
                .map(|value| value.parse().unwrap())
                .collect();
            let tick = world.step(0.5, 1.0).unwrap();
            let m = world.mobility().metrics();
            let position = world.navigation_checkpoint().agents[0].position;
            assert_eq!(tick.tick, fields[0]);
            assert_eq!(u64::from(position[0].to_bits()), fields[1]);
            assert_eq!(u64::from(position[1].to_bits()), fields[2]);
            assert_eq!((m.arrivals, m.arrivals_activity[3]), (fields[3], fields[4]));
            assert_eq!(m.arrivals_activity.iter().sum::<u64>(), m.arrivals);
            assert_eq!(m.destination_agent_seconds, fields[5] as f64);
            let path = scratch.0.join(format!("tick-{}.sm", tick.tick));
            world.save_navigation_file(&path).unwrap();
            let mut loaded = start();
            loaded.recover_navigation_file(&path).unwrap();
            assert_eq!(
                loaded.navigation_checkpoint().agents,
                world.navigation_checkpoint().agents
            );
            assert_eq!(fields[6], 0);
            assert_eq!(loaded.mobility().metrics(), MobilityMetrics::default());
        }
        // A live nonzero diagnostic and the same state after a metrics
        // reset must serialize identically, not merely decode to defaults.
        world.mobility.reset_metrics();
        let cleared = scratch.0.join("cleared.sm");
        world.save_navigation_file(&cleared).unwrap();
        assert_eq!(
            std::fs::read(cleared).unwrap(),
            std::fs::read(scratch.0.join("tick-2.sm")).unwrap()
        );
    }

    #[test]
    fn archived_300_wait_accounting_is_separate_from_destination_time() {
        let mut world = MobilityWorld::new(34, 1, RoadNetwork::default(), &[]).unwrap();
        let mut checkpoint = world.navigation_checkpoint();
        checkpoint.tick = 82;
        for (i, row) in checkpoint.agents.iter_mut().enumerate() {
            row.position = if i == 33 { [1.0, 5.0] } else { [9.0, 5.0] };
            row.goal = if i == 33 { [100.0, 5.0] } else { row.position };
            row.last_update = checkpoint.time;
            row.moving = false;
            row.route_count = 0;
            row.route_cursor = 0;
        }
        world.restore_navigation_checkpoint(&checkpoint).unwrap();
        let rows: Vec<[u64; 7]> = include_str!("../../../fixtures/wait-accounting-v0.4.126.tsv")
            .lines()
            .skip(1)
            .map(|row| {
                row.split('\t')
                    .map(|field| field.parse::<u64>().unwrap())
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap()
            })
            .collect();
        assert_eq!(rows.len(), 2);
        for [tick, x, y, wait, destination, deferred, blocked] in rows {
            assert_eq!(world.step(0.5, 1.0).unwrap().tick, tick);
            let [actual_x, actual_y] = world.navigation_checkpoint().agents[33].position;
            assert_eq!(
                (u64::from(actual_x.to_bits()), u64::from(actual_y.to_bits())),
                (x, y)
            );
            let metrics = world.mobility().metrics();
            assert_eq!(metrics.wait_agent_seconds, wait as f64);
            assert_eq!(metrics.destination_agent_seconds, destination as f64);
            assert_eq!(metrics.detours_deferred, deferred);
            assert_eq!(metrics.move_blocked, blocked);
        }
    }

    #[cfg(feature = "behavior")]
    #[test]
    fn archived_304_real_refusals_partition_blocked_food_attempts() {
        let cases = [
            (
                Refusal::Collision,
                2,
                [100.0, 100.0],
                [100.3, 100.0],
                [110.0, 100.0],
                true,
                32,
            ),
            (
                Refusal::Budget,
                515,
                [1.0, 4.1],
                [5.0, 5.0],
                [9.0, 4.1],
                true,
                32,
            ),
            (
                Refusal::Capacity,
                33,
                [100.0, 100.0],
                [118.5, 100.0],
                [200.0, 100.0],
                false,
                32,
            ),
        ];
        let mut totals = [0; 5];
        for (refusal, count, source, neighbours, goal, physical, limit) in cases {
            let mut p = LegacyPopulation::new(count, 93).unwrap();
            p.x.fill(neighbours[0]);
            p.y.fill(neighbours[1]);
            p.x[0] = source[0];
            p.y[0] = source[1];
            p.activity[0] = 4;
            let mut world = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
            world.set_goal(0, goal).unwrap();
            let step = world
                .advance(
                    0,
                    MobilityFrame {
                        now: 28_810.0,
                        elapsed: 10.0,
                        tick: if physical { 1 } else { 50 },
                        lod_stride: if physical { 1 } else { 50 },
                        physical,
                        was_moving: false,
                        previous_final_leg: true,
                        radius: 0.6,
                        cell_limit: limit,
                    },
                )
                .unwrap();
            assert_eq!(step.primary_refusal, Some(refusal));
            assert_eq!(step.outcome.position, source);
            let m = world.metrics();
            assert_eq!(m.move_attempts, 1);
            let row = [
                m.blocked_primary_collision,
                m.blocked_primary_budget,
                m.blocked_primary_capacity,
                m.move_blocked,
                m.food_move_blocked,
            ];
            assert_eq!(row[0] + row[1] + row[2], 1, "{refusal:?}");
            for (total, count) in totals.iter_mut().zip(row) {
                *total += count;
            }
        }
        assert_eq!(totals, [1, 1, 1, 3, 3]);
    }

    #[cfg(feature = "behavior")]
    #[test]
    fn successful_detour_does_not_count_as_blocked_food_movement() {
        let mut p = LegacyPopulation::new(33, 93).unwrap();
        p.x.fill(118.5);
        p.y.fill(100.0);
        p.x[0] = 100.0;
        p.activity[0] = 4;
        let mut world = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        world.set_goal(0, [200.0, 100.0]).unwrap();
        let step = world
            .advance(
                0,
                MobilityFrame {
                    now: 28_810.0,
                    elapsed: 10.0,
                    tick: 1,
                    lod_stride: 50,
                    physical: false,
                    was_moving: false,
                    previous_final_leg: true,
                    radius: 0.6,
                    cell_limit: 32,
                },
            )
            .unwrap();
        assert_eq!(step.primary_refusal, Some(Refusal::Capacity));
        assert!(step.detoured);
        assert!(step.outcome.position[0] > 100.0);
        let m = world.metrics();
        assert_eq!((m.move_attempts, m.detours), (1, 1));
        assert_eq!(
            (
                m.move_blocked,
                m.blocked_primary_capacity,
                m.food_move_blocked
            ),
            (0, 0, 0)
        );
    }

    fn blocked_junction_leg(
        pending_node: bool,
        closed_road: bool,
    ) -> (MobilityStep, MobilityMetrics) {
        let mut p = LegacyPopulation::new(1, 93).unwrap();
        p.x[0] = 690.0;
        p.y[0] = 690.0;
        p.goal_x[0] = if pending_node { 800.0 } else { 700.0 };
        p.goal_y[0] = 690.0;
        if pending_node {
            p.route_count[0] = 1;
            p.route_nodes[0] = 1;
        }
        let mut road = RoadNetwork::default();
        if closed_road {
            road.set_closed(1, 2, true).unwrap();
        }
        let mut world = Mobility::new(
            p,
            road,
            &[(
                Rectangle {
                    x: 695.0,
                    y: 689.0,
                    width: 4.0,
                    height: 2.0,
                },
                0,
            )],
        )
        .unwrap();
        let step = world
            .advance(
                0,
                MobilityFrame {
                    now: 28_804.0,
                    elapsed: 4.0,
                    tick: 0,
                    lod_stride: 1,
                    physical: true,
                    was_moving: true,
                    previous_final_leg: !pending_node,
                    radius: 0.6,
                    cell_limit: 32,
                },
            )
            .unwrap();
        (step, world.metrics())
    }

    #[test]
    fn short_junction_leg_can_detour_but_same_final_leg_cannot() {
        let (step, m) = blocked_junction_leg(true, false);
        assert_eq!(step.primary_refusal, Some(Refusal::Capacity));
        assert!(step.detoured);
        assert!(!step.steep_detour);
        assert_eq!(step.outcome.route_cursor, 0);
        let [x, y] = step.outcome.position;
        assert!(x > 690.0 && y < 690.0);
        assert!((x - 700.0).hypot(y - 690.0) < 10.0);
        assert_eq!((m.detours, m.move_blocked), (1, 0));
        let (step, m) = blocked_junction_leg(false, false);
        assert_eq!(step.primary_refusal, Some(Refusal::Capacity));
        assert!(!step.detoured);
        assert_eq!(step.outcome.position, [690.0, 690.0]);
        assert_eq!((m.detours, m.move_blocked), (0, 1));
    }

    #[test]
    fn closing_network_suppresses_detour_at_the_same_blocked_junction() {
        let (step, m) = blocked_junction_leg(true, true);
        assert_eq!(step.primary_refusal, Some(Refusal::Capacity));
        assert!(!step.detoured && !step.steep_detour && !step.detour_deferred);
        assert_eq!(step.outcome.route_cursor, 0);
        assert_eq!(step.outcome.position, [690.0, 690.0]);
        assert_eq!(
            (m.move_attempts, m.move_blocked, m.detours, m.steep_detours),
            (1, 1, 0, 0)
        );
    }

    #[test]
    fn historical_mobility_transactions_and_metrics() {
        let fixture = include_str!("../../../fixtures/mobility-transaction-v0.4.126.tsv");
        let mut cases = 0;
        for row in fixture.lines().skip(1) {
            let fields: Vec<_> = row.split('\t').collect();
            let name = fields[0];
            let v: Vec<f64> = fields[1..].iter().map(|s| s.parse().unwrap()).collect();
            assert_eq!(v.len(), 26);
            let mut p = LegacyPopulation::new(v[0] as usize, 1).unwrap();
            p.x.fill(v[1] as f32);
            p.y.fill(v[2] as f32);
            p.x[0] = 100.0;
            p.y[0] = 100.0;
            let building = v[8] as u8;
            let places = if building == 0 {
                vec![]
            } else {
                vec![(
                    Rectangle {
                        x: 110.0,
                        y: if building == 3 { 99.0 } else { 90.0 },
                        width: 40.0,
                        height: if building == 3 { 2.0 } else { 20.0 },
                    },
                    u32::from(building == 2),
                )]
            };
            let mut world = Mobility::new(p, RoadNetwork::default(), &places).unwrap();
            world.set_goal(0, [v[7] as f32, 100.0]).unwrap();
            let step = world
                .advance(
                    0,
                    MobilityFrame {
                        now: 28_810.0,
                        elapsed: 10.0,
                        tick: v[4] as u64,
                        lod_stride: v[5] as u64,
                        physical: v[3] != 0.0,
                        was_moving: v[6] != 0.0,
                        previous_final_leg: true,
                        radius: 0.6,
                        cell_limit: 32,
                    },
                )
                .unwrap();
            let m = world.metrics();
            assert_eq!(step.outcome.position[0].to_bits(), v[9] as u32, "{name}");
            assert_eq!(step.outcome.position[1].to_bits(), v[10] as u32, "{name}");
            let actual = [
                u64::from(step.outcome.moving),
                m.arrivals,
                m.move_attempts,
                m.move_blocked,
                world.grid().metrics().capacity_stops,
                m.blocked_primary_capacity,
                m.blocked_primary_collision,
                m.blocked_primary_budget,
                m.detours,
                m.steep_detours,
                m.detours_deferred,
            ];
            for (i, &value) in actual.iter().enumerate() {
                assert_eq!(value, v[11 + i] as u64, "{name}: metric {i}");
            }
            assert_eq!(m.wait_agent_seconds, v[22], "{name}");
            assert_eq!(m.destination_agent_seconds, v[23], "{name}");
            assert_eq!(
                world.occupancy().counts().next().unwrap_or(0),
                v[24] as u32,
                "{name}"
            );
            assert_eq!(world.occupancy().has_waiting(0), v[25] != 0.0, "{name}");
            world.reset_metrics();
            assert_eq!(world.metrics(), MobilityMetrics::default());
            assert_eq!(
                world.grid().metrics(),
                crate::spatial::GridMetrics::default()
            );
            cases += 1;
        }
        assert_eq!(cases, 9);
    }
}
