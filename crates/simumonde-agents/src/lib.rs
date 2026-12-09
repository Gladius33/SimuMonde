#![forbid(unsafe_code)]

//! Selectable legacy-compatible population columns.
//! No domain is enabled by default. `legacy-full` preserves the old API.

#[cfg(any(feature = "physiology", feature = "legacy-service-queue"))]
pub mod clinic_queue;
#[cfg(feature = "behavior")]
pub mod decision;
#[cfg(feature = "legacy-full")]
pub mod decision_transaction;
#[cfg(any(feature = "physiology", feature = "social"))]
pub mod driver;
#[cfg(feature = "economy")]
pub mod farm_mod;
#[cfg(feature = "economy")]
pub mod food_queue;
#[cfg(feature = "social")]
pub mod household;
#[cfg(any(feature = "physiology", feature = "social"))]
pub mod needs;
#[cfg(feature = "economy")]
pub mod wage;
#[cfg(feature = "economy")]
pub mod work;
#[cfg(any(feature = "physiology", feature = "social"))]
pub mod world;

#[cfg(feature = "navigation")]
pub mod admission;
#[cfg(feature = "navigation")]
pub mod detour;
#[cfg(feature = "navigation")]
pub mod mobility;
#[cfg(feature = "navigation")]
pub mod mobility_observation;
#[cfg(feature = "navigation")]
pub mod movement;
#[cfg(all(feature = "navigation", feature = "economy"))]
pub mod navigation_market;
#[cfg(feature = "navigation")]
pub mod navigation_session;
#[cfg(feature = "navigation")]
pub mod occupancy;
#[cfg(feature = "navigation")]
pub mod place_registry;
#[cfg(feature = "navigation")]
pub mod road;
#[cfg(feature = "navigation")]
pub mod spatial;
#[cfg(feature = "navigation")]
pub mod spatial_nearest;
#[cfg(feature = "navigation")]
pub mod travel_observation;

use simumonde_core::rng::LegacyRng;
use std::mem::size_of;

pub const MAX_AGENTS: usize = 100_000;
pub const ROUTE_CAP: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPopulation;

/// Population with compile-time selected domain columns.
#[cfg_attr(
    not(feature = "navigation"),
    doc = "Disabled navigation columns are not part of the API.\n\n```compile_fail\nuse simumonde_agents::LegacyPopulation;\nlet p = LegacyPopulation::new(1, 1).unwrap();\nlet _ = p.x();\n```"
)]
#[cfg_attr(
    not(feature = "physiology"),
    doc = "Disabled physiology columns are not part of the API.\n\n```compile_fail\nuse simumonde_agents::LegacyPopulation;\nlet p = LegacyPopulation::new(1, 1).unwrap();\nlet _ = p.health();\n```"
)]
#[cfg_attr(
    not(feature = "social"),
    doc = "Disabled social columns are not part of the API.\n\n```compile_fail\nuse simumonde_agents::LegacyPopulation;\nlet p = LegacyPopulation::new(1, 1).unwrap();\nlet _ = p.social();\n```"
)]
#[cfg_attr(
    not(feature = "economy"),
    doc = "Disabled economy columns are not part of the API.\n\n```compile_fail\nuse simumonde_agents::LegacyPopulation;\nlet p = LegacyPopulation::new(1, 1).unwrap();\nlet _ = p.jobs();\n```"
)]
#[cfg_attr(
    not(feature = "behavior"),
    doc = "Disabled behavior columns are not part of the API.\n\n```compile_fail\nuse simumonde_agents::LegacyPopulation;\nlet p = LegacyPopulation::new(1, 1).unwrap();\nlet _ = p.state();\n```"
)]
pub struct LegacyPopulation {
    #[cfg(feature = "navigation")]
    x: Vec<f32>,
    #[cfg(feature = "navigation")]
    y: Vec<f32>,
    #[cfg(feature = "navigation")]
    goal_x: Vec<f32>,
    #[cfg(feature = "navigation")]
    goal_y: Vec<f32>,
    #[cfg(feature = "navigation")]
    home_x: Vec<f32>,
    #[cfg(feature = "navigation")]
    home_y: Vec<f32>,
    #[cfg(feature = "physiology")]
    health: Vec<u8>,
    #[cfg(feature = "physiology")]
    energy: Vec<u8>,
    #[cfg(feature = "physiology")]
    hunger: Vec<u8>,
    #[cfg(feature = "social")]
    social: Vec<u8>,
    #[cfg(feature = "economy")]
    jobs: Vec<u8>,
    #[cfg(feature = "economy")]
    employer: Vec<u8>,
    #[cfg(feature = "economy")]
    wallet: Vec<u16>,
    agent_ids: Vec<u32>,
    last_update: Vec<f64>,
    next_decision: Vec<f64>,
    #[cfg(feature = "behavior")]
    state: Vec<u8>,
    #[cfg(feature = "behavior")]
    activity: Vec<u8>,
    #[cfg(feature = "navigation")]
    route_count: Vec<u8>,
    #[cfg(feature = "navigation")]
    route_cursor: Vec<u8>,
    #[cfg(feature = "economy")]
    work_seconds: Vec<f32>,
    #[cfg(feature = "physiology")]
    hunger_acc: Vec<f32>,
    #[cfg(feature = "physiology")]
    energy_acc: Vec<f32>,
    #[cfg(feature = "social")]
    social_acc: Vec<f32>,
    #[cfg(feature = "navigation")]
    route_nodes: Vec<u8>,
    #[cfg(feature = "social")]
    household_trust: Vec<u8>,
    rng: LegacyRng,
}

