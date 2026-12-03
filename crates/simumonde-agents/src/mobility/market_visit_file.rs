//! V1 little-endian market continuation within the bounded CRC container.

use std::path::Path;

use super::super::{
    HouseholdFoodService, HouseholdVisitFileError, MobilityWorld, visit_checkpoint,
};
use super::{
    HOUSEHOLD_MARKET_CHECKPOINT_VERSION, HouseholdMarketCheckpoint, HouseholdMarketCheckpointError,
    HouseholdMarketRow,
};
use crate::food_queue::{FoodAid, FoodMarket};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};

const MAGIC: &[u8; 8] = b"SMMVIS01";
const HEADER: usize = MAGIC.len() + 2 + 4 * 4;
const ROW: usize = 4 + 2 + 4 + 4 * 2;
pub(super) const WAIT: usize = 4 + 8;
pub(super) const MARKET: usize = 2 + 8 * 4;
const ACCOUNTS: usize = MARKET + 8 * 3;

#[derive(Debug)]
pub enum HouseholdMarketFileError {
    Storage(command_checkpoint::CheckpointError),
    Visit(HouseholdVisitFileError),
    Checkpoint(HouseholdMarketCheckpointError),
    Format,
    TooLarge,
    UnexpectedReceipts,
}

impl MobilityWorld {
    /// Atomically save one matching scheduled household market's complete
    /// bounded continuation. It does not write or replay an external journal.
    pub fn save_household_market_file(
        &self,
        path: &Path,
        service: &HouseholdFoodService<'_>,
    ) -> Result<(), HouseholdMarketFileError> {
        let checkpoint = self
            .household_market_checkpoint(service)
            .map_err(HouseholdMarketFileError::Checkpoint)?;
        let bytes = encode(&checkpoint)?;
        command_checkpoint::save(path, &bytes, &CommandReceipts::default())
            .map_err(HouseholdMarketFileError::Storage)
    }

    /// Reopen into the receiving population and matching building. Invalid
    /// bytes or invalid typed state leave all receiving owners unchanged.
    pub fn recover_household_market_file(
        &mut self,
        path: &Path,
        service: HouseholdFoodService<'_>,
    ) -> Result<(), HouseholdMarketFileError> {
        let data = command_checkpoint::load(path).map_err(HouseholdMarketFileError::Storage)?;
        if !data.receipts.is_empty() {
            return Err(HouseholdMarketFileError::UnexpectedReceipts);
        }
        let checkpoint = decode(
            &data.state,
            self.mobility().occupancy().configured_places().len(),
            self.mobility().population().count(),
            service.building,
        )?;
        self.restore_household_market_checkpoint(service, &checkpoint)
            .map_err(HouseholdMarketFileError::Checkpoint)
    }
}

fn size(
    visits: usize,
    residents: usize,
    waiting: usize,
) -> Result<usize, HouseholdMarketFileError> {
    residents
        .checked_mul(ROW)
        .and_then(|n| waiting.checked_mul(WAIT)?.checked_add(n))
        .and_then(|n| n.checked_add(HEADER + ACCOUNTS))
        .and_then(|n| n.checked_add(visits))
        .filter(|&n| n <= command_checkpoint::STATE_LIMIT)
        .ok_or(HouseholdMarketFileError::TooLarge)
}

pub(super) fn encode(
    saved: &HouseholdMarketCheckpoint,
) -> Result<Vec<u8>, HouseholdMarketFileError> {
    size(0, saved.residents.len(), saved.waiting.len())?;
    let visits =
        visit_checkpoint::file::encode(&saved.visits).map_err(HouseholdMarketFileError::Visit)?;
    let len = size(visits.len(), saved.residents.len(), saved.waiting.len())?;
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&saved.version.to_le_bytes());
    for value in [
        saved.building,
        visits.len(),
        saved.residents.len(),
        saved.waiting.len(),
    ] {
        out.extend_from_slice(
            &u32::try_from(value)
                .map_err(|_| HouseholdMarketFileError::TooLarge)?
                .to_le_bytes(),
        );
    }
    out.extend_from_slice(&visits);
    for row in &saved.residents {
        out.extend_from_slice(&row.id.to_le_bytes());
        out.extend_from_slice(&row.wallet.to_le_bytes());
        out.extend_from_slice(&[row.hunger, row.energy, row.health, row.job]);
        out.extend_from_slice(&row.hunger_remainder.to_le_bytes());
        out.extend_from_slice(&row.energy_remainder.to_le_bytes());
    }
    encode_waiting(&mut out, &saved.waiting)?;
    encode_market(&mut out, saved.market);
    for value in [
        saved.aid.treasury,
        saved.aid.spent,
        saved.aid.household_transfers,
    ] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    Ok(out)
}

