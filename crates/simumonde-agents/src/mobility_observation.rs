//! Project a scheduled mobility world to the renderer-neutral core contract.
use crate::{LegacyPopulation, mobility::MobilityWorld};
use simumonde_core::render_frame::{ObservationFrame, ObservedAgent};

pub const VISIBLE_FRAME_LIMIT: usize = 500;
const VISIBILITY_RADIUS_SQUARED: f64 = 900.0 * 900.0;

fn row(world: &MobilityWorld, population: &LegacyPopulation, slot: usize) -> ObservedAgent {
    let (x, y) = (population.x()[slot], population.y()[slot]);
    ObservedAgent {
        id: population.agent_ids()[slot],
        x,
        y,
        moving: world.moving()[slot],
        at_goal: x == population.goal_x()[slot] && y == population.goal_y()[slot],
    }
}

pub fn observe_mobility(world: &MobilityWorld) -> ObservationFrame {
    let population = world.mobility().population();
    ObservationFrame {
        tick: world.tick(),
        time_seconds: world.time(),
        agents: (0..population.count())
            .map(|slot| row(world, population, slot))
            .collect(),
    }
}

/// Project the first at most `limit` resident slots within the inclusive
/// historical 900-unit observer disc, in stable slot order. No nearest
/// sorting, metrics, receipt, decision, or mutation.
pub fn observe_visible_mobility(world: &MobilityWorld, limit: usize) -> Option<ObservationFrame> {
    if !(1..=VISIBLE_FRAME_LIMIT).contains(&limit) {
        return None;
    }
    let population = world.mobility().population();
    let [ox, oy] = world.observer();
    let mut agents = Vec::with_capacity(limit.min(population.count()));
    for slot in 0..population.count() {
        let dx = f64::from(population.x()[slot]) - ox;
        let dy = f64::from(population.y()[slot]) - oy;
        if dx * dx + dy * dy <= VISIBILITY_RADIUS_SQUARED {
            agents.push(row(world, population, slot));
            if agents.len() == limit {
                break;
            }
        }
    }
    Some(ObservationFrame {
        tick: world.tick(),
        time_seconds: world.time(),
        agents,
    })
}
