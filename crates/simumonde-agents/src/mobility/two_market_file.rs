//! Bounded two-outlet checkpoint: V1 header, existing primary market payload,
//! alternate waiting rows and one alternate market account.

use std::path::Path;

use super::super::file as single;
use super::{HOUSEHOLD_TWO_MARKET_CHECKPOINT_VERSION, HouseholdTwoMarketCheckpoint};
use crate::food_queue::FoodAid;
use crate::mobility::{
    HouseholdMarketCheckpointError, HouseholdMarketFileError, HouseholdMarketOutlet, MobilityWorld,
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};

const MAGIC: &[u8; 8] = b"SMDMKT01";
const HEADER: usize = MAGIC.len() + 2 + 4 * 3;

impl MobilityWorld {
    /// Save a bounded snapshot of both configured household outlets and the
    /// common scheduled owner. Does not write an external journal or World save.
    pub fn save_household_two_market_file(
        &self,
        path: &Path,
        outlets: &[HouseholdMarketOutlet<'_>; 2],
        aid: &FoodAid,
    ) -> Result<(), HouseholdMarketFileError> {
        let saved = self
            .household_two_market_checkpoint(outlets, aid)
            .map_err(HouseholdMarketFileError::Checkpoint)?;
        let bytes = encode(&saved)?;
        command_checkpoint::save(path, &bytes, &CommandReceipts::default())
            .map_err(HouseholdMarketFileError::Storage)
    }

    /// Validate the complete file, both receiving bindings and both queues
    /// before publishing any account or scheduled state.
    pub fn recover_household_two_market_file(
        &mut self,
        path: &Path,
        outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut FoodAid,
    ) -> Result<(), HouseholdMarketFileError> {
        let data = command_checkpoint::load(path).map_err(HouseholdMarketFileError::Storage)?;
        if !data.receipts.is_empty() {
            return Err(HouseholdMarketFileError::UnexpectedReceipts);
        }
        let bindings = [outlets[0].building, outlets[1].building];
        let saved = decode(
            &data.state,
            self.mobility().occupancy().configured_places().len(),
            self.mobility().population().count(),
            bindings,
        )?;
        self.restore_household_two_market_checkpoint(outlets, aid, &saved)
            .map_err(HouseholdMarketFileError::Checkpoint)
    }
}

fn size(primary: usize, waiting: usize) -> Result<usize, HouseholdMarketFileError> {
    waiting
        .checked_mul(single::WAIT)
        .and_then(|n| n.checked_add(HEADER + single::MARKET))
        .and_then(|n| n.checked_add(primary))
        .filter(|&n| n <= command_checkpoint::STATE_LIMIT)
        .ok_or(HouseholdMarketFileError::TooLarge)
}

pub(in crate::mobility) fn encode(
    saved: &HouseholdTwoMarketCheckpoint,
) -> Result<Vec<u8>, HouseholdMarketFileError> {
    size(0, saved.alternate_waiting.len())?;
    let primary = single::encode(&saved.primary)?;
    let len = size(primary.len(), saved.alternate_waiting.len())?;
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&saved.version.to_le_bytes());
    single::encode_count(&mut out, primary.len())?;
    single::encode_count(&mut out, saved.alternate_building)?;
    single::encode_count(&mut out, saved.alternate_waiting.len())?;
    out.extend_from_slice(&primary);
    single::encode_waiting(&mut out, &saved.alternate_waiting)?;
    single::encode_market(&mut out, saved.alternate_market);
    Ok(out)
}

pub(in crate::mobility) fn decode(
    data: &[u8],
    places: usize,
    population: usize,
    [expected_primary, expected_alternate]: [usize; 2],
) -> Result<HouseholdTwoMarketCheckpoint, HouseholdMarketFileError> {
    use HouseholdMarketFileError::{Checkpoint, Format};
    let mut r = single::Reader(data.strip_prefix(MAGIC).ok_or(Format)?);
    let version = u16::from_le_bytes(r.read()?);
    if version != HOUSEHOLD_TWO_MARKET_CHECKPOINT_VERSION {
        return Err(Checkpoint(HouseholdMarketCheckpointError::Version));
    }
    let primary_len = r.count()?;
    let alternate_building = r.count()?;
    let waiting = r.count()?;
    if alternate_building != expected_alternate
        || expected_primary == expected_alternate
        || expected_primary >= places
        || expected_alternate >= places
    {
        return Err(Checkpoint(HouseholdMarketCheckpointError::Building));
    }
    if waiting > population || data.len() != size(primary_len, waiting)? {
        return Err(Format);
    }
    let (primary, tail) = r.0.split_at(primary_len);
    let primary = single::decode(primary, places, population, expected_primary)?;
    r = single::Reader(tail);
    let alternate_waiting = r.waiting(waiting)?;
    let alternate_market = r.market()?;
    Ok(HouseholdTwoMarketCheckpoint {
        version,
        primary,
        alternate_building,
        alternate_waiting,
        alternate_market,
    })
}
