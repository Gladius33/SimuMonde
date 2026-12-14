//! File-backed owner for the isolated historical game service queue.
//! Supply and candidate eligibility are inputs, not persisted service policy.
use super::{
    ClinicCandidate, ClinicError, ClinicQueue, ClinicReport, MAX_SERVICE_SNAPSHOT_SLOTS,
    ServiceWait, ServiceWaitSnapshot, valid_observation_time,
};
use simumonde_core::{
    command_checkpoint::{
        self, CheckpointChange, CheckpointError, CheckpointUpdateError, CheckpointWriter,
        CommandSession,
    },
    command_receipts::CommandReceipts,
};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMCLQ001";
const HEADER_BYTES: usize = 28;
const ROW_BYTES: usize = 10;
const MAX_TOKENS: usize = 1_000_000;
pub const MAX_SERVICE_FRAMES: usize = 128;
pub const MAX_SCRIPT_CANDIDATES: usize = 32_768;

#[derive(Debug, Clone)]
pub struct LegacyServiceFrame {
    pub now: f64,
    pub tick: u64,
    pub supply: usize,
    pub candidates: Vec<ClinicCandidate>,
}

#[derive(Debug)]
pub enum ServiceScheduleError {
    Frontier,
    BatchLimit,
    IncomparableInputs,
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
#[derive(Clone)]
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

