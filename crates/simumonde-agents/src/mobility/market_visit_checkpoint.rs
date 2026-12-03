//! Typed continuation of one scheduled household market.

use super::{HouseholdFoodService, HouseholdVisitCheckpoint, HouseholdVisitError, MobilityWorld};
use crate::food_queue::{FoodAid, FoodMarket, FoodQueue};

#[path = "market_visit_file.rs"]
mod file;
pub use file::HouseholdMarketFileError;

#[path = "two_market_checkpoint.rs"]
mod two_market;
pub(super) use two_market::file as two_market_file;
pub use two_market::{HOUSEHOLD_TWO_MARKET_CHECKPOINT_VERSION, HouseholdTwoMarketCheckpoint};

pub const HOUSEHOLD_MARKET_CHECKPOINT_VERSION: u16 = 1;
const MAX_ACCOUNT_VALUE: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HouseholdMarketRow {
    pub id: u32,
    pub wallet: u16,
    pub hunger: u8,
    pub energy: u8,
    pub health: u8,
    pub job: u8,
    pub hunger_remainder: f32,
    pub energy_remainder: f32,
}

#[derive(Debug, Clone)]
pub struct HouseholdMarketCheckpoint {
    pub version: u16,
    pub building: usize,
    pub visits: HouseholdVisitCheckpoint,
    pub residents: Vec<HouseholdMarketRow>,
    pub waiting: Vec<(usize, f64)>,
    pub market: FoodMarket,
    pub aid: FoodAid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdMarketCheckpointError {
    Version,
    Building,
    Population,
    Resident(usize),
    Waiting,
    Accounts,
    Visit(HouseholdVisitError),
}

impl MobilityWorld {
    /// Capture after the scheduled market tick, binding its queue and account
    /// snapshots to the configured building, resident ordering and visit clock.
    /// No journals, external decision inputs or other market/service owners.
    pub fn household_market_checkpoint(
        &self,
        service: &HouseholdFoodService<'_>,
    ) -> Result<HouseholdMarketCheckpoint, HouseholdMarketCheckpointError> {
        self.capture_market(service.building, service.queue, service.market, service.aid)
    }

    fn capture_market(
        &self,
        building: usize,
        queue: &FoodQueue,
        market: &FoodMarket,
        aid: &FoodAid,
    ) -> Result<HouseholdMarketCheckpoint, HouseholdMarketCheckpointError> {
        if self.mobility.occupancy.building_load(building).is_none() {
            return Err(HouseholdMarketCheckpointError::Building);
        }
        let p = self.mobility.population();
        let checkpoint = HouseholdMarketCheckpoint {
            version: HOUSEHOLD_MARKET_CHECKPOINT_VERSION,
            building,
            visits: self.household_visit_checkpoint(),
            residents: (0..p.count())
                .map(|slot| HouseholdMarketRow {
                    id: p.agent_ids()[slot],
                    wallet: p.wallet[slot],
                    hunger: p.hunger[slot],
                    energy: p.energy[slot],
                    health: p.health[slot],
                    job: p.jobs[slot],
                    hunger_remainder: p.hunger_acc[slot],
                    energy_remainder: p.energy_acc[slot],
                })
                .collect(),
            waiting: queue
                .waiting()
                .iter()
                .map(|(&slot, &at)| (slot, at))
                .collect(),
            market: *market,
            aid: *aid,
        };
        checkpoint.stage(self, building)?;
        Ok(checkpoint)
    }

    /// Restore the real scheduled owner and the matching external queue/accounts
    /// atomically. Resuming an earlier checkpoint intentionally rewinds those
    /// balances as well as the queue; external journals must not be replayed as
    /// part of this bounded snapshot.
    pub fn restore_household_market_checkpoint(
        &mut self,
        service: HouseholdFoodService<'_>,
        saved: &HouseholdMarketCheckpoint,
    ) -> Result<(), HouseholdMarketCheckpointError> {
        let queue = saved.stage(self, service.building)?;
        self.apply_market(service, saved, queue)
    }

