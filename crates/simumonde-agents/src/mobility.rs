//! Compose the existing movement, collision and admission primitives.
//! This navigation-only owner keeps derived indexes and coordinates in sync.

mod replan;
pub use replan::RoadChange;

use crate::LegacyPopulation;
use crate::detour::{DetourContext, Refusal};
use crate::movement::{MovementError, MovementInput, MovementOutcome, MovementPlan};
use crate::occupancy::{Occupancy, OccupancyError, Rectangle};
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
}

pub struct Mobility {
    population: LegacyPopulation,
    road: RoadNetwork,
    grid: SpatialGrid,
    occupancy: Occupancy,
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
            road,
            grid,
            occupancy,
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

    /// Install a new goal and route together, cancelling obsolete admission requests.
    pub fn set_goal(&mut self, slot: usize, goal: [f32; 2]) -> Result<(), MobilityError> {
        let p = &mut self.population;
        if slot >= p.count() {
            return Err(MobilityError::Movement(MovementError::Agent));
        }
        let from = [f64::from(p.x[slot]), f64::from(p.y[slot])];
        let route = self
            .road
            .plan(from, goal.map(f64::from))
            .map_err(MobilityError::Road)?;
        p.goal_x[slot] = goal[0];
        p.goal_y[slot] = goal[1];
        p.route_count[slot] = route.count;
        p.route_cursor[slot] = 0;
        let offset = slot * crate::ROUTE_CAP;
        p.route_nodes[offset..offset + crate::ROUTE_CAP].copy_from_slice(&route.nodes);
        self.occupancy.cancel(slot as u32);
        Ok(())
    }

    /// Gate a proposed leg. A blocked request is an intentional queue effect,
    /// not an error. All inputs have been validated by advance.
    fn attempt(
        &mut self,
        slot: usize,
        from: [f64; 2],
        to: [f64; 2],
        frame: MobilityFrame,
    ) -> Result<f64, Refusal> {
        if self.road.blocked_leg(from, to) {
            return Err(Refusal::Collision);
        }
        let mut fraction = 1.0;
        if frame.physical {
            if !self
                .grid
                .admit(slot, to[0], to[1], frame.cell_limit)
                .expect("owned grid and validated coordinates")
            {
                return Err(Refusal::Capacity);
            }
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
        if endpoint == from {
            return Err(Refusal::Collision);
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
        let mut outcome = plan.commit(0.0).expect("constant fraction");
        if plan.attempts_movement() {
            match self.attempt(slot, from, plan.desired(), frame) {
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
                            let fraction = self.attempt(slot, from, candidate.point, frame).ok()?;
                            Some([
                                (from[0] + (candidate.point[0] - from[0]) * fraction) as f32,
                                (from[1] + (candidate.point[1] - from[1]) * fraction) as f32,
                            ])
                        })
                        .expect("validated LOD stride");
                    deferred = result.deferred;
                    if let Some(endpoint) = result.endpoint {
                        outcome = plan.commit_detour(endpoint);
                        detoured = true;
                    }
                }
            }
        }
        let to = outcome.position.map(f64::from);
        if from != to {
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
        self.occupancy
            .cancel_distant(
                slot as u32,
                to,
                [f64::from(p.goal_x[slot]), f64::from(p.goal_y[slot])],
                40.0,
            )
            .expect("validated geometry");
        Ok(MobilityStep {
            outcome,
            primary_refusal: refusal,
            detoured,
            detour_deferred: deferred,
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
}
