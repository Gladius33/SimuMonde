//! Single-checkpoint observation of several resident/venue pairs.
use super::{AdvanceError, MobilityWorld, NavigationSession, NavigationSessionError, decode};
use crate::occupancy::BuildingLoad;
use simumonde_core::command_transaction::CommandError;
use std::collections::BTreeMap;

pub const MAX_FRONTIER_QUERIES: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavigationFrontierQuery {
    pub resident: u32,
    pub place: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavigationFrontierRow {
    pub query: NavigationFrontierQuery,
    pub position: [f32; 2],
    pub route_cursor: u8,
    pub route_count: u8,
    pub load: BuildingLoad,
    pub waiting: usize,
}

#[derive(Debug, PartialEq)]
pub struct NavigationFrontierReport {
    pub tick: u64,
    pub time: f64,
    pub rows: Vec<NavigationFrontierRow>,
}

impl NavigationSession {
    /// Observe several pairs, possibly across regions, from one exact published
    /// checkpoint and tick. Never ticks, changes admissions, or applies receipts.
    /// Preserves the order and duplicates in the input; an invalid pair fails all.
    pub fn observe_published_frontier(
        &self,
        expected_tick: u64,
        queries: &[NavigationFrontierQuery],
    ) -> Result<NavigationFrontierReport, AdvanceError> {
        let invalid = || CommandError::Apply(NavigationSessionError::InvalidSetup);
        if queries.is_empty()
            || queries.len() > MAX_FRONTIER_QUERIES
            || queries
                .iter()
                .any(|q| q.resident == 0 || usize::from(q.place) >= self.setup.places.len())
        {
            return Err(invalid());
        }
        self.session
            .published_v2_bytes()
            .map_err(CommandError::Persist)?;
        let (world, counters, _) =
            decode(&self.setup, self.session.state()).map_err(CommandError::Apply)?;
        if counters.ticks != expected_tick || world.tick() != expected_tick {
            return Err(CommandError::Apply(
                NavigationSessionError::ExactStepUnavailable,
            ));
        }
        Self::frontier_report_at(&world, queries).map_err(CommandError::Apply)
    }

    pub(super) fn frontier_report_at(
        world: &MobilityWorld,
        queries: &[NavigationFrontierQuery],
    ) -> Result<NavigationFrontierReport, NavigationSessionError> {
        let invalid = || NavigationSessionError::InvalidSetup;
        let population = world.mobility().population();
        let mut slots: BTreeMap<_, _> = queries.iter().map(|q| (q.resident, None)).collect();
        for (index, id) in population.agent_ids().iter().enumerate() {
            if let Some(slot) = slots.get_mut(id) {
                *slot = Some(index);
            }
        }
        if slots.values().any(Option::is_none) {
            return Err(invalid());
        }
        let admissions = Self::admission_snapshot_at(world, world.tick(), 0.0)?;
        let places: BTreeMap<_, _> = admissions
            .buildings
            .into_iter()
            .map(|building| (building.place, building))
            .collect();
        let rows = queries
            .iter()
            .map(|&query| {
                let slot = slots
                    .get(&query.resident)
                    .copied()
                    .flatten()
                    .ok_or_else(invalid)?;
                let place = places.get(&usize::from(query.place)).ok_or_else(invalid)?;
                Ok(NavigationFrontierRow {
                    query,
                    position: [population.x()[slot], population.y()[slot]],
                    route_cursor: population.route_cursor()[slot],
                    route_count: population.route_count()[slot],
                    load: place.load,
                    waiting: place.waiting.waiting,
                })
            })
            .collect::<Result<_, NavigationSessionError>>()?;
        Ok(NavigationFrontierReport {
            tick: world.tick(),
            time: world.time(),
            rows,
        })
    }
}
