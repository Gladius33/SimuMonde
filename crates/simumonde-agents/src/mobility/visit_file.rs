//! Bounded on-disk scheduled household-visit checkpoint. Builds on the
//! existing navigation wire format instead of duplicating its codec.

use super::{
    HOUSEHOLD_VISIT_CHECKPOINT_VERSION, HouseholdVisitCheckpoint, HouseholdVisitError,
    HouseholdVisitRow, MobilityWorld,
};
use crate::mobility::NavigationFileError;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

use super::super::navigation_checkpoint::file as navigation_file;

const MAGIC: &[u8; 8] = b"SMVISD01";
const HEADER_BYTES: usize = MAGIC.len() + 2 + 8 + 8 + 4 + 4 + 4 + 4;
const VISIT_ROW_BYTES: usize = 4 + 8 + 1 + 4 + 8 + 1;

#[derive(Debug)]
pub enum HouseholdVisitFileError {
    Storage(command_checkpoint::CheckpointError),
    Format,
    TooLarge,
    UnexpectedReceipts,
    Navigation(NavigationFileError),
    Visit(HouseholdVisitError),
}

impl MobilityWorld {
    /// Save a typed household continuation in the bounded atomic checkpoint
    /// container. Only navigation and the scheduled visit slice are included.
    pub fn save_household_visit_file(&self, path: &Path) -> Result<(), HouseholdVisitFileError> {
        let checkpoint = self.household_visit_checkpoint();
        let data = encode(&checkpoint)?;
        command_checkpoint::save(path, &data, &CommandReceipts::default())
            .map_err(HouseholdVisitFileError::Storage)
    }

    /// Reopen into a matching world, validating both disk sections and then
    /// restoring them together. External eligibility and services are omitted
    /// as with the typed checkpoint; this is not a full World save.
    pub fn recover_household_visit_file(
        &mut self,
        path: &Path,
    ) -> Result<(), HouseholdVisitFileError> {
        let data = command_checkpoint::load(path).map_err(HouseholdVisitFileError::Storage)?;
        if !data.receipts.is_empty() {
            return Err(HouseholdVisitFileError::UnexpectedReceipts);
        }
        let checkpoint = decode(
            &data.state,
            self.mobility().occupancy().configured_places().len(),
            self.mobility().population().count(),
        )?;
        self.restore_household_visit_checkpoint(&checkpoint)
            .map_err(HouseholdVisitFileError::Visit)
    }
}

fn expected_size(
    navigation: usize,
    bonds: usize,
    visits: usize,
) -> Result<usize, HouseholdVisitFileError> {
    visits
        .checked_mul(VISIT_ROW_BYTES)
        .and_then(|len| len.checked_add(HEADER_BYTES))
        .and_then(|len| len.checked_add(bonds))
        .and_then(|len| len.checked_add(navigation))
        .filter(|&len| len <= command_checkpoint::STATE_LIMIT)
        .ok_or(HouseholdVisitFileError::TooLarge)
}

// V1: little-endian header then navigation V1 bytes, bond bytes and fixed
// rows (ID, home x/y, whole social, fractional social, deadline, activity).
fn encode(checkpoint: &HouseholdVisitCheckpoint) -> Result<Vec<u8>, HouseholdVisitFileError> {
    let bonds = checkpoint.household_bonds.len();
    let visits = checkpoint.visits.len();
    expected_size(0, bonds, visits)?;
    let navigation = navigation_file::encode(&checkpoint.navigation)
        .map_err(HouseholdVisitFileError::Navigation)?;
    let total = expected_size(navigation.len(), bonds, visits)?;
    let mut buffer = Vec::with_capacity(total);
    buffer.extend_from_slice(MAGIC);
    buffer.extend_from_slice(&checkpoint.version.to_le_bytes());
    buffer.extend_from_slice(&checkpoint.captured_tick.to_le_bytes());
    buffer.extend_from_slice(&checkpoint.captured_time.to_le_bytes());
    buffer.extend_from_slice(&checkpoint.decision_rng.to_le_bytes());
    buffer.extend_from_slice(&(navigation.len() as u32).to_le_bytes());
    buffer.extend_from_slice(&(bonds as u32).to_le_bytes());
    buffer.extend_from_slice(&(visits as u32).to_le_bytes());
    buffer.extend_from_slice(&navigation);
    buffer.extend_from_slice(&checkpoint.household_bonds);
    for row in &checkpoint.visits {
        buffer.extend_from_slice(&row.id.to_le_bytes());
        for pos in row.home {
            buffer.extend_from_slice(&pos.to_le_bytes());
        }
        buffer.push(row.social);
        buffer.extend_from_slice(&row.social_remainder.to_le_bytes());
        buffer.extend_from_slice(&row.next_decision.to_le_bytes());
        buffer.push(row.activity);
    }
    Ok(buffer)
}

fn decode(
    data: &[u8],
    places: usize,
    population: usize,
) -> Result<HouseholdVisitCheckpoint, HouseholdVisitFileError> {
    use HouseholdVisitFileError::{Format, Navigation, Visit};
    let mut reader = Reader(data.strip_prefix(MAGIC).ok_or(Format)?);
    let version = u16::from_le_bytes(reader.read()?);
    if version != HOUSEHOLD_VISIT_CHECKPOINT_VERSION {
        return Err(Visit(HouseholdVisitError::Version));
    }
    let captured_tick = u64::from_le_bytes(reader.read()?);
    let captured_time = f64::from_le_bytes(reader.read()?);
    let decision_rng = reader.u32()?;
    let navigation_len = reader.u32()? as usize;
    let bond_count = reader.u32()? as usize;
    let visit_count = reader.u32()? as usize;
    if visit_count != population {
        return Err(Visit(HouseholdVisitError::Population));
    }
    if bond_count != population.div_ceil(2) {
        return Err(Visit(HouseholdVisitError::Bond));
    }
    if data.len() != expected_size(navigation_len, bond_count, visit_count)? {
        return Err(Format);
    }

    // Structural lengths and trusted receiving bounds are verified before
    // either codec allocates. The typed restore validates both sections.
    let (navigation_bytes, rest) = reader.0.split_at(navigation_len);
    let (bonds, rows) = rest.split_at(bond_count);
    let navigation =
        navigation_file::decode(navigation_bytes, places, population).map_err(Navigation)?;
    let mut reader = Reader(rows);
    let mut visits = Vec::with_capacity(visit_count);
    for _ in 0..visit_count {
        visits.push(HouseholdVisitRow {
            id: reader.u32()?,
            home: [
                f32::from_le_bytes(reader.read()?),
                f32::from_le_bytes(reader.read()?),
            ],
            social: reader.read::<1>()?[0],
            social_remainder: f32::from_le_bytes(reader.read()?),
            next_decision: f64::from_le_bytes(reader.read()?),
            activity: reader.read::<1>()?[0],
        });
    }
    Ok(HouseholdVisitCheckpoint {
        version,
        navigation,
        captured_tick,
        captured_time,
        decision_rng,
        household_bonds: bonds.to_vec(),
        visits,
    })
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn read<const N: usize>(&mut self) -> Result<[u8; N], HouseholdVisitFileError> {
        let (prefix, rest) = self
            .0
            .split_first_chunk()
            .ok_or(HouseholdVisitFileError::Format)?;
        self.0 = rest;
        Ok(*prefix)
    }

    fn u32(&mut self) -> Result<u32, HouseholdVisitFileError> {
        Ok(u32::from_le_bytes(self.read()?))
    }
}