impl LegacyPopulation {
    pub fn new(count: usize, seed: u32) -> Result<Self, InvalidPopulation> {
        if !(1..=MAX_AGENTS).contains(&count) {
            return Err(InvalidPopulation);
        }
        let mut p = Self {
            #[cfg(feature = "navigation")]
            x: vec![0.0; count],
            #[cfg(feature = "navigation")]
            y: vec![0.0; count],
            #[cfg(feature = "navigation")]
            goal_x: vec![0.0; count],
            #[cfg(feature = "navigation")]
            goal_y: vec![0.0; count],
            #[cfg(feature = "navigation")]
            home_x: vec![0.0; count],
            #[cfg(feature = "navigation")]
            home_y: vec![0.0; count],
            #[cfg(feature = "physiology")]
            health: vec![0; count],
            #[cfg(feature = "physiology")]
            energy: vec![0; count],
            #[cfg(feature = "physiology")]
            hunger: vec![0; count],
            #[cfg(feature = "social")]
            social: vec![0; count],
            #[cfg(feature = "economy")]
            jobs: vec![0; count],
            #[cfg(feature = "economy")]
            employer: vec![0; count],
            #[cfg(feature = "economy")]
            wallet: vec![0; count],
            agent_ids: vec![0; count],
            last_update: vec![0.0; count],
            next_decision: vec![0.0; count],
            #[cfg(feature = "behavior")]
            state: vec![0; count],
            #[cfg(feature = "behavior")]
            activity: vec![0; count],
            #[cfg(feature = "navigation")]
            route_count: vec![0; count],
            #[cfg(feature = "navigation")]
            route_cursor: vec![0; count],
            #[cfg(feature = "economy")]
            work_seconds: vec![0.0; count],
            #[cfg(feature = "physiology")]
            hunger_acc: vec![0.0; count],
            #[cfg(feature = "physiology")]
            energy_acc: vec![0.0; count],
            #[cfg(feature = "social")]
            social_acc: vec![0.0; count],
            #[cfg(feature = "navigation")]
            route_nodes: vec![0; count * ROUTE_CAP],
            #[cfg(feature = "social")]
            household_trust: vec![60; count.div_ceil(2)],
            rng: LegacyRng::new(seed),
        };
        for i in 0..count {
            // Consume the same nine draws, even with no domain columns.
            let draws: [f64; 9] = std::array::from_fn(|_| p.rng.next_f64());
            let _ = draws;
            p.agent_ids[i] = (i + 1) as u32;
            p.last_update[i] = 28_800.0;
            p.next_decision[i] = 28_800.0;
            #[cfg(feature = "navigation")]
            {
                p.x[i] = (240.0 + draws[0] * 1920.0) as f32;
                p.y[i] = (140.0 + draws[1] * 1320.0) as f32;
                p.home_x[i] = (1658.0 + draws[7] * 199.0) as f32;
                p.home_y[i] = (288.0 + draws[8] * 134.0) as f32;
                p.goal_x[i] = p.x[i];
                p.goal_y[i] = p.y[i];
            }
            #[cfg(feature = "physiology")]
            {
                p.health[i] = 65 + (draws[2] * 36.0) as u8;
                p.energy[i] = 60 + (draws[3] * 41.0) as u8;
                p.hunger[i] = (draws[4] * 30.0) as u8;
            }
            #[cfg(feature = "social")]
            {
                p.social[i] = 55 + (draws[5] * 41.0) as u8;
            }
            #[cfg(feature = "economy")]
            {
                p.jobs[i] = if i % 9 == 0 {
                    2
                } else if i % 5 == 0 {
                    3
                } else if i % 3 == 0 {
                    1
                } else {
                    0
                };
                p.wallet[i] = 35 + (draws[6] * 70.0) as u16;
                p.employer[i] = p.jobs[i];
            }
        }
        Ok(p)
    }

    pub fn count(&self) -> usize {
        self.agent_ids.len()
    }

    pub fn rng_state(&self) -> u32 {
        self.rng.state()
    }

