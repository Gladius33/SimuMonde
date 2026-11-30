#![forbid(unsafe_code)]

//! Transitional, compact V0.4.126 population storage.
//! Domain-specific columns will be separated before the modular release gate.

use simumonde_core::rng::LegacyRng;
use std::mem::size_of;

pub const MAX_AGENTS: usize = 100_000;
pub const ROUTE_CAP: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPopulation;

pub struct LegacyPopulation {
    x: Vec<f32>,
    y: Vec<f32>,
    goal_x: Vec<f32>,
    goal_y: Vec<f32>,
    home_x: Vec<f32>,
    home_y: Vec<f32>,
    health: Vec<u8>,
    energy: Vec<u8>,
    hunger: Vec<u8>,
    social: Vec<u8>,
    jobs: Vec<u8>,
    employer: Vec<u8>,
    wallet: Vec<u16>,
    agent_ids: Vec<u32>,
    last_update: Vec<f64>,
    next_decision: Vec<f64>,
    state: Vec<u8>,
    activity: Vec<u8>,
    route_count: Vec<u8>,
    route_cursor: Vec<u8>,
    work_seconds: Vec<f32>,
    hunger_acc: Vec<f32>,
    energy_acc: Vec<f32>,
    social_acc: Vec<f32>,
    route_nodes: Vec<u8>,
    household_trust: Vec<u8>,
    rng: LegacyRng,
}

impl LegacyPopulation {
    pub fn new(count: usize, seed: u32) -> Result<Self, InvalidPopulation> {
        if !(1..=MAX_AGENTS).contains(&count) {
            return Err(InvalidPopulation);
        }
        let mut p = Self {
            x: vec![0.0; count],
            y: vec![0.0; count],
            goal_x: vec![0.0; count],
            goal_y: vec![0.0; count],
            home_x: vec![0.0; count],
            home_y: vec![0.0; count],
            health: vec![0; count],
            energy: vec![0; count],
            hunger: vec![0; count],
            social: vec![0; count],
            jobs: vec![0; count],
            employer: vec![0; count],
            wallet: vec![0; count],
            agent_ids: vec![0; count],
            last_update: vec![0.0; count],
            next_decision: vec![0.0; count],
            state: vec![0; count],
            activity: vec![0; count],
            route_count: vec![0; count],
            route_cursor: vec![0; count],
            work_seconds: vec![0.0; count],
            hunger_acc: vec![0.0; count],
            energy_acc: vec![0.0; count],
            social_acc: vec![0.0; count],
            route_nodes: vec![0; count * ROUTE_CAP],
            household_trust: vec![60; count.div_ceil(2)],
            rng: LegacyRng::new(seed),
        };
        for i in 0..count {
            p.agent_ids[i] = (i + 1) as u32;
            p.x[i] = (240.0 + p.rng.next_f64() * 1920.0) as f32;
            p.y[i] = (140.0 + p.rng.next_f64() * 1320.0) as f32;
            p.health[i] = 65 + (p.rng.next_f64() * 36.0) as u8;
            p.energy[i] = 60 + (p.rng.next_f64() * 41.0) as u8;
            p.hunger[i] = (p.rng.next_f64() * 30.0) as u8;
            p.social[i] = 55 + (p.rng.next_f64() * 41.0) as u8;
            p.jobs[i] = if i % 9 == 0 {
                2
            } else if i % 5 == 0 {
                3
            } else if i % 3 == 0 {
                1
            } else {
                0
            };
            p.wallet[i] = 35 + (p.rng.next_f64() * 70.0) as u16;
            p.home_x[i] = (1658.0 + p.rng.next_f64() * 199.0) as f32;
            p.home_y[i] = (288.0 + p.rng.next_f64() * 134.0) as f32;
            p.goal_x[i] = p.x[i];
            p.goal_y[i] = p.y[i];
            p.last_update[i] = 28_800.0;
            p.next_decision[i] = 28_800.0;
            p.employer[i] = p.jobs[i];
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
        self.route_nodes.len()
            + self.household_trust.len()
            + self.x.len() * size_of::<f32>()
            + self.y.len() * size_of::<f32>()
            + self.goal_x.len() * size_of::<f32>()
            + self.goal_y.len() * size_of::<f32>()
            + self.home_x.len() * size_of::<f32>()
            + self.home_y.len() * size_of::<f32>()
            + self.health.len() * size_of::<u8>()
            + self.energy.len() * size_of::<u8>()
            + self.hunger.len() * size_of::<u8>()
            + self.social.len() * size_of::<u8>()
            + self.jobs.len() * size_of::<u8>()
            + self.employer.len() * size_of::<u8>()
            + self.wallet.len() * size_of::<u16>()
            + self.agent_ids.len() * size_of::<u32>()
            + self.last_update.len() * size_of::<f64>()
            + self.next_decision.len() * size_of::<f64>()
            + self.state.len() * size_of::<u8>()
            + self.activity.len() * size_of::<u8>()
            + self.route_count.len() * size_of::<u8>()
            + self.route_cursor.len() * size_of::<u8>()
            + self.work_seconds.len() * size_of::<f32>()
            + self.hunger_acc.len() * size_of::<f32>()
            + self.energy_acc.len() * size_of::<f32>()
            + self.social_acc.len() * size_of::<f32>()
    }

    pub fn x(&self) -> &[f32] {
        &self.x
    }

    pub fn y(&self) -> &[f32] {
        &self.y
    }

    pub fn goal_x(&self) -> &[f32] {
        &self.goal_x
    }

    pub fn goal_y(&self) -> &[f32] {
        &self.goal_y
    }

    pub fn home_x(&self) -> &[f32] {
        &self.home_x
    }

    pub fn home_y(&self) -> &[f32] {
        &self.home_y
    }

    pub fn health(&self) -> &[u8] {
        &self.health
    }

    pub fn energy(&self) -> &[u8] {
        &self.energy
    }

    pub fn hunger(&self) -> &[u8] {
        &self.hunger
    }

    pub fn social(&self) -> &[u8] {
        &self.social
    }

    pub fn jobs(&self) -> &[u8] {
        &self.jobs
    }

    pub fn employer(&self) -> &[u8] {
        &self.employer
    }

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

    pub fn state(&self) -> &[u8] {
        &self.state
    }

    pub fn activity(&self) -> &[u8] {
        &self.activity
    }

    pub fn route_count(&self) -> &[u8] {
        &self.route_count
    }

    pub fn route_cursor(&self) -> &[u8] {
        &self.route_cursor
    }

    pub fn work_seconds(&self) -> &[f32] {
        &self.work_seconds
    }

    pub fn hunger_acc(&self) -> &[f32] {
        &self.hunger_acc
    }

    pub fn energy_acc(&self) -> &[f32] {
        &self.energy_acc
    }

    pub fn social_acc(&self) -> &[f32] {
        &self.social_acc
    }

    pub fn route_nodes(&self) -> &[u8] {
        &self.route_nodes
    }

    pub fn household_trust(&self) -> &[u8] {
        &self.household_trust
    }
}
