//! Typed continuation state for the scheduled navigation-only simulation.

use super::{MobilityError, MobilityWorld, Rectangle};
use crate::ROUTE_CAP;
use crate::mobility::infrastructure_codec::InfrastructureCheckpoint;
use crate::movement::MovementError;
use crate::road::{ROAD_NODES, RoadNetwork};
use crate::spatial::SpatialGrid;

#[path = "navigation_file.rs"]
pub(super) mod file;
pub use file::NavigationFileError;

pub const NAVIGATION_CHECKPOINT_VERSION: u16 = 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavigationRow {
    pub id: u32,
    pub position: [f32; 2],
    pub goal: [f32; 2],
    pub last_update: f64,
    pub moving: bool,
    pub route_count: u8,
    pub route_cursor: u8,
    pub route_nodes: [u8; ROUTE_CAP],
}

#[derive(Debug, Clone)]
pub struct NavigationCheckpoint {
    pub version: u16,
    pub time: f64,
    pub tick: u64,
    pub paused: bool,
    pub observer: [f64; 2],
    pub configured_places: Vec<(Rectangle, u32)>,
    pub infrastructure: InfrastructureCheckpoint,
    pub agents: Vec<NavigationRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationCheckpointError {
    Version,
    Clock,
    Layout,
    Population,
    Agent { slot: usize, reason: MovementError },
    Mobility(MobilityError),
}

impl MobilityWorld {
    /// Capture the state needed to continue navigation-only `step` on an
    /// existing world of the same population IDs and configured layout.
    /// Omits non-navigation columns, decision schedules, RNG, homes, optional
    /// services, and cumulative diagnostics. No disk or full-world format.
    pub fn navigation_checkpoint(&self) -> NavigationCheckpoint {
        let p = &self.mobility.population;
        let agents = (0..p.count())
            .map(|slot| {
                let from = slot * ROUTE_CAP;
                let mut route_nodes = [0; ROUTE_CAP];
                route_nodes.copy_from_slice(&p.route_nodes[from..from + ROUTE_CAP]);
                NavigationRow {
                    id: p.agent_ids()[slot],
                    position: [p.x[slot], p.y[slot]],
                    goal: [p.goal_x[slot], p.goal_y[slot]],
                    last_update: p.last_update[slot],
                    moving: self.moving[slot],
                    route_count: p.route_count[slot],
                    route_cursor: p.route_cursor[slot],
                    route_nodes,
                }
            })
            .collect();

        NavigationCheckpoint {
            version: NAVIGATION_CHECKPOINT_VERSION,
            time: self.time,
            tick: self.tick,
            paused: self.paused,
            observer: self.observer,
            configured_places: self.mobility.occupancy.configured_places().collect(),
            infrastructure: self.infrastructure_checkpoint(),
            agents,
        }
    }

    /// Validate and build derived indexes and roads before changing anything.
    /// Successful restoration resets local diagnostics and cached paths.
    /// Continue with navigation-only `step`, not needs/decision pipelines
    /// (those pipelines have separate state which is not checkpointed here).
    pub fn restore_navigation_checkpoint(
        &mut self,
        saved: &NavigationCheckpoint,
    ) -> Result<(), NavigationCheckpointError> {
        use NavigationCheckpointError::{Agent, Clock, Layout, Mobility, Population, Version};
        if saved.version != NAVIGATION_CHECKPOINT_VERSION {
            return Err(Version);
        }
        let [ox, oy] = saved.observer;
        if !saved.time.is_finite()
            || saved.time < 28_800.0
            || !(0.0..=2400.0).contains(&ox)
            || !(0.0..=1600.0).contains(&oy)
        {
            return Err(Clock);
        }
        let m = &mut self.mobility;
        let permits = m.occupancy.configured_places();
        if permits.len() != saved.configured_places.len()
            || !permits.zip(&saved.configured_places).all(
                |((current, current_limit), (saved, saved_limit))| {
                    current.x == saved.x
                        && current.y == saved.y
                        && current.width == saved.width
                        && current.height == saved.height
                        && current_limit == *saved_limit
                },
            )
        {
            return Err(Layout);
        }
        let p = &m.population;
        if saved.agents.len() != p.count() {
            return Err(Population);
        }
        let mut x = Vec::with_capacity(p.count());
        let mut y = Vec::with_capacity(p.count());
        for (slot, (row, &expected_id)) in saved.agents.iter().zip(p.agent_ids()).enumerate() {
            if row.id != expected_id {
                return Err(Population);
            }
            validate_row(row, saved.time).map_err(|reason| Agent { slot, reason })?;
            x.push(row.position[0]);
            y.push(row.position[1]);
        }
        let mut road = RoadNetwork::default();
        road.restore_closures(&saved.infrastructure.0)
            .map_err(|error| Mobility(MobilityError::Road(error)))?;
        let occupancy = m
            .occupancy
            .stage_admission_checkpoint(&saved.infrastructure.1, &x, &y, saved.time)
            .map_err(|error| Mobility(MobilityError::Occupancy(error)))?;
        let mut grid = SpatialGrid::new(2400.0, 1600.0, p.count(), 4.0)
            .map_err(|error| Mobility(MobilityError::Grid(error)))?;
        grid.rebuild(&x, &y)
            .map_err(|error| Mobility(MobilityError::Grid(error)))?;

        let p = &mut m.population;
        p.x = x;
        p.y = y;
        for (slot, row) in saved.agents.iter().enumerate() {
            [p.goal_x[slot], p.goal_y[slot]] = row.goal;
            p.last_update[slot] = row.last_update;
            p.route_count[slot] = row.route_count;
            p.route_cursor[slot] = row.route_cursor;
            let offset = slot * ROUTE_CAP;
            p.route_nodes[offset..offset + ROUTE_CAP].copy_from_slice(&row.route_nodes);
            self.moving[slot] = row.moving;
            #[cfg(feature = "behavior")]
            {
                p.state[slot] = u8::from(row.moving);
            }
        }
        m.road = road;
        m.occupancy = occupancy;
        m.grid = grid;
        m.reset_metrics();
        self.time = saved.time;
        self.tick = saved.tick;
        self.paused = saved.paused;
        self.observer = saved.observer;
        Ok(())
    }
}

fn validate_row(row: &NavigationRow, time: f64) -> Result<(), MovementError> {
    let point_valid = |[x, y]: [f32; 2]| (0.0..=2400.0).contains(&x) && (0.0..=1600.0).contains(&y);
    if !point_valid(row.position) || !point_valid(row.goal) {
        return Err(MovementError::Geometry);
    }
    if !(0.0..=time).contains(&row.last_update) {
        return Err(MovementError::Time);
    }
    if row.route_count == 255 {
        if row.route_cursor != 0 {
            return Err(MovementError::Route);
        }
    } else {
        let count = usize::from(row.route_count);
        if count > ROUTE_CAP
            || row.route_cursor > row.route_count
            || row.route_nodes[..count]
                .iter()
                .any(|&node| usize::from(node) >= ROAD_NODES.len())
        {
            return Err(MovementError::Route);
        }
    }
    Ok(())
}
