//! Reconstruct a reviewed clock prefix from a retained pre-script origin.
//! Finding (or not finding) a receipt in an arbitrary later file is not proof
//! that a command did or did not run. This variant needs the exact origin and
//! the original ordered program; neither of them is discovered automatically.
use super::{
    AtomicClockScriptError, ClockError, ClockReceiptQuery, CommandCheckpoint, CommandOutcome,
    SchedulerSnapshot, atomic_requests, decode, read_published_v2, stage_atomic_script,
    validate_backup_clock,
};
use crate::command_checkpoint::{CheckpointError, CheckpointWriter, ExactReplacement, encode_v2};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum ReviewedScriptError {
    Script(AtomicClockScriptError),
    PrefixOutOfRange,
    OriginIsDestination,
    KeyInOrigin { index: usize },
    Clock(ClockError),
    Storage(CheckpointError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewedScriptMatch {
    Prefix,
    Complete,
    Different,
}

/// A deterministic expectation, not a reservation or historical execution proof.
pub struct ReviewedClockScript {
    origin: PathBuf,
    before_suffix: Vec<u8>,
    final_snapshot: CommandCheckpoint,
    prefix: usize,
    ticks: Vec<u32>,
}

impl ReviewedClockScript {
    pub fn from_origin(
        origin: &Path,
        expected_prefix: usize,
        rows: &[ClockReceiptQuery<'_>],
    ) -> Result<Self, ReviewedScriptError> {
        use ReviewedScriptError as Failure;
        let requests = atomic_requests(rows).map_err(Failure::Script)?;
        if expected_prefix > rows.len() {
            return Err(Failure::PrefixOutOfRange);
        }
        let (original, mut staged) = read_published_v2(origin).map_err(Failure::Storage)?;
        validate_backup_clock(&staged).map_err(Failure::Clock)?;
        for (index, (row, (_, digest))) in rows.iter().zip(&requests).enumerate() {
            if !matches!(staged.receipts.lookup(row.key, *digest), Ok(None)) {
                return Err(Failure::KeyInOrigin { index });
            }
        }
        let mut ticks = Vec::with_capacity(rows.len());
        let mut run = |start: usize, end: usize, staged: &mut CommandCheckpoint| {
            if start == end {
                return Ok(());
            }
            let trace =
                stage_atomic_script(staged, &rows[start..end], requests[start..end].to_vec())
                    .map_err(Failure::Script)?;
            for outcome in trace.outcomes {
                match outcome {
                    CommandOutcome::Applied(n) => ticks.push(n),
                    CommandOutcome::Replayed(_) => {
                        return Err(Failure::Script(AtomicClockScriptError::MixedReceiptHistory));
                    }
                }
            }
            Ok(())
        };
        run(0, expected_prefix, &mut staged)?;
        let before_suffix = if expected_prefix == 0 {
            original
        } else {
            encode_v2(&staged).map_err(Failure::Storage)?
        };
        run(expected_prefix, rows.len(), &mut staged)?;
        let origin = origin
            .canonicalize()
            .map_err(|error| Failure::Storage(error.into()))?;
        Ok(Self {
            origin,
            before_suffix,
            final_snapshot: staged,
            prefix: expected_prefix,
            ticks,
        })
    }

    /// Publish once from the exact declared prefix, or confirm that the
    /// entire expected program is already the current full V2 publication.
    /// No other checkpoint is admitted, even with identical tick counters.
    /// Use a private local directory and the cooperative writer lease.
    pub fn publish(&self, destination: &Path) -> Result<ExactReplacement, ReviewedScriptError> {
        use ReviewedScriptError as Failure;
        let resolved = destination
            .canonicalize()
            .map_err(|e| Failure::Storage(e.into()))?;
        if self.origin == resolved {
            return Err(Failure::OriginIsDestination);
        }
        let mut writer = CheckpointWriter::acquire(destination).map_err(Failure::Storage)?;
        if writer.path() == self.origin {
            return Err(Failure::OriginIsDestination);
        }
        writer
            .replace_exact_or_confirm(&self.before_suffix, &self.final_snapshot)
            .map_err(Failure::Storage)
    }

    /// One read-only observation, never a reservation. The publication
    /// step independently checks the exact bytes under its own lease.
    pub fn inspect(&self, destination: &Path) -> Result<ReviewedScriptMatch, ReviewedScriptError> {
        use ReviewedScriptError as Failure;
        let (live, _) = read_published_v2(destination).map_err(Failure::Storage)?;
        if live == encode_v2(&self.final_snapshot).map_err(Failure::Storage)? {
            Ok(ReviewedScriptMatch::Complete)
        } else if live == self.before_suffix {
            Ok(ReviewedScriptMatch::Prefix)
        } else {
            Ok(ReviewedScriptMatch::Different)
        }
    }

    pub const fn expected_prefix(&self) -> usize {
        self.prefix
    }

    pub fn predicted_ticks_per_row(&self) -> &[u32] {
        &self.ticks
    }

    pub fn predicted_final(&self) -> Result<SchedulerSnapshot, ClockError> {
        Ok(decode(&self.final_snapshot.state)?.snapshot())
    }

    /// The expected bytes after only the declared prefix. The caller still
    /// has to compare against the real publication before any new commands.
    pub fn expected_prefix_bytes(&self) -> &[u8] {
        &self.before_suffix
    }
}
