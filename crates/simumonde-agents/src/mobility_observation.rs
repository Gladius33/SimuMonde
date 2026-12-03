//! Project a scheduled mobility world to the renderer-neutral core contract.
use crate::mobility::MobilityWorld;
use simumonde_core::render_frame::{ObservationFrame, ObservedAgent};

pub fn observe_mobility(world: &MobilityWorld) -> ObservationFrame {
    let population = world.mobility().population();
    let agents = population
        .agent_ids()
        .iter()
        .enumerate()
        .map(|(slot, &id)| {
            let (x, y) = (population.x()[slot], population.y()[slot]);
            ObservedAgent {
                id,
                x,
                y,
                moving: world.moving()[slot],
                at_goal: x == population.goal_x()[slot] && y == population.goal_y()[slot],
            }
        })
        .collect();
    ObservationFrame {
        tick: world.tick(),
        time_seconds: world.time(),
        agents,
    }
}
