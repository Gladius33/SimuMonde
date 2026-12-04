//! File-backed owner for the isolated historical game service queue.
//! Supply and candidate eligibility are inputs, not persisted service policy.
use super::{
    ClinicCandidate, ClinicError, ClinicQueue, ClinicReport, MAX_SERVICE_SNAPSHOT_SLOTS,
    ServiceWait, ServiceWaitSnapshot, valid_observation_time,
};
use simumonde_core::{
    command_checkpoint::{self, CheckpointError, CommandSession},
    command_receipts::CommandReceipts,
};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMCLQ001";
const HEADER_BYTES: usize = 28;
const ROW_BYTES: usize = 10;
const MAX_TOKENS: usize = 1_000_000;

#[derive(Debug)]
pub enum ServiceScheduleError {
    Frontier,
    Queue(ClinicError),
    Wire,
    ForeignReceipts,
    Storage(CheckpointError),
}

impl From<ClinicError> for ServiceScheduleError {
    fn from(error: ClinicError) -> Self {
        Self::Queue(error)
    }
}

impl From<CheckpointError> for ServiceScheduleError {
    fn from(error: CheckpointError) -> Self {
        Self::Storage(error)
    }
}

/// A scoped timeline. It does not own populations, routes, inventory,
/// domain behavior, or a full historical World state.
pub struct LegacyServiceSchedule {
    queue: ClinicQueue,
    capacity: usize,
    now: f64,
    tick: u64,
}

impl LegacyServiceSchedule {
    pub fn new(capacity: usize, now: f64, tick: u64) -> Result<Self, ServiceScheduleError> {
        if !(1..=MAX_SERVICE_SNAPSHOT_SLOTS).contains(&capacity) || !valid_observation_time(now) {
            return Err(ServiceScheduleError::Frontier);
        }
        Ok(Self {
            queue: ClinicQueue::default(),
            capacity,
            now,
            tick,
        })
    }

    /// Reconstruct only the typed queue cut explicitly supplied by a caller.
    /// No source format, inventory, routes, or candidate scores are implied.
    pub fn from_snapshot(
        snapshot: &ServiceWaitSnapshot,
        tick: u64,
    ) -> Result<Self, ServiceScheduleError> {
        let mut schedule = Self::new(snapshot.capacity, snapshot.observed_at, tick)?;
        schedule.queue.restore(snapshot)?;
        Ok(schedule)
    }