    /// Execute a bounded script entirely on a staged copy. A late invalid
    /// frame publishes neither earlier queue changes nor any partial report.
    pub fn advance_sequence(
        &mut self,
        frames: &[LegacyServiceFrame],
    ) -> Result<Vec<ClinicReport>, ServiceScheduleError> {
        if frames.is_empty()
            || frames.len() > MAX_SERVICE_FRAMES
            || frames
                .iter()
                .try_fold(0usize, |total, frame| {
                    total
                        .checked_add(frame.candidates.len())
                        .filter(|sum| *sum <= MAX_SCRIPT_CANDIDATES)
                })
                .is_none()
        {
            return Err(ServiceScheduleError::BatchLimit);
        }
        let mut staged = self.clone();
        let mut reports = Vec::with_capacity(frames.len());
        for frame in frames {
            reports.push(staged.advance(frame.now, frame.tick, frame.supply, &frame.candidates)?);
        }
        *self = staged;
        Ok(reports)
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

    /// Reopen and advance under the shared cooperative write lease. The
    /// checkpoint and application are checked by the same native owner.
    pub fn advance_published(
        path: &Path,
        now: f64,
        tick: u64,
        supply: usize,
        candidates: &[ClinicCandidate],
    ) -> Result<(Self, ClinicReport), ServiceScheduleError> {
        Self::update_published(path, |schedule| {
            schedule.advance(now, tick, supply, candidates)
        })
    }

    fn update_published<R>(
        path: &Path,
        apply: impl FnOnce(&mut Self) -> Result<R, ServiceScheduleError>,
    ) -> Result<(Self, R), ServiceScheduleError> {
        let mut writer = CheckpointWriter::acquire(path)?;
        writer
            .update(|record| {
                if !record.receipts.is_empty() {
                    return Err(ServiceScheduleError::ForeignReceipts);
                }
                let mut queue = Self::decode(&record.state)?;
                let report = apply(&mut queue)?;
                record.state = queue.encode()?;
                Ok(CheckpointChange::Replace((queue, report)))
            })
            .map_err(|error| match error {
                CheckpointUpdateError::Checkpoint(error) => ServiceScheduleError::Storage(error),
                CheckpointUpdateError::Apply(error) => error,
            })
    }

    /// Reopen a checked timeline and evaluate a complete alternative in memory.
    /// No state is written, including on an invalid final frame.
    pub fn preview_sequence(
        path: &Path,
        frames: &[LegacyServiceFrame],
    ) -> Result<(Self, Vec<ClinicReport>), ServiceScheduleError> {
        let mut schedule = Self::open(path)?;
        let reports = schedule.advance_sequence(frames)?;
        Ok((schedule, reports))
    }

    /// Compare supply plans on the same initial cut and the exact same
    /// arrival schedule. This is read-only and never returns a partial pair.
    pub fn compare_supply_sequences(
        path: &Path,
        left: &[LegacyServiceFrame],
        right: &[LegacyServiceFrame],
    ) -> Result<[(Self, Vec<ClinicReport>); 2], ServiceScheduleError> {
        if left.len() != right.len()
            || left.is_empty()
            || left.len() > MAX_SERVICE_FRAMES
            || left.iter().zip(right).any(|(a, b)| {
                a.tick != b.tick
                    || a.now.to_bits() != b.now.to_bits()
                    || a.candidates.len() != b.candidates.len()
                    || a.candidates.len() > MAX_SERVICE_SNAPSHOT_SLOTS
                    || a.candidates
                        .iter()
                        .zip(&b.candidates)
                        .any(|(x, y)| x.slot != y.slot || x.health != y.health)
            })
        {
            return Err(ServiceScheduleError::IncomparableInputs);
        }
        let mut a = Self::open(path)?;
        let mut b = a.clone();
        let a_reports = a.advance_sequence(left)?;
        let b_reports = b.advance_sequence(right)?;
        Ok([(a, a_reports), (b, b_reports)])
    }

    /// Fork the accepted alternative to a fresh destination, never replace the
    /// authoritative source or an existing file. The source cut is the one
    /// read at the beginning, not a lease on a later update by another writer.
    pub fn fork_sequence(
        source: &Path,
        destination: &Path,
        frames: &[LegacyServiceFrame],
    ) -> Result<(Self, Vec<ClinicReport>), ServiceScheduleError> {
        let (schedule, reports) = Self::preview_sequence(source, frames)?;
        schedule.create(destination)?;
        Ok((schedule, reports))
    }

    /// One external publication after the entire script succeeds. A
    /// rejected frame leaves the committed bytes untouched.
    pub fn advance_sequence_published(
        path: &Path,
        frames: &[LegacyServiceFrame],
    ) -> Result<(Self, Vec<ClinicReport>), ServiceScheduleError> {
        let (schedule, reports) = Self::preview_sequence(path, frames)?;
        command_checkpoint::save(path, &schedule.encode()?, &CommandReceipts::default())?;
        Ok((schedule, reports))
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
            .as_chunks::<ROW_BYTES>()
            .0
            .iter()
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
    fn legacy_queue_batches_commit_together_and_discard_all_results_on_late_rejection() {
        let mut schedule = LegacyServiceSchedule::new(4, 10.0, 0).unwrap();
        let candidates = [0, 1, 2].map(|slot| ClinicCandidate { slot, health: 40 });
        let start = LegacyServiceFrame {
            now: 10.0,
            tick: 0,
            supply: 0,
            candidates: candidates.to_vec(),
        };
        let success = LegacyServiceFrame {
            now: 11.0,
            tick: 1,
            supply: 1,
            candidates: candidates[1..].to_vec(),
        };
        let rejected = LegacyServiceFrame {
            now: 12.0,
            tick: 2,
            supply: 1,
            candidates: vec![candidates[1]; 2],
        };
        let stored = schedule.encode().unwrap();
        assert!(
            schedule
                .advance_sequence(&[start.clone(), success.clone(), rejected])
                .is_err()
        );
        assert_eq!(schedule.encode().unwrap(), stored);
        assert!(schedule.advance_sequence(&[]).is_err());
        assert_eq!(schedule.encode().unwrap(), stored);
        let mut direct = schedule.clone();
        let expected = [
            direct
                .advance(start.now, start.tick, start.supply, &start.candidates)
                .unwrap(),
            direct
                .advance(
                    success.now,
                    success.tick,
                    success.supply,
                    &success.candidates,
                )
                .unwrap(),
        ];
        assert_eq!(
            schedule.advance_sequence(&[start, success]).unwrap(),
            expected
        );
        assert_eq!(schedule.encode().unwrap(), direct.encode().unwrap());
        assert_eq!(expected[1].abandoned, 1);
    }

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
