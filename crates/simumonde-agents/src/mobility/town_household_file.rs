//! Native little-endian town slice: one dual-market payload and ordered
//! workplace bindings. The CRC envelope belongs to the core storage owner.

use std::path::Path;

use super::super::market_visit_checkpoint::two_market_file;
use super::{
    HOUSEHOLD_TOWN_CHECKPOINT_VERSION, HouseholdEmploymentRow, HouseholdTownCheckpoint,
    HouseholdTownError,
};
use crate::food_queue::FoodAid;
use crate::mobility::{HouseholdMarketFileError, HouseholdMarketOutlet, MobilityWorld};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};

const LEGACY_MAGIC: &[u8; 8] = b"SMTOWN01";
const EMPLOYMENT_MAGIC: &[u8; 8] = b"SMTOWN02";
const MAGIC: &[u8; 8] = b"SMTOWN03";
const HEADER_SIZE: usize = MAGIC.len() + 2 + 8;
const UNASSIGNED: u32 = u32::MAX;

#[derive(Debug)]
pub enum HouseholdTownFileError {
    Storage(command_checkpoint::CheckpointError),
    Markets(HouseholdMarketFileError),
    Town(HouseholdTownError),
    UnexpectedReceipts,
    TooLarge,
    Format,
}

impl MobilityWorld {
    /// Atomically save the scheduled workplace/dual-market town slice.
    /// The common clock, household wallets and aid are serialized only once.
    /// This does not save external inputs, payroll, journals or historical World.
    pub fn save_household_town_file(
        &self,
        path: &Path,
        workplaces: &[Option<usize>],
        outlets: &[HouseholdMarketOutlet<'_>; 2],
        aid: &FoodAid,
    ) -> Result<(), HouseholdTownFileError> {
        let saved = self
            .household_town_checkpoint(workplaces, outlets, aid)
            .map_err(HouseholdTownFileError::Town)?;
        let bytes = encode(&saved)?;
        command_checkpoint::save(path, &bytes, &CommandReceipts::default())
            .map_err(HouseholdTownFileError::Storage)
    }

    /// Reopen into matching receiving layout/population and ordered outlets.
    /// Both sections validate before publication. Returns the workplace binding
    /// vector for the next combined household-town tick.
    pub fn recover_household_town_file(
        &mut self,
        path: &Path,
        outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut FoodAid,
    ) -> Result<Vec<Option<usize>>, HouseholdTownFileError> {
        self.recover_household_town_file_inner(path, outlets, aid, None)
    }

    /// Explicitly provide preserved employer data when migrating an employed
    /// V1 town. Ordinary V1 recovery does not guess the missing identities.
    pub fn recover_legacy_household_town_file(
        &mut self,
        path: &Path,
        outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut FoodAid,
        employment: &[HouseholdEmploymentRow],
    ) -> Result<Vec<Option<usize>>, HouseholdTownFileError> {
        self.recover_household_town_file_inner(path, outlets, aid, Some(employment))
    }

    fn recover_household_town_file_inner(
        &mut self,
        path: &Path,
        outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut FoodAid,
        legacy: Option<&[HouseholdEmploymentRow]>,
    ) -> Result<Vec<Option<usize>>, HouseholdTownFileError> {
        let data = command_checkpoint::load(path).map_err(HouseholdTownFileError::Storage)?;
        if !data.receipts.is_empty() {
            return Err(HouseholdTownFileError::UnexpectedReceipts);
        }
        let bindings = [outlets[0].building, outlets[1].building];
        let saved = decode(
            &data.state,
            self.mobility().occupancy().configured_places().len(),
            self.mobility().population().count(),
            bindings,
        )?;
        self.restore_household_town_with_employment(outlets, aid, &saved, legacy)
            .map_err(HouseholdTownFileError::Town)
    }
}

fn size(nested: usize, workplaces: usize, version: u16) -> Result<usize, HouseholdTownFileError> {
    workplaces
        .checked_mul(
            size_of::<u32>() + if version >= 2 { 5 } else { 0 } + if version >= 3 { 4 } else { 0 },
        )
        .and_then(|n| n.checked_add(HEADER_SIZE))
        .and_then(|n| n.checked_add(nested))
        .filter(|&n| n <= command_checkpoint::STATE_LIMIT)
        .ok_or(HouseholdTownFileError::TooLarge)
}

pub(super) fn encode(saved: &HouseholdTownCheckpoint) -> Result<Vec<u8>, HouseholdTownFileError> {
    let employment = saved
        .employment
        .as_deref()
        .filter(|rows| rows.len() == saved.workplaces.len())
        .ok_or(HouseholdTownFileError::Town(
            HouseholdTownError::MissingEmployment,
        ))?;
    let work = saved
        .work_residuals
        .as_deref()
        .filter(|rows| rows.len() == saved.workplaces.len())
        .ok_or(HouseholdTownFileError::Town(
            HouseholdTownError::WorkResidual(saved.workplaces.len()),
        ))?;
    size(0, saved.workplaces.len(), saved.version)?;
    let nested =
        two_market_file::encode(&saved.markets).map_err(HouseholdTownFileError::Markets)?;
    let len = size(nested.len(), saved.workplaces.len(), saved.version)?;
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&saved.version.to_le_bytes());
    out.extend_from_slice(&(nested.len() as u32).to_le_bytes());
    out.extend_from_slice(&(saved.workplaces.len() as u32).to_le_bytes());
    out.extend_from_slice(&nested);
    for &binding in &saved.workplaces {
        let code = match binding {
            Some(index) => u32::try_from(index)
                .ok()
                .filter(|&code| code != UNASSIGNED)
                .ok_or(HouseholdTownFileError::TooLarge)?,
            None => UNASSIGNED,
        };
        out.extend_from_slice(&code.to_le_bytes());
    }
    for row in employment {
        out.extend_from_slice(&row.id.to_le_bytes());
        out.push(row.employer);
    }
    for &seconds in work {
        out.extend_from_slice(&seconds.to_le_bytes());
    }
    Ok(out)
}

