//! Bounded on-disk scheduled household-visit checkpoint. Builds on the
//! existing navigation wire format instead of duplicating its codec.

use super::{
    HOUSEHOLD_PLAYBACK_VERSION, HOUSEHOLD_VISIT_CHECKPOINT_VERSION, HouseholdVisitCheckpoint,
    HouseholdVisitError, HouseholdVisitRow, IndependentRestMeter,
    MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS, MobilityWorld, REST_ENERGY_VERSION, valid_saved_playback,
};
use crate::{
    mobility::{NavigationFileError, ScheduleError, Weather},
    road::RoadNetwork,
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

use super::super::navigation_checkpoint::file as navigation_file;

const LEGACY_MAGIC: &[u8; 8] = b"SMVISD01";
const MAGIC: &[u8; 8] = b"SMVISD02";
const REST_MAGIC: &[u8; 8] = b"SMVISD03";
const PLAYBACK_MAGIC: &[u8; 8] = b"SMVISD04";
const REST_ROW_BYTES: usize = 1 + 4;
const LEGACY_HEADER_BYTES: usize = MAGIC.len() + 2 + 8 + 8 + 4 + 4 + 4 + 4;
const HEADER_BYTES: usize = LEGACY_HEADER_BYTES + 1;
const PLAYBACK_HEADER_BYTES: usize = HEADER_BYTES + 8 + 1;
const VISIT_ROW_BYTES: usize = 4 + 8 + 1 + 4 + 8 + 1;

#[derive(Debug)]
pub enum HouseholdVisitFileError {
    Storage(command_checkpoint::CheckpointError),
    Format,
    TooLarge,
    UnexpectedReceipts,
    PublicationMismatch,
    Weather,
    Navigation(NavigationFileError),
    World(ScheduleError),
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

    /// Create a new scheduled visit file without replacing an existing path.
    pub fn create_household_visit_file(&self, path: &Path) -> Result<(), HouseholdVisitFileError> {
        let data = encode(&self.household_visit_checkpoint())?;
        command_checkpoint::CommandSession::create_published(path, data)
            .map(|_| ())
            .map_err(HouseholdVisitFileError::Storage)
    }

    /// Reopen into a matching world, validating both disk sections and then
    /// restoring them together. V1 files contain no weather and explicitly
    /// restore clear; unknown V2 labels are invalid. External eligibility
    /// and services are omitted
    /// as with the typed checkpoint; this is not a full World save.
    pub fn recover_household_visit_file(
        &mut self,
        path: &Path,
    ) -> Result<(), HouseholdVisitFileError> {
        let state = load_visit_state(path)?;
        let checkpoint = decode(
            &state,
            self.mobility().occupancy().configured_places().len(),
            self.mobility().population().count(),
        )?;
        self.restore_household_visit_checkpoint(&checkpoint)
            .map_err(HouseholdVisitFileError::Visit)
    }
    /// Open the independent ordinary social profile without a caller-supplied
    /// population count. This profile admits 2–32 stable residents and
    /// has no configured admission buildings. The trusted decoder and
    /// typed restore still validate both layouts and all identities.
    pub fn open_independent_household_visit_file(
        path: &Path,
    ) -> Result<Self, HouseholdVisitFileError> {
        let record = command_checkpoint::load_published(path)?;
        independent_world(without_receipts(&record)?)
    }

    /// Open on the explicitly selected historical Base geometry. The
    /// checkpoint's configured buildings must match the canonical layout;
    /// arbitrary rectangles and ordinary zero-building files are refused.
    pub fn open_base_household_visit_file(path: &Path) -> Result<Self, HouseholdVisitFileError> {
        let record = command_checkpoint::load_published(path)?;
        base_world(without_receipts(&record)?)
    }

    /// Check the exact published Base file and one explicit stage without
    /// writing, returning only their compatibility and authoritative path.
    pub fn inspect_base_household_recovery(
        committed: &Path,
        staging: &Path,
    ) -> Result<command_checkpoint::TypedRecoveryInspection, HouseholdVisitFileError> {
        command_checkpoint::inspect_validated_recovery(committed, staging, |record| {
            without_receipts(record).and_then(base_world).is_ok()
        })
        .map_err(HouseholdVisitFileError::Storage)
    }

    /// Copy the exact published Base household bytes to a new path only
    /// after validating the canonical profile, with no replay or promotion.
    pub fn backup_base_household_visit_file(
        source: &Path,
        destination: &Path,
    ) -> Result<(), HouseholdVisitFileError> {
        command_checkpoint::backup_validated(source, destination, |record| {
            base_world(without_receipts(record)?).map(drop)
        })
    }

    /// Verify that a known published Base path contains exactly this
    /// checkpoint, including the canonical envelope and empty receipt set.
    /// No path is created or modified. A staging file is never accepted.
    /// A match does not assert provenance or power-loss durability.
    pub fn verify_base_household_publication(
        &self,
        published: &Path,
    ) -> Result<(), HouseholdVisitFileError> {
        let state = encode(&self.household_visit_checkpoint())?;
        // Never allow an independent or alternate-layout owner to issue a
        // Base result even if the caller supplied an exact matching file.
        base_world(&state)?;
        let expected = command_checkpoint::encode_v2(&command_checkpoint::CommandCheckpoint {
            state,
            receipts: CommandReceipts::default(),
        })?;
        let (actual, _) = command_checkpoint::read_published_v2(published)?;
        if actual != expected {
            return Err(HouseholdVisitFileError::PublicationMismatch);
        }
        Ok(())
    }

    /// Re-encode an explicitly supplied old native V1 envelope as a freshly
    /// validated current independent household checkpoint. The old format
    /// has no checksum. This does not read a World JSON or make the legacy
    /// checkpoint authentic. Neither the old path nor an existing output
    /// is changed. Old inner household V1 state restores clear weather.
    pub fn upgrade_independent_household_checkpoint_v1(
        source: &Path,
        destination: &Path,
    ) -> Result<(), HouseholdVisitFileError> {
        let record = command_checkpoint::load_published_v1(source)?;
        let world = independent_world(without_receipts(&record)?)?;
        world.create_household_visit_file(destination)
    }

    /// Classify the exact committed file and one explicit orphan candidate
    /// using the same profile rules as a standalone reopen. Even a usable
    /// staging file is never treated as authority, promoted, or removed.
    pub fn inspect_independent_household_recovery(
        committed: &Path,
        staging: &Path,
    ) -> Result<command_checkpoint::TypedRecoveryInspection, HouseholdVisitFileError> {
        command_checkpoint::inspect_validated_recovery(committed, staging, |record| {
            without_receipts(record).and_then(independent_world).is_ok()
        })
        .map_err(HouseholdVisitFileError::Storage)
    }

    /// Copy the exact CRC-checked published household checkpoint to a new
    /// path only after the standalone profile can reopen it. The caller
    /// identifies the committed file in a private, quiescent directory.
    /// No orphan promotion, pathname authenticity, or power-loss guarantee.
    pub fn backup_independent_household_visit_file(
        source: &Path,
        destination: &Path,
    ) -> Result<(), HouseholdVisitFileError> {
        command_checkpoint::backup_validated(source, destination, |record| {
            independent_world(without_receipts(record)?).map(drop)
        })
    }
}

impl From<command_checkpoint::CheckpointError> for HouseholdVisitFileError {
    fn from(error: command_checkpoint::CheckpointError) -> Self {
        Self::Storage(error)
    }
}

fn independent_world(state: &[u8]) -> Result<MobilityWorld, HouseholdVisitFileError> {
    let checkpoint = decode_with_population(state, 0, PopulationBound::Independent)?;
    let mut world = MobilityWorld::new(checkpoint.visits.len(), 1, RoadNetwork::default(), &[])
        .map_err(HouseholdVisitFileError::World)?;
    world
        .restore_household_visit_checkpoint(&checkpoint)
        .map_err(HouseholdVisitFileError::Visit)?;
    Ok(world)
}

fn base_world(state: &[u8]) -> Result<MobilityWorld, HouseholdVisitFileError> {
    use crate::mobility::geography::HistoricalLayout;
    let layout = HistoricalLayout::Base;
    let places = layout
        .places()
        .iter()
        .filter(|p| p.default_capacity.is_some())
        .count();
    let checkpoint = decode_with_population(state, places, PopulationBound::Independent)?;
    let mut world = layout
        .create_world(checkpoint.visits.len(), 1)
        .map_err(HouseholdVisitFileError::World)?;
    world
        .restore_household_visit_checkpoint(&checkpoint)
        .map_err(HouseholdVisitFileError::Visit)?;
    Ok(world)
}

fn without_receipts(
    record: &command_checkpoint::CommandCheckpoint,
) -> Result<&[u8], HouseholdVisitFileError> {
    if !record.receipts.is_empty() {
        return Err(HouseholdVisitFileError::UnexpectedReceipts);
    }
    Ok(&record.state)
}

fn load_visit_state(path: &Path) -> Result<Vec<u8>, HouseholdVisitFileError> {
    let record = command_checkpoint::load(path).map_err(HouseholdVisitFileError::Storage)?;
    without_receipts(&record)?;
    Ok(record.state)
}

fn expected_size(
    header: usize,
    navigation: usize,
    bonds: usize,
    visits: usize,
    rest_energy: bool,
) -> Result<usize, HouseholdVisitFileError> {
    let row_bytes = VISIT_ROW_BYTES + if rest_energy { REST_ROW_BYTES } else { 0 };
    visits
        .checked_mul(row_bytes)
        .and_then(|len| len.checked_add(header))
        .and_then(|len| len.checked_add(bonds))
        .and_then(|len| len.checked_add(navigation))
        .filter(|&len| len <= command_checkpoint::STATE_LIMIT)
        .ok_or(HouseholdVisitFileError::TooLarge)
}

// V2 appends a weather code to the little-endian V1 header before
// navigation bytes, bond bytes and fixed rows. V3 optionally follows them
// with one explicit energy/remainder pair per row. Zero is clear, one cloudy,
// two rain. The navigation format is unchanged.
pub(in crate::mobility) fn encode(
    checkpoint: &HouseholdVisitCheckpoint,
) -> Result<Vec<u8>, HouseholdVisitFileError> {
    let bonds = checkpoint.household_bonds.len();
    let visits = checkpoint.visits.len();
    let rest = checkpoint.rest_energy.as_ref();
    if rest
        .is_some_and(|meters| meters.len() != visits || meters.iter().any(|meter| !meter.valid()))
    {
        return Err(HouseholdVisitFileError::Format);
    }
    let rate = checkpoint.saved_playback_rate;
    let (magic, header) = match (checkpoint.version, rate, rest.is_some()) {
        (HOUSEHOLD_VISIT_CHECKPOINT_VERSION, None, false) => (MAGIC, HEADER_BYTES),
        (REST_ENERGY_VERSION, None, true) => (REST_MAGIC, HEADER_BYTES),
        (HOUSEHOLD_PLAYBACK_VERSION, Some(rate), _) if valid_saved_playback(rate) => {
            (PLAYBACK_MAGIC, PLAYBACK_HEADER_BYTES)
        }
        _ => return Err(HouseholdVisitFileError::Format),
    };
    expected_size(header, 0, bonds, visits, rest.is_some())?;
    let navigation = navigation_file::encode(&checkpoint.navigation)
        .map_err(HouseholdVisitFileError::Navigation)?;
    let total = expected_size(header, navigation.len(), bonds, visits, rest.is_some())?;
    let mut buffer = Vec::with_capacity(total);
    buffer.extend_from_slice(magic);
    buffer.extend_from_slice(&checkpoint.version.to_le_bytes());
    buffer.extend_from_slice(&checkpoint.captured_tick.to_le_bytes());
    buffer.extend_from_slice(&checkpoint.captured_time.to_le_bytes());
    buffer.extend_from_slice(&checkpoint.decision_rng.to_le_bytes());
    buffer.extend_from_slice(&(navigation.len() as u32).to_le_bytes());
    buffer.extend_from_slice(&(bonds as u32).to_le_bytes());
    buffer.extend_from_slice(&(visits as u32).to_le_bytes());
    buffer.push(match checkpoint.weather {
        Weather::Clear => 0,
        Weather::Cloudy => 1,
        Weather::Rain => 2,
    });
    if let Some(rate) = rate {
        buffer.extend_from_slice(&rate.to_le_bytes());
        buffer.push(u8::from(rest.is_some()));
    }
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
    if let Some(meters) = rest {
        for meter in meters {
            buffer.push(meter.energy);
            buffer.extend_from_slice(&meter.remainder.to_le_bytes());
        }
    }
    Ok(buffer)
}

pub(in crate::mobility) fn decode(
    data: &[u8],
    places: usize,
    population: usize,
) -> Result<HouseholdVisitCheckpoint, HouseholdVisitFileError> {
    decode_with_population(data, places, PopulationBound::Exact(population))
}

enum PopulationBound {
    Exact(usize),
    Independent,
}

fn decode_with_population(
    data: &[u8],
    places: usize,
    population: PopulationBound,
) -> Result<HouseholdVisitCheckpoint, HouseholdVisitFileError> {
    use HouseholdVisitFileError::{Format, Navigation, Visit};
    let (body, expected_version, header) = if let Some(body) = data.strip_prefix(PLAYBACK_MAGIC) {
        (body, HOUSEHOLD_PLAYBACK_VERSION, PLAYBACK_HEADER_BYTES)
    } else if let Some(body) = data.strip_prefix(REST_MAGIC) {
        (body, REST_ENERGY_VERSION, HEADER_BYTES)
    } else if let Some(body) = data.strip_prefix(MAGIC) {
        (body, HOUSEHOLD_VISIT_CHECKPOINT_VERSION, HEADER_BYTES)
    } else {
        (
            data.strip_prefix(LEGACY_MAGIC).ok_or(Format)?,
            1,
            LEGACY_HEADER_BYTES,
        )
    };
    let mut reader = Reader(body);
    let version = u16::from_le_bytes(reader.read()?);
    if version != expected_version {
        return Err(Visit(HouseholdVisitError::Version));
    }
    let captured_tick = u64::from_le_bytes(reader.read()?);
    let captured_time = f64::from_le_bytes(reader.read()?);
    let decision_rng = reader.u32()?;
    let navigation_len = reader.u32()? as usize;
    let bond_count = reader.u32()? as usize;
    let visit_count = reader.u32()? as usize;
    let weather = if version == 1 {
        Weather::Clear
    } else {
        match reader.read::<1>()?[0] {
            0 => Weather::Clear,
            1 => Weather::Cloudy,
            2 => Weather::Rain,
            _ => return Err(HouseholdVisitFileError::Weather),
        }
    };
    let (saved_playback_rate, has_rest) = if version == HOUSEHOLD_PLAYBACK_VERSION {
        if !matches!(population, PopulationBound::Independent) {
            return Err(Visit(HouseholdVisitError::Version));
        }
        let rate = f64::from_le_bytes(reader.read()?);
        if !valid_saved_playback(rate) {
            return Err(Visit(HouseholdVisitError::Version));
        }
        let has_rest = match reader.read::<1>()?[0] {
            0 => false,
            1 => true,
            _ => return Err(Format),
        };
        (Some(rate), has_rest)
    } else {
        (None, version == REST_ENERGY_VERSION)
    };
    if has_rest
        && (!matches!(population, PopulationBound::Independent) || cfg!(feature = "physiology"))
    {
        return Err(Visit(HouseholdVisitError::Version));
    }
    let population = match population {
        PopulationBound::Exact(count) if visit_count == count => count,
        PopulationBound::Independent
            if (2..=MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS).contains(&visit_count) =>
        {
            visit_count
        }
        _ => return Err(Visit(HouseholdVisitError::Population)),
    };
    if bond_count != population.div_ceil(2) {
        return Err(Visit(HouseholdVisitError::Bond));
    }
    if data.len() != expected_size(header, navigation_len, bond_count, visit_count, has_rest)? {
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
    let rest_energy = if has_rest {
        let mut meters = Vec::with_capacity(visit_count);
        for _ in 0..visit_count {
            let meter = IndependentRestMeter {
                energy: reader.read::<1>()?[0],
                remainder: f32::from_le_bytes(reader.read()?),
            };
            if !meter.valid() {
                return Err(Format);
            }
            meters.push(meter);
        }
        Some(meters)
    } else {
        None
    };
    Ok(HouseholdVisitCheckpoint {
        version: if saved_playback_rate.is_some() {
            HOUSEHOLD_PLAYBACK_VERSION
        } else if has_rest {
            REST_ENERGY_VERSION
        } else {
            HOUSEHOLD_VISIT_CHECKPOINT_VERSION
        },
        navigation,
        captured_tick,
        captured_time,
        weather,
        decision_rng,
        household_bonds: bonds.to_vec(),
        visits,
        rest_energy,
        saved_playback_rate,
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