    /// Restore the historical Central projection into its original receiving
    /// roster. A saved unemployed resident can explicitly relinquish a
    /// default job. Acquiring or changing an active role requires separately
    /// verified workplace bindings and is not accepted here.
    pub fn restore_legacy_central_released_roster(
        &mut self,
        service: HouseholdFoodService<'_>,
        saved: &HouseholdMarketCheckpoint,
    ) -> Result<(), HouseholdMarketCheckpointError> {
        let queue = saved.stage(self, service.building)?;
        let p = self.mobility.population();
        for (slot, (row, (&job, &employer))) in saved
            .residents
            .iter()
            .zip(p.jobs().iter().zip(p.employer()))
            .enumerate()
        {
            if job != employer || (row.job != 0 && row.job != job) {
                return Err(HouseholdMarketCheckpointError::Resident(slot));
            }
        }
        // Check the entire roster before applying the visits or any wallets.
        // Old claims are owned by the independent fiscal snapshot, not by
        // these current job codes; this projection never rewrites a debtor.
        self.apply_market(service, saved, queue)?;
        for (employer, row) in self
            .mobility
            .population
            .employer
            .iter_mut()
            .zip(&saved.residents)
        {
            *employer = row.job;
        }
        Ok(())
    }

    fn apply_market(
        &mut self,
        service: HouseholdFoodService<'_>,
        saved: &HouseholdMarketCheckpoint,
        queue: FoodQueue,
    ) -> Result<(), HouseholdMarketCheckpointError> {
        self.restore_household_visit_checkpoint(&saved.visits)
            .map_err(HouseholdMarketCheckpointError::Visit)?;
        let p = &mut self.mobility.population;
        for (slot, row) in saved.residents.iter().enumerate() {
            p.wallet[slot] = row.wallet;
            p.hunger[slot] = row.hunger;
            p.energy[slot] = row.energy;
            p.health[slot] = row.health;
            p.jobs[slot] = row.job;
            p.hunger_acc[slot] = row.hunger_remainder;
            p.energy_acc[slot] = row.energy_remainder;
        }
        *service.queue = queue;
        *service.market = saved.market;
        *service.aid = saved.aid;
        Ok(())
    }
}

impl HouseholdMarketCheckpoint {
    fn stage(
        &self,
        world: &MobilityWorld,
        building: usize,
    ) -> Result<FoodQueue, HouseholdMarketCheckpointError> {
        use HouseholdMarketCheckpointError::*;
        if self.version != HOUSEHOLD_MARKET_CHECKPOINT_VERSION {
            return Err(Version);
        }
        if self.building != building || world.mobility.occupancy.building_load(building).is_none() {
            return Err(Building);
        }
        let ids = world.mobility.population().agent_ids();
        if self.residents.len() != ids.len() {
            return Err(Population);
        }
        for (slot, (row, id)) in self.residents.iter().zip(ids).enumerate() {
            if row.id != *id {
                return Err(Population);
            }
            if row.hunger > 100
                || row.energy > 100
                || row.health > 100
                || row.job > 4
                || !(0.0..1.0).contains(&row.hunger_remainder.abs())
                || !(0.0..1.0).contains(&row.energy_remainder.abs())
            {
                return Err(Resident(slot));
            }
        }
        stage_market_queue(
            self.market,
            self.aid,
            ids.len(),
            self.visits.captured_time,
            &self.waiting,
        )
    }
}

fn stage_market_queue(
    market: FoodMarket,
    aid: FoodAid,
    population: usize,
    time: f64,
    waiting: &[(usize, f64)],
) -> Result<FoodQueue, HouseholdMarketCheckpointError> {
    use HouseholdMarketCheckpointError::{Accounts, Waiting};
    if market.price == 0
        || aid.spent > 120
        || [
            market.stock,
            market.cash,
            market.sales,
            market.ledger_seq,
            aid.treasury,
            aid.household_transfers,
        ]
        .into_iter()
        .any(|value| value > MAX_ACCOUNT_VALUE)
    {
        return Err(Accounts);
    }
    if waiting.len() > population || waiting.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        return Err(Waiting);
    }
    let mut queue = FoodQueue::default();
    queue
        .restore_waiting(population, time, waiting)
        .map_err(|_| Waiting)?;
    Ok(queue)
}