pub(super) fn decode(
    data: &[u8],
    places: usize,
    population: usize,
    expected_building: usize,
) -> Result<HouseholdMarketCheckpoint, HouseholdMarketFileError> {
    use HouseholdMarketFileError::{Checkpoint, Format, Visit};
    let mut r = Reader(data.strip_prefix(MAGIC).ok_or(Format)?);
    let version = u16::from_le_bytes(r.read()?);
    if version != HOUSEHOLD_MARKET_CHECKPOINT_VERSION {
        return Err(Checkpoint(HouseholdMarketCheckpointError::Version));
    }
    let building = r.count()?;
    let visit_len = r.count()?;
    let residents = r.count()?;
    let waiting = r.count()?;
    if building != expected_building || building >= places {
        return Err(Checkpoint(HouseholdMarketCheckpointError::Building));
    }
    if residents != population || waiting > population {
        return Err(Format);
    }
    if data.len() != size(visit_len, residents, waiting)? {
        return Err(Format);
    }
    let (visit_bytes, rest) = r.0.split_at(visit_len);
    let visits = visit_checkpoint::file::decode(visit_bytes, places, population).map_err(Visit)?;
    r = Reader(rest);
    let mut resident_rows = Vec::with_capacity(residents);
    for _ in 0..residents {
        let id = u32::from_le_bytes(r.read()?);
        let wallet = u16::from_le_bytes(r.read()?);
        let [hunger, energy, health, job] = r.read()?;
        resident_rows.push(HouseholdMarketRow {
            id,
            wallet,
            hunger,
            energy,
            health,
            job,
            hunger_remainder: f32::from_le_bytes(r.read()?),
            energy_remainder: f32::from_le_bytes(r.read()?),
        });
    }
    let waiting_rows = r.waiting(waiting)?;
    let market = r.market()?;
    let aid = FoodAid {
        treasury: r.money()?,
        spent: r.money()?,
        household_transfers: r.money()?,
    };
    Ok(HouseholdMarketCheckpoint {
        version,
        building,
        visits,
        residents: resident_rows,
        waiting: waiting_rows,
        market,
        aid,
    })
}

pub(super) fn encode_waiting(
    out: &mut Vec<u8>,
    waiting: &[(usize, f64)],
) -> Result<(), HouseholdMarketFileError> {
    for &(slot, since) in waiting {
        encode_count(out, slot)?;
        out.extend_from_slice(&since.to_le_bytes());
    }
    Ok(())
}

pub(super) fn encode_count(
    out: &mut Vec<u8>,
    value: usize,
) -> Result<(), HouseholdMarketFileError> {
    out.extend_from_slice(
        &u32::try_from(value)
            .map_err(|_| HouseholdMarketFileError::TooLarge)?
            .to_le_bytes(),
    );
    Ok(())
}

pub(super) fn encode_market(out: &mut Vec<u8>, market: FoodMarket) {
    out.extend_from_slice(&market.price.to_le_bytes());
    for value in [market.cash, market.stock, market.ledger_seq, market.sales] {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

pub(super) struct Reader<'a>(pub(super) &'a [u8]);

impl Reader<'_> {
    pub(super) fn read<const N: usize>(&mut self) -> Result<[u8; N], HouseholdMarketFileError> {
        let (prefix, rest) = self
            .0
            .split_first_chunk()
            .ok_or(HouseholdMarketFileError::Format)?;
        self.0 = rest;
        Ok(*prefix)
    }

    pub(super) fn count(&mut self) -> Result<usize, HouseholdMarketFileError> {
        Ok(u32::from_le_bytes(self.read()?) as usize)
    }

    fn money(&mut self) -> Result<u64, HouseholdMarketFileError> {
        Ok(u64::from_le_bytes(self.read()?))
    }

    // The caller validates count and exact section size before allocation.
    pub(super) fn waiting(
        &mut self,
        count: usize,
    ) -> Result<Vec<(usize, f64)>, HouseholdMarketFileError> {
        let mut rows = Vec::with_capacity(count);
        for _ in 0..count {
            rows.push((self.count()?, f64::from_le_bytes(self.read()?)));
        }
        Ok(rows)
    }

    pub(super) fn market(&mut self) -> Result<FoodMarket, HouseholdMarketFileError> {
        Ok(FoodMarket {
            price: u16::from_le_bytes(self.read()?),
            cash: self.money()?,
            stock: self.money()?,
            ledger_seq: self.money()?,
            sales: self.money()?,
        })
    }
}