pub(super) fn decode(
    data: &[u8],
    places: usize,
    population: usize,
    outlets: [usize; 2],
) -> Result<HouseholdTownCheckpoint, HouseholdTownFileError> {
    use HouseholdTownFileError::{Format, Markets, Town};
    let (mut body, expected) = if let Some(body) = data.strip_prefix(MAGIC) {
        (body, HOUSEHOLD_TOWN_CHECKPOINT_VERSION)
    } else if let Some(body) = data.strip_prefix(EMPLOYMENT_MAGIC) {
        (body, 2)
    } else {
        (data.strip_prefix(LEGACY_MAGIC).ok_or(Format)?, 1)
    };
    let version = u16::from_le_bytes(read(&mut body)?);
    if version != expected {
        return Err(Town(HouseholdTownError::Version));
    }
    let nested_len = u32::from_le_bytes(read(&mut body)?) as usize;
    let count = u32::from_le_bytes(read(&mut body)?) as usize;
    if count != population || data.len() != size(nested_len, count, version)? {
        return Err(Format);
    }
    let (nested, mut tail) = body.split_at(nested_len);
    let mut workplaces = Vec::with_capacity(count);
    for _ in 0..count {
        let code = u32::from_le_bytes(read(&mut tail)?);
        if code == UNASSIGNED {
            workplaces.push(None);
        } else if (code as usize) < places {
            workplaces.push(Some(code as usize));
        } else {
            return Err(Town(HouseholdTownError::Workplaces));
        }
    }
    let employment = if version == 1 {
        None
    } else {
        let mut rows = Vec::with_capacity(count);
        for _ in 0..count {
            let id = u32::from_le_bytes(read(&mut tail)?);
            let [employer] = read(&mut tail)?;
            rows.push(HouseholdEmploymentRow { id, employer });
        }
        Some(rows)
    };
    let work_residuals = if version >= 3 {
        let mut rows = Vec::with_capacity(count);
        for _ in 0..count {
            rows.push(f32::from_le_bytes(read(&mut tail)?));
        }
        Some(rows)
    } else {
        None
    };
    let markets = two_market_file::decode(nested, places, population, outlets).map_err(Markets)?;
    Ok(HouseholdTownCheckpoint {
        version,
        markets,
        workplaces,
        employment,
        work_residuals,
    })
}

fn read<const N: usize>(data: &mut &[u8]) -> Result<[u8; N], HouseholdTownFileError> {
    let (value, rest) = data
        .split_first_chunk()
        .ok_or(HouseholdTownFileError::Format)?;
    *data = rest;
    Ok(*value)
}
