//! Portable restart of retained observations, not the simulation itself.
//! These formats do not authenticate the producer.
use super::{HistoryError, ObservationHistory, View};
use crate::command_checkpoint::{CheckpointError, publish_new_bytes};
use crate::render_frame::{FrameError, ObservationFrame};
use std::io::{self, Read, Write};
use std::path::Path;

const HISTORY_MAGIC: &[u8; 8] = b"SMOHST01";

#[derive(Debug)]
pub enum ArchiveError {
    Io(io::Error),
    Publication(CheckpointError),
    Invalid,
    History(HistoryError),
}

impl From<io::Error> for ArchiveError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
impl From<HistoryError> for ArchiveError {
    fn from(error: HistoryError) -> Self {
        Self::History(error)
    }
}
impl From<FrameError> for ArchiveError {
    fn from(error: FrameError) -> Self {
        Self::History(error.into())
    }
}

impl ObservationHistory {
    /// Export the complete retained suffix, including same-tick revisions.
    pub fn write_archive(&self, mut out: impl Write) -> Result<(), ArchiveError> {
        out.write_all(HISTORY_MAGIC)?;
        write_view(&mut out, self.view)?;
        out.write_all(&[self.retained as u8, self.frames.len() as u8])?;
        for (revision, frame) in &self.frames {
            out.write_all(&revision.to_le_bytes())?;
            frame.write_to(&mut out)?;
        }
        Ok(())
    }

    /// Restore one archive, rejecting out-of-order, excessive or trailing data.
    pub fn read_archive(mut input: impl Read) -> Result<Self, ArchiveError> {
        if &take::<8>(&mut input)? != HISTORY_MAGIC {
            return Err(ArchiveError::Invalid);
        }
        let view = read_view(&mut input)?;
        let [retained, count] = take(&mut input)?;
        if count > retained {
            return Err(ArchiveError::Invalid);
        }
        let mut history = Self::new(view, retained.into())?;
        for _ in 0..count {
            let revision = u64::from_le_bytes(take(&mut input)?);
            let frame = ObservationFrame::read_from(&mut input)?.ok_or(ArchiveError::Invalid)?;
            history.publish(revision, frame)?;
        }
        require_end(&mut input)?;
        Ok(history)
    }
}

fn read_view(input: &mut impl Read) -> Result<View, ArchiveError> {
    Ok(View {
        epoch: u64::from_le_bytes(take(input)?),
        agent_limit: u32::from_le_bytes(take(input)?) as usize,
    })
}

fn write_view(out: &mut impl Write, view: View) -> Result<(), ArchiveError> {
    out.write_all(&view.epoch.to_le_bytes())?;
    out.write_all(&(view.agent_limit as u32).to_le_bytes())?;
    Ok(())
}

fn take<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn require_end(input: &mut impl Read) -> Result<(), ArchiveError> {
    loop {
        match input.read(&mut [0]) {
            Ok(0) => return Ok(()),
            Ok(_) => return Err(ArchiveError::Invalid),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
}

use super::{
    FullReason, ObservationCursor, ObservationReplica, ObservationUpdate, ReplicaError, same_frame,
};

const REPLICA_MAGIC: &[u8; 8] = b"SMORPL01";

#[derive(Debug)]
pub enum ResumeError {
    History(HistoryError),
    Replica(ReplicaError),
    UnretainedBase,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ResumeOutcome {
    Empty,
    Unchanged,
    Sparse,
    Full(FullReason),
}

impl ObservationReplica {
    /// Save a populated receiver state for a later independent process.
    pub fn write_snapshot(&self, mut out: impl Write) -> Result<(), ArchiveError> {
        let (cursor, frame) = self.current().ok_or(ArchiveError::Invalid)?;
        out.write_all(REPLICA_MAGIC)?;
        write_view(&mut out, cursor.view)?;
        out.write_all(&cursor.revision.to_le_bytes())?;
        frame.write_to(out)?;
        Ok(())
    }

    /// Publish one complete bounded snapshot without replacing any path.
    /// The caller selects the destination in a trusted local directory.
    pub fn publish_snapshot(&self, destination: &Path) -> Result<(), ArchiveError> {
        let mut bytes = Vec::new();
        self.write_snapshot(&mut bytes)?;
        publish_new_bytes(destination, &bytes).map_err(ArchiveError::Publication)
    }

    /// Restore a complete receiver state, with no trailing or invalid data.
    pub fn read_snapshot(mut input: impl Read) -> Result<Self, ArchiveError> {
        if &take::<8>(&mut input)? != REPLICA_MAGIC {
            return Err(ArchiveError::Invalid);
        }
        let view = read_view(&mut input)?;
        let revision = u64::from_le_bytes(take(&mut input)?);
        let frame = ObservationFrame::read_from(&mut input)?.ok_or(ArchiveError::Invalid)?;
        require_end(&mut input)?;
        let mut replica = Self::default();
        replica
            .apply(ObservationUpdate::Full {
                next: ObservationCursor { view, revision },
                frame: &frame,
                reason: FullReason::FirstRead,
            })
            .map_err(|_| ArchiveError::Invalid)?;
        Ok(replica)
    }

    /// Resume only when the exact baseline is still retained in the same
    /// authoritative view. A dense change can still require a whole frame.
    /// No replacement is made on an evicted, missing or foreign baseline.
    pub fn resume_retained(
        &mut self,
        history: &ObservationHistory,
    ) -> Result<ResumeOutcome, ResumeError> {
        let (cursor, _) = self.current().ok_or(ResumeError::UnretainedBase)?;
        if history.retained(cursor).is_none() {
            return Err(ResumeError::UnretainedBase);
        }
        self.resume_from(history)
    }

    /// Catch up from the authoritative history. Check exact retained base
    /// content even when the response is dense or the cursor already current.
    /// If retention expired, only a full replacement may resume.
    pub fn resume_from(
        &mut self,
        history: &ObservationHistory,
    ) -> Result<ResumeOutcome, ResumeError> {
        let present = self.current();
        if let Some((cursor, frame)) = present
            && let Some(authoritative) = history.retained(cursor)
            && !same_frame(frame, authoritative)
        {
            return Err(ResumeError::Replica(ReplicaError::BadBase));
        }
        let Some(update) = history
            .update_since(present.map(|(cursor, _)| cursor))
            .map_err(ResumeError::History)?
        else {
            return Ok(ResumeOutcome::Empty);
        };
        let outcome = match &update {
            ObservationUpdate::Unchanged(_) => ResumeOutcome::Unchanged,
            ObservationUpdate::Sparse { .. } => ResumeOutcome::Sparse,
            ObservationUpdate::Full { reason, .. } => ResumeOutcome::Full(*reason),
        };
        self.apply(update).map_err(ResumeError::Replica)?;
        Ok(outcome)
    }
}
