//! A separate checkpoint schema, never an implicit single-venue upgrade.
use super::{AdmissionMap, MAX_ADMISSION_PLACES, MapSnapshot, PlaceSnapshot};
use crate::{
    admission::{
        Request,
        venue::{MAX_VENUE_RESIDENTS, VenueError, storage::VenueFileError},
    },
    occupancy::{CapacityChange, Rectangle},
};
use simumonde_core::command_checkpoint::{
    self, CheckpointChange, CheckpointUpdateError, CheckpointWriter, CommandCheckpoint,
    CommandSession, TypedRecoveryInspection,
};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMADMM01";
const HEADER_BYTES: usize = MAGIC.len() + 12;
const PLACE_BYTES: usize = 42;
const WAIT_BYTES: usize = 18;
const POSITION_BYTES: usize = 8;
const MAX_PAYLOAD: usize = HEADER_BYTES
    + MAX_ADMISSION_PLACES * (PLACE_BYTES + MAX_VENUE_RESIDENTS * WAIT_BYTES)
    + MAX_VENUE_RESIDENTS * POSITION_BYTES;

impl AdmissionMap {
    /// Verify the exact payload can be reopened in memory, without any filesystem access.
    pub fn verified_seed_payload_len(&self) -> Result<usize, VenueFileError> {
        let bytes = encode(self);
        let reopened = decode(&bytes)?;
        if encode(&reopened) != bytes {
            return Err(VenueFileError::Wire);
        }
        Ok(bytes.len())
    }

    pub fn create_file(&self, path: &Path) -> Result<(), VenueFileError> {
        CommandSession::create_published(path, encode(self))?;
        Ok(())
    }

    pub fn open_file(path: &Path) -> Result<Self, VenueFileError> {
        let (_, record) = command_checkpoint::read_published_v2(path)?;
        validated(&record)
    }

    /// Classify one explicit stage against the map schema without
    /// selecting or writing anything, even when a stage looks valid.
    pub fn inspect_recovery(
        committed: &Path,
        staging: &Path,
    ) -> Result<TypedRecoveryInspection, VenueFileError> {
        Ok(command_checkpoint::inspect_validated_recovery(
            committed,
            staging,
            |record| validated(record).is_ok(),
        )?)
    }

    /// Back up the exact typed-validated publication to an unused path.
    /// No state is re-encoded and the source is never advanced.
    pub fn backup(source: &Path, destination: &Path) -> Result<(), VenueFileError> {
        command_checkpoint::backup_validated(source, destination, |record| {
            validated(record).map(|_| ())
        })
    }

    /// Check two ordinary published maps in a private, quiescent
    /// directory and compare their exact verified file bytes.
    pub fn exact_publications_match(left: &Path, right: &Path) -> Result<bool, VenueFileError> {
        let (left, left_record) = command_checkpoint::read_published_v2(left)?;
        validated(&left_record)?;
        let (right, right_record) = command_checkpoint::read_published_v2(right)?;
        validated(&right_record)?;
        Ok(left == right)
    }

    /// Cooperating operators share a nonblocking private-directory lease.
    /// A valid staged update replaces one atomically published map, not a
    /// sequence of separate single-place files.
    pub fn attempt_file(
        path: &Path,
        slot: u32,
        point: [f32; 2],
        now: f64,
    ) -> Result<(Self, bool), VenueFileError> {
        change(path, |map| map.attempt(slot, point, now))
    }

    pub fn limits_file(path: &Path, changes: &[CapacityChange]) -> Result<Self, VenueFileError> {
        change(path, |map| map.change_limits(changes)).map(|(map, ())| map)
    }

    pub fn cancel_waits_file(
        path: &Path,
        slot: u32,
        now: f64,
    ) -> Result<(Self, Vec<usize>), VenueFileError> {
        change(path, |map| map.cancel_waits(slot, now))
    }

    pub fn expire_waits_file(
        path: &Path,
        now: f64,
        ttl: f64,
    ) -> Result<(Self, Vec<(usize, u32)>), VenueFileError> {
        change(path, |map| map.expire_waits(now, ttl))
    }
}

fn validated(record: &CommandCheckpoint) -> Result<AdmissionMap, VenueFileError> {
    if !record.receipts.is_empty() {
        return Err(VenueFileError::ForeignReceipts);
    }
    decode(&record.state)
}

fn change<T>(
    path: &Path,
    operation: impl FnOnce(&mut AdmissionMap) -> Result<T, VenueError>,
) -> Result<(AdmissionMap, T), VenueFileError> {
    let mut writer = CheckpointWriter::acquire(path)?;
    writer
        .update(|record| {
            let mut map = validated(record)?;
            let result = operation(&mut map).map_err(VenueFileError::from)?;
            record.state = encode(&map);
            Ok(CheckpointChange::Replace((map, result)))
        })
        .map_err(|error| match error {
            CheckpointUpdateError::Checkpoint(error) => VenueFileError::from(error),
            CheckpointUpdateError::Apply(error) => error,
        })
}

