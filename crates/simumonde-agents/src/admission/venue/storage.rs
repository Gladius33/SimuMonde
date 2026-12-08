//! Bounded CRC-protected file for the independent single-venue owner.
use super::{AdmissionVenue, MAX_VENUE_RESIDENTS, VenueError, VenueSnapshot};
use crate::{admission::Request, occupancy::Rectangle};
use simumonde_core::{
    command_checkpoint::{self, CheckpointError, CommandSession},
    command_receipts::CommandReceipts,
};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMADMV01";
const HEADER_BYTES: usize = 60;
const POSITION_BYTES: usize = 8;
const WAIT_BYTES: usize = 18;

#[derive(Debug)]
pub enum VenueFileError {
    Owner(VenueError),
    Storage(CheckpointError),
    Wire,
    ForeignReceipts,
}

impl From<VenueError> for VenueFileError {
    fn from(error: VenueError) -> Self {
        Self::Owner(error)
    }
}

impl From<CheckpointError> for VenueFileError {
    fn from(error: CheckpointError) -> Self {
        Self::Storage(error)
    }
}

impl AdmissionVenue {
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
        if !record.receipts.is_empty() {
            return Err(VenueFileError::ForeignReceipts);
        }
        decode(&record.state)
    }

    /// The caller serializes operators in a private local directory. Run
    /// the change in memory and only replace the known publication on success.
    pub fn attempt_file(
        path: &Path,
        slot: u32,
        target: [f32; 2],
        now: f64,
    ) -> Result<(Self, bool), VenueFileError> {
        update(path, |venue| venue.attempt(slot, target, now))
    }

    pub fn cancel_wait_file(
        path: &Path,
        slot: u32,
        now: f64,
    ) -> Result<(Self, bool), VenueFileError> {
        update(path, |venue| venue.cancel_wait(slot, now))
    }

    pub fn expire_waits_file(
        path: &Path,
        now: f64,
        ttl: f64,
    ) -> Result<(Self, Vec<u32>), VenueFileError> {
        update(path, |venue| venue.expire_waits(now, ttl))
    }

    pub fn limit_file(path: &Path, limit: Option<u32>) -> Result<Self, VenueFileError> {
        update(path, |venue| venue.set_limit(limit)).map(|(venue, ())| venue)
    }
}

fn update<T>(
    path: &Path,
    apply: impl FnOnce(&mut AdmissionVenue) -> Result<T, VenueError>,
) -> Result<(AdmissionVenue, T), VenueFileError> {
    let mut venue = AdmissionVenue::open_file(path)?;
    let outcome = apply(&mut venue)?;
    command_checkpoint::save(path, &encode(&venue), &CommandReceipts::default())?;
    Ok((venue, outcome))
}

fn encode(venue: &AdmissionVenue) -> Vec<u8> {
    let snapshot = venue.snapshot();
    let mut bytes = Vec::with_capacity(
        HEADER_BYTES
            + POSITION_BYTES * snapshot.positions.len()
            + WAIT_BYTES * snapshot.waiting.len(),
    );
    bytes.extend_from_slice(MAGIC);
    for value in [
        snapshot.rectangle.x,
        snapshot.rectangle.y,
        snapshot.rectangle.width,
        snapshot.rectangle.height,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&snapshot.default_limit.to_le_bytes());
    bytes.extend_from_slice(&snapshot.active_limit.to_le_bytes());
    bytes.extend_from_slice(&snapshot.now.to_le_bytes());
    bytes.extend_from_slice(&(snapshot.positions.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&(snapshot.waiting.len() as u16).to_le_bytes());
    for [x, y] in snapshot.positions {
        bytes.extend_from_slice(&x.to_le_bytes());
        bytes.extend_from_slice(&y.to_le_bytes());
    }
    for waiting in snapshot.waiting {
        bytes.extend_from_slice(&(waiting.id as u16).to_le_bytes());
        bytes.extend_from_slice(&waiting.first.to_le_bytes());
        bytes.extend_from_slice(&waiting.last.to_le_bytes());
    }
    bytes
}

struct Wire<'a>(&'a [u8]);