    /// Logical array payload, excluding Vec metadata, allocator and other world state.
    pub fn payload_bytes(&self) -> usize {
        let bytes = self.agent_ids.len() * size_of::<u32>()
            + self.last_update.len() * size_of::<f64>()
            + self.next_decision.len() * size_of::<f64>();
        #[cfg(feature = "navigation")]
        let bytes = bytes
            + self.x.len() * size_of::<f32>()
            + self.y.len() * size_of::<f32>()
            + self.goal_x.len() * size_of::<f32>()
            + self.goal_y.len() * size_of::<f32>()
            + self.home_x.len() * size_of::<f32>()
            + self.home_y.len() * size_of::<f32>()
            + self.route_count.len() * size_of::<u8>()
            + self.route_cursor.len() * size_of::<u8>()
            + self.route_nodes.len() * size_of::<u8>();
        #[cfg(feature = "physiology")]
        let bytes = bytes
            + self.health.len() * size_of::<u8>()
            + self.energy.len() * size_of::<u8>()
            + self.hunger.len() * size_of::<u8>()
            + self.hunger_acc.len() * size_of::<f32>()
            + self.energy_acc.len() * size_of::<f32>();
        #[cfg(feature = "social")]
        let bytes = bytes
            + self.social.len() * size_of::<u8>()
            + self.social_acc.len() * size_of::<f32>()
            + self.household_trust.len() * size_of::<u8>();
        #[cfg(feature = "economy")]
        let bytes = bytes
            + self.jobs.len() * size_of::<u8>()
            + self.employer.len() * size_of::<u8>()
            + self.wallet.len() * size_of::<u16>()
            + self.work_seconds.len() * size_of::<f32>();
        #[cfg(feature = "behavior")]
        let bytes = bytes + self.state.len() + self.activity.len();
        bytes
    }

    #[cfg(feature = "navigation")]
    pub fn x(&self) -> &[f32] {
        &self.x
    }

    #[cfg(feature = "navigation")]
    pub fn y(&self) -> &[f32] {
        &self.y
    }

    #[cfg(feature = "navigation")]
    pub fn goal_x(&self) -> &[f32] {
        &self.goal_x
    }

    #[cfg(feature = "navigation")]
    pub fn goal_y(&self) -> &[f32] {
        &self.goal_y
    }

    #[cfg(feature = "navigation")]
    pub fn home_x(&self) -> &[f32] {
        &self.home_x
    }

    #[cfg(feature = "navigation")]
    pub fn home_y(&self) -> &[f32] {
        &self.home_y
    }

    #[cfg(feature = "physiology")]
    pub fn health(&self) -> &[u8] {
        &self.health
    }

    #[cfg(feature = "physiology")]
    pub fn energy(&self) -> &[u8] {
        &self.energy
    }

    #[cfg(feature = "physiology")]
    pub fn hunger(&self) -> &[u8] {
        &self.hunger
    }

    #[cfg(feature = "social")]
    pub fn social(&self) -> &[u8] {
        &self.social
    }

    #[cfg(feature = "economy")]
    pub fn jobs(&self) -> &[u8] {
        &self.jobs
    }

    #[cfg(feature = "economy")]
    pub fn employer(&self) -> &[u8] {
        &self.employer
    }

    #[cfg(feature = "economy")]
    pub fn wallet(&self) -> &[u16] {
        &self.wallet
    }

    pub fn agent_ids(&self) -> &[u32] {
        &self.agent_ids
    }

    pub fn last_update(&self) -> &[f64] {
        &self.last_update
    }

    pub fn next_decision(&self) -> &[f64] {
        &self.next_decision
    }

    #[cfg(feature = "behavior")]
    pub fn state(&self) -> &[u8] {
        &self.state
    }

    #[cfg(feature = "behavior")]
    pub fn activity(&self) -> &[u8] {
        &self.activity
    }

    #[cfg(feature = "navigation")]
    pub fn route_count(&self) -> &[u8] {
        &self.route_count
    }

    #[cfg(feature = "navigation")]
    pub fn route_cursor(&self) -> &[u8] {
        &self.route_cursor
    }

    #[cfg(feature = "economy")]
    pub fn work_seconds(&self) -> &[f32] {
        &self.work_seconds
    }

    #[cfg(feature = "physiology")]
    pub fn hunger_acc(&self) -> &[f32] {
        &self.hunger_acc
    }

    #[cfg(feature = "physiology")]
    pub fn energy_acc(&self) -> &[f32] {
        &self.energy_acc
    }

    #[cfg(feature = "social")]
    pub fn social_acc(&self) -> &[f32] {
        &self.social_acc
    }

    #[cfg(feature = "navigation")]
    pub fn route_nodes(&self) -> &[u8] {
        &self.route_nodes
    }

    #[cfg(feature = "social")]
    pub fn household_trust(&self) -> &[u8] {
        &self.household_trust
    }
}