    pub fn snapshot(&self) -> Result<ServiceWaitSnapshot, ServiceScheduleError> {
        self.queue
            .snapshot(self.now, self.capacity)
            .map_err(Into::into)
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// The caller sets both nondecreasing coordinates (replayed observations
    /// at the same time dispense no tokens). The owner uses the original
    /// queue's ordering and finite progress budget, without changing rules.
    pub fn advance(
        &mut self,
        now: f64,
        tick: u64,
        supply: usize,
        candidates: &[ClinicCandidate],
    ) -> Result<ClinicReport, ServiceScheduleError> {
        if !valid_observation_time(now)
            || now < self.now
            || tick < self.tick
            || supply > MAX_TOKENS
            || candidates.len() > self.capacity
        {
            return Err(ServiceScheduleError::Frontier);
        }
        let report = self
            .queue
            .serve(now, self.now, tick, self.capacity, supply, candidates)?;
        self.now = now;
        self.tick = tick;
        Ok(report)
    }

    /// Require a fresh published path. Readers currently accept only the
    /// checked native envelope and this exact typed format.
    pub fn create(&self, path: &Path) -> Result<(), ServiceScheduleError> {
        CommandSession::create_published(path, self.encode()?)?;
        Ok(())
    }

    pub fn open(path: &Path) -> Result<Self, ServiceScheduleError> {
        let (_, record) = command_checkpoint::read_published_v2(path)?;
        if !record.receipts.is_empty() {
            return Err(ServiceScheduleError::ForeignReceipts);
        }
        Self::decode(&record.state)
    }

    /// Reopen the authoritative state, run one accepted frame in memory,
    /// then atomically replace it. The caller serializes operators on a
    /// private quiescent directory. No multi-writer/power-loss guarantee.
    pub fn advance_published(
        path: &Path,
        now: f64,
        tick: u64,
        supply: usize,
        candidates: &[ClinicCandidate],
    ) -> Result<(Self, ClinicReport), ServiceScheduleError> {
        let mut schedule = Self::open(path)?;
        let report = schedule.advance(now, tick, supply, candidates)?;
        command_checkpoint::save(path, &schedule.encode()?, &CommandReceipts::default())?;
        Ok((schedule, report))
    }

    fn encode(&self) -> Result<Vec<u8>, ServiceScheduleError> {
        let snapshot = self.snapshot()?;
        let mut bytes = Vec::with_capacity(HEADER_BYTES + ROW_BYTES * snapshot.waiting.len());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&(snapshot.capacity as u16).to_le_bytes());
        bytes.extend_from_slice(&(snapshot.waiting.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&self.tick.to_le_bytes());
        bytes.extend_from_slice(&snapshot.observed_at.to_le_bytes());
        for wait in snapshot.waiting {
            bytes.extend_from_slice(&(wait.slot as u16).to_le_bytes());
            bytes.extend_from_slice(&wait.since.to_le_bytes());
        }
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, ServiceScheduleError> {
        let wire = ServiceScheduleError::Wire;
        if bytes.len() < HEADER_BYTES || &bytes[..MAGIC.len()] != MAGIC {
            return Err(wire);
        }
        let capacity = usize::from(u16::from_le_bytes(bytes[8..10].try_into().unwrap()));
        let count = usize::from(u16::from_le_bytes(bytes[10..12].try_into().unwrap()));
        let tick = u64::from_le_bytes(bytes[12..20].try_into().unwrap());
        let now = f64::from_le_bytes(bytes[20..28].try_into().unwrap());
        if !(1..=MAX_SERVICE_SNAPSHOT_SLOTS).contains(&capacity)
            || count > capacity
            || bytes.len() != HEADER_BYTES + count * ROW_BYTES
        {
            return Err(wire);
        }
        let waiting = bytes[HEADER_BYTES..]
            .chunks_exact(ROW_BYTES)
            .map(|row| ServiceWait {
                slot: usize::from(u16::from_le_bytes(row[..2].try_into().unwrap())),
                since: f64::from_le_bytes(row[2..].try_into().unwrap()),
            })
            .collect();
        Self::from_snapshot(
            &ServiceWaitSnapshot {
                observed_at: now,
                capacity,
                waiting,
            },
            tick,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supplied_service_cut_retains_exact_age_and_rejects_noncanonical_entries() {
        let row = ServiceWait {
            slot: 2,
            since: 7.25,
        };
        let snapshot = ServiceWaitSnapshot {
            observed_at: 11.25,
            capacity: 3,
            waiting: vec![row],
        };
        let mut restored = LegacyServiceSchedule::from_snapshot(&snapshot, 19).unwrap();
        assert_eq!(restored.tick(), 19);
        assert_eq!(restored.snapshot().unwrap(), snapshot);
        for bad in [
            ServiceWaitSnapshot {
                observed_at: 7.0,
                ..snapshot.clone()
            },
            ServiceWaitSnapshot {
                capacity: 2,
                ..snapshot.clone()
            },
            ServiceWaitSnapshot {
                waiting: vec![row, row],
                ..snapshot.clone()
            },
        ] {
            assert!(LegacyServiceSchedule::from_snapshot(&bad, 19).is_err());
        }
        let continued = restored
            .advance(
                11.25,
                19,
                0,
                &[ClinicCandidate {
                    slot: 2,
                    health: 40,
                }],
            )
            .unwrap();
        assert_eq!(continued, ClinicReport::default());
        let next = restored.advance(11.5, 20, 1, &[]).unwrap();
        assert_eq!((next.abandoned, next.abandoned_seconds), (1, 4.25));
    }

    #[test]
    fn bounded_legacy_service_checkpoint_reopens_exactly_and_rejects_bad_frames() {
        let candidates = [0, 1, 3].map(|slot| ClinicCandidate { slot, health: 40 });
        let mut moving = LegacyServiceSchedule::new(4, 28800.0, 0).unwrap();
        moving.advance(28800.0, 0, 0, &candidates).unwrap();
        let pinned = moving.encode().unwrap();
        let mut reopened = LegacyServiceSchedule::decode(&pinned).unwrap();
        assert_eq!(reopened.encode().unwrap(), pinned);
        for bad in [
            reopened.advance(28799.0, 0, 1, &candidates),
            reopened.advance(28801.0, 1, MAX_TOKENS + 1, &candidates),
            reopened.advance(28801.0, 1, 1, &[candidates[1]; 2]),
            reopened.advance(-0.0, 1, 1, &candidates),
        ] {
            assert!(bad.is_err());
            assert_eq!(reopened.encode().unwrap(), pinned);
        }
        assert!(LegacyServiceSchedule::decode(&pinned[..pinned.len() - 1]).is_err());
        let mut corrupt = pinned.clone();
        corrupt[HEADER_BYTES + ROW_BYTES..HEADER_BYTES + ROW_BYTES + 2]
            .copy_from_slice(&0u16.to_le_bytes());
        assert!(LegacyServiceSchedule::decode(&corrupt).is_err());
        assert_eq!(
            moving.advance(28801.0, 1, 1, &candidates[1..]).unwrap(),
            reopened.advance(28801.0, 1, 1, &candidates[1..]).unwrap()
        );
        assert_eq!(moving.encode().unwrap(), reopened.encode().unwrap());
    }
}