impl Wire<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], VenueFileError> {
        let (prefix, rest) = self.0.split_first_chunk().ok_or(VenueFileError::Wire)?;
        self.0 = rest;
        Ok(*prefix)
    }
}

fn decode(bytes: &[u8]) -> Result<AdmissionVenue, VenueFileError> {
    let mut wire = Wire(bytes.strip_prefix(MAGIC).ok_or(VenueFileError::Wire)?);
    let rectangle = Rectangle {
        x: f64::from_le_bytes(wire.take()?),
        y: f64::from_le_bytes(wire.take()?),
        width: f64::from_le_bytes(wire.take()?),
        height: f64::from_le_bytes(wire.take()?),
    };
    let default_limit = u32::from_le_bytes(wire.take()?);
    let active_limit = u32::from_le_bytes(wire.take()?);
    let now = f64::from_le_bytes(wire.take()?);
    let count = usize::from(u16::from_le_bytes(wire.take()?));
    let waiting_count = usize::from(u16::from_le_bytes(wire.take()?));
    if !(1..=MAX_VENUE_RESIDENTS).contains(&count)
        || waiting_count > count
        || wire.0.len() != POSITION_BYTES * count + WAIT_BYTES * waiting_count
    {
        return Err(VenueFileError::Wire);
    }
    let mut positions = Vec::with_capacity(count);
    let mut waiting = Vec::with_capacity(waiting_count);
    for _ in 0..count {
        positions.push([
            f32::from_le_bytes(wire.take()?),
            f32::from_le_bytes(wire.take()?),
        ]);
    }
    for _ in 0..waiting_count {
        waiting.push(Request {
            id: u32::from(u16::from_le_bytes(wire.take()?)),
            first: f64::from_le_bytes(wire.take()?),
            last: f64::from_le_bytes(wire.take()?),
        });
    }
    AdmissionVenue::from_snapshot(&VenueSnapshot {
        rectangle,
        default_limit,
        active_limit,
        now,
        positions,
        waiting,
    })
    .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn venue_checkpoint_keeps_wait_order_and_rejects_late_duplicate_or_trailing_bytes() {
        let mut venue = AdmissionVenue::from_snapshot(&VenueSnapshot {
            rectangle: Rectangle {
                x: 10.0,
                y: 10.0,
                width: 10.0,
                height: 10.0,
            },
            default_limit: 1,
            active_limit: 1,
            now: 0.0,
            positions: vec![[15.0, 15.0], [0.0, 15.0], [0.0, 14.0]],
            waiting: vec![],
        })
        .unwrap();
        assert!(!venue.attempt(2, [15.0, 15.0], 1.0).unwrap());
        assert!(!venue.attempt(1, [15.0, 15.0], 2.0).unwrap());
        let before = encode(&venue);
        let mut restored = decode(&before).unwrap();
        assert_eq!(encode(&restored), before);
        assert!(decode(&before[..before.len() - 1]).is_err());
        let mut appended = before.clone();
        appended.push(0);
        assert!(decode(&appended).is_err());
        let mut duplicate = before.clone();
        let second_id = HEADER_BYTES + 3 * POSITION_BYTES + WAIT_BYTES;
        duplicate[second_id..second_id + 2].copy_from_slice(&2u16.to_le_bytes());
        assert!(decode(&duplicate).is_err());
        assert!(venue.attempt(0, [0.0, 15.0], 3.0).unwrap());
        assert!(restored.attempt(0, [0.0, 15.0], 3.0).unwrap());
        assert!(!restored.attempt(1, [15.0, 15.0], 4.0).unwrap());
        assert!(!venue.attempt(1, [15.0, 15.0], 4.0).unwrap());
        assert_eq!(encode(&restored), encode(&venue));
    }
}