pub(super) fn encode(map: &AdmissionMap) -> Vec<u8> {
    let snapshot = map.snapshot();
    let mut raw = Vec::new();
    raw.extend_from_slice(MAGIC);
    raw.extend_from_slice(&snapshot.now.to_le_bytes());
    raw.extend_from_slice(&(snapshot.positions.len() as u16).to_le_bytes());
    raw.extend_from_slice(&(snapshot.places.len() as u16).to_le_bytes());
    for [x, y] in snapshot.positions {
        raw.extend_from_slice(&x.to_le_bytes());
        raw.extend_from_slice(&y.to_le_bytes());
    }
    for place in snapshot.places {
        let r = place.rectangle;
        for value in [r.x, r.y, r.width, r.height] {
            raw.extend_from_slice(&value.to_le_bytes());
        }
        raw.extend_from_slice(&place.default_limit.to_le_bytes());
        raw.extend_from_slice(&place.active_limit.to_le_bytes());
        raw.extend_from_slice(&(place.waiting.len() as u16).to_le_bytes());
        for item in place.waiting {
            raw.extend_from_slice(&(item.id as u16).to_le_bytes());
            raw.extend_from_slice(&item.first.to_le_bytes());
            raw.extend_from_slice(&item.last.to_le_bytes());
        }
    }
    raw
}

struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], VenueFileError> {
        let (prefix, rest) = self.0.split_first_chunk().ok_or(VenueFileError::Wire)?;
        self.0 = rest;
        Ok(*prefix)
    }
}

pub(super) fn decode(bytes: &[u8]) -> Result<AdmissionMap, VenueFileError> {
    if bytes.len() > MAX_PAYLOAD {
        return Err(VenueFileError::Wire);
    }
    let mut raw = Cursor(bytes.strip_prefix(MAGIC).ok_or(VenueFileError::Wire)?);
    let now = f64::from_le_bytes(raw.take()?);
    let residents = usize::from(u16::from_le_bytes(raw.take()?));
    let places = usize::from(u16::from_le_bytes(raw.take()?));
    if !(1..=MAX_VENUE_RESIDENTS).contains(&residents)
        || !(1..=MAX_ADMISSION_PLACES).contains(&places)
        || raw.0.len() < POSITION_BYTES * residents + PLACE_BYTES * places
    {
        return Err(VenueFileError::Wire);
    }
    let mut snapshot = MapSnapshot {
        now,
        positions: Vec::with_capacity(residents),
        places: Vec::with_capacity(places),
    };
    for _ in 0..residents {
        snapshot.positions.push([
            f32::from_le_bytes(raw.take()?),
            f32::from_le_bytes(raw.take()?),
        ]);
    }
    for remaining in (0..places).rev() {
        let rectangle = Rectangle {
            x: f64::from_le_bytes(raw.take()?),
            y: f64::from_le_bytes(raw.take()?),
            width: f64::from_le_bytes(raw.take()?),
            height: f64::from_le_bytes(raw.take()?),
        };
        let default_limit = u32::from_le_bytes(raw.take()?);
        let active_limit = u32::from_le_bytes(raw.take()?);
        let waiting_count = usize::from(u16::from_le_bytes(raw.take()?));
        if waiting_count > residents
            || raw.0.len() < WAIT_BYTES * waiting_count + PLACE_BYTES * remaining
        {
            return Err(VenueFileError::Wire);
        }
        let mut waiting = Vec::with_capacity(waiting_count);
        for _ in 0..waiting_count {
            waiting.push(Request {
                id: u32::from(u16::from_le_bytes(raw.take()?)),
                first: f64::from_le_bytes(raw.take()?),
                last: f64::from_le_bytes(raw.take()?),
            });
        }
        snapshot.places.push(PlaceSnapshot {
            rectangle,
            default_limit,
            active_limit,
            waiting,
        });
    }
    if !raw.0.is_empty() {
        return Err(VenueFileError::Wire);
    }
    Ok(AdmissionMap::from_snapshot(&snapshot)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admission::venue::map::tests::initial;

    #[test]
    fn neutral_map_checkpoint_has_canonical_two_place_shape_and_refuses_bad_frames() {
        let mut map = AdmissionMap::from_snapshot(&initial()).unwrap();
        assert!(!map.attempt(1, [45.0, 15.0], 1.0).unwrap());
        assert!(!map.attempt(1, [45.0, 15.0], 2.0).unwrap());
        let raw = encode(&map);
        assert_eq!(
            raw.len(),
            HEADER_BYTES + POSITION_BYTES * 5 + PLACE_BYTES * 2 + WAIT_BYTES * 2,
        );
        let rebuilt = decode(&raw).unwrap();
        assert_eq!(rebuilt.waiting_places(1).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(rebuilt.snapshot().places[0].waiting[0].last, 2.0);
        assert_eq!(encode(&rebuilt), raw);
        for cut in 0..raw.len() {
            assert!(decode(&raw[..cut]).is_err());
        }
        let mut foreign = raw.clone();
        foreign[..8].copy_from_slice(b"SMADMV01");
        assert!(decode(&foreign).is_err());
        foreign = raw.clone();
        foreign[18..20].copy_from_slice(&17u16.to_le_bytes());
        assert!(decode(&foreign).is_err());
        foreign = raw.clone();
        foreign.extend_from_slice(b"trailing");
        assert!(decode(&foreign).is_err());
        let early_wait = HEADER_BYTES + POSITION_BYTES * 5 + PLACE_BYTES;
        foreign = raw.clone();
        foreign[early_wait..early_wait + 2].copy_from_slice(&0u16.to_le_bytes());
        assert!(decode(&foreign).is_err()); // slot 0 is inside place 0
    }
}
