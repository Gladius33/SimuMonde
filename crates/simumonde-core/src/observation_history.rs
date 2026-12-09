//! Bounded renderer-neutral observations. Frames are committed by the
//! caller; storing and reading them neither modifies nor advances the model.
use crate::observation_delta::SparseObservation;
use crate::render_frame::{ClockedObservation, FRAME_AGENT_LIMIT, FrameError, ObservationFrame};
use std::collections::VecDeque;

pub const MAX_RETAINED_FRAMES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub epoch: u64,
    pub agent_limit: usize,
}

impl View {
    /// Scope a headless projection to one producer generation and phase.
    /// Use a larger generation when restarting on an unrelated owner or
    /// switching phase/limit. The identifiers are not authentication.
    pub fn clocked(generation: u32, phase: u32, agent_limit: usize) -> Result<Self, HistoryError> {
        if generation == 0 || phase == 0 {
            return Err(HistoryError::InvalidView);
        }
        let view = Self {
            epoch: (u64::from(generation) << 32) | u64::from(phase),
            agent_limit,
        };
        ObservationHistory::check_view(view)?;
        Ok(view)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservationCursor {
    pub view: View,
    pub revision: u64,
}

#[derive(Debug)]
pub enum HistoryError {
    InvalidView,
    InvalidRetention,
    UnrelatedClockedPhase,
    RevisionOverflow,
    EpochNotNew,
    NonIncreasingRevision,
    ClockRewind,
    FutureRevision,
    Frame(FrameError),
}

impl From<FrameError> for HistoryError {
    fn from(error: FrameError) -> Self {
        Self::Frame(error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullReason {
    FirstRead,
    ChangedView,
    UnknownRevision,
    DenseChange,
}

pub enum ObservationUpdate<'a> {
    Unchanged(ObservationCursor),
    Full {
        next: ObservationCursor,
        frame: &'a ObservationFrame,
        reason: FullReason,
    },
    Sparse {
        base: ObservationCursor,
        next: ObservationCursor,
        change: SparseObservation<'a>,
    },
}

pub struct ObservationHistory {
    retained: usize,
    view: View,
    frames: VecDeque<(u64, ObservationFrame)>,
}

impl ObservationHistory {
    pub fn new(view: View, retained: usize) -> Result<Self, HistoryError> {
        Self::check_view(view)?;
        if !(1..=MAX_RETAINED_FRAMES).contains(&retained) {
            return Err(HistoryError::InvalidRetention);
        }
        Ok(Self {
            retained,
            view,
            frames: VecDeque::with_capacity(retained),
        })
    }

    fn check_view(view: View) -> Result<(), HistoryError> {
        if view.epoch == 0 || !(1..=FRAME_AGENT_LIMIT).contains(&view.agent_limit) {
            return Err(HistoryError::InvalidView);
        }
        Ok(())
    }

    /// The caller must allocate a strictly newer epoch, including when
    /// changing the viewer limit. Revisions and model time may then restart.
    pub fn reset(&mut self, view: View) -> Result<(), HistoryError> {
        Self::check_view(view)?;
        if view.epoch <= self.view.epoch {
            return Err(HistoryError::EpochNotNew);
        }
        self.view = view;
        self.frames.clear();
        Ok(())
    }

    /// Publish an independently committed frame. Failure leaves the previous
    /// history unchanged. A same-tick revision may contain different rows.
    pub fn publish(
        &mut self,
        revision: u64,
        frame: ObservationFrame,
    ) -> Result<ObservationCursor, HistoryError> {
        frame.validate()?;
        if frame.agents.len() > self.view.agent_limit {
            return Err(FrameError::TooManyAgents.into());
        }
        if revision == 0 || self.frames.back().is_some_and(|(r, _)| revision <= *r) {
            return Err(HistoryError::NonIncreasingRevision);
        }
        if self.frames.back().is_some_and(|(_, prev)| {
            frame.tick < prev.tick || frame.time_seconds < prev.time_seconds
        }) {
            return Err(HistoryError::ClockRewind);
        }
        if self.frames.len() == self.retained {
            self.frames.pop_front();
        }
        self.frames.push_back((revision, frame));
        Ok(ObservationCursor {
            view: self.view,
            revision,
        })
    }

    /// Include a committed owner's frozen observation without assigning a
    /// replacement clock or revision. The history reserves cursor zero;
    /// owner revision zero maps to cursor one, checked without wrapping.
    pub fn publish_clocked(
        &mut self,
        generation: u32,
        observation: ClockedObservation,
    ) -> Result<ObservationCursor, HistoryError> {
        let expected = View::clocked(generation, observation.phase_id, self.view.agent_limit)?;
        if self.view != expected {
            return Err(HistoryError::UnrelatedClockedPhase);
        }
        let revision = observation
            .revision
            .checked_add(1)
            .ok_or(HistoryError::RevisionOverflow)?;
        self.publish(revision, observation.frame)
    }

    pub fn latest(&self) -> Option<(ObservationCursor, &ObservationFrame)> {
        self.frames.back().map(|(revision, frame)| {
            (
                ObservationCursor {
                    view: self.view,
                    revision: *revision,
                },
                frame,
            )
        })
    }

    /// Select a restart frame or sparse update by identity and a deterministic
    /// logical row-cost model. This is not a claim about transport size.
    pub fn update_since(
        &self,
        after: Option<ObservationCursor>,
    ) -> Result<Option<ObservationUpdate<'_>>, HistoryError> {
        let Some((next, frame)) = self.latest() else {
            return Ok(None);
        };
        let full = |reason| {
            Ok(Some(ObservationUpdate::Full {
                next,
                frame,
                reason,
            }))
        };
        let Some(base) = after else {
            return full(FullReason::FirstRead);
        };
        if base.view != next.view {
            return full(FullReason::ChangedView);
        }
        if base.revision > next.revision {
            return Err(HistoryError::FutureRevision);
        }
        if base == next {
            return Ok(Some(ObservationUpdate::Unchanged(next)));
        }
        let Some(prior) = self.retained(base) else {
            return full(FullReason::UnknownRevision);
        };
        let change = SparseObservation::between(prior, frame)?;
        if change.upserted().len() + change.removed().len() >= frame.agents.len() {
            return full(FullReason::DenseChange);
        }
        Ok(Some(ObservationUpdate::Sparse { base, next, change }))
    }

    pub fn retained(&self, cursor: ObservationCursor) -> Option<&ObservationFrame> {
        if cursor.view != self.view {
            return None;
        }
        self.frames
            .iter()
            .find(|(rev, _)| *rev == cursor.revision)
            .map(|(_, frame)| frame)
    }
}

/// Receiver-owned observation state. A sparse update is accepted only from
/// the exact retained source, not a cursor reused for different content.
#[derive(Default)]
pub struct ObservationReplica {
    current: Option<(ObservationCursor, ObservationFrame)>,
}

#[derive(Debug)]
pub enum ReplicaError {
    BadBase,
    InvalidTransition,
    Frame(FrameError),
}

impl ObservationReplica {
    pub fn current(&self) -> Option<(ObservationCursor, &ObservationFrame)> {
        self.current
            .as_ref()
            .map(|(cursor, frame)| (*cursor, frame))
    }

    /// Return whether the visible state was replaced. An invalid update
    /// leaves the prior state unchanged. This is not producer authentication.
    pub fn apply(&mut self, update: ObservationUpdate<'_>) -> Result<bool, ReplicaError> {
        let (next, candidate) = match update {
            ObservationUpdate::Unchanged(cursor) => {
                if self.current().is_some_and(|(present, _)| present == cursor) {
                    return Ok(false);
                }
                return Err(ReplicaError::BadBase);
            }
            ObservationUpdate::Full { next, frame, .. } => (next, frame.clone()),
            ObservationUpdate::Sparse { base, next, change } => {
                let (present, frame) = self.current().ok_or(ReplicaError::BadBase)?;
                if present != base || !same_frame(frame, change.source()) {
                    return Err(ReplicaError::BadBase);
                }
                if base.view != next.view || base.revision >= next.revision {
                    return Err(ReplicaError::InvalidTransition);
                }
                (next, change.rebuild().map_err(ReplicaError::Frame)?)
            }
        };
        candidate.validate().map_err(ReplicaError::Frame)?;
        if ObservationHistory::check_view(next.view).is_err()
            || next.revision == 0
            || candidate.agents.len() > next.view.agent_limit
        {
            return Err(ReplicaError::InvalidTransition);
        }
        if let Some((present, frame)) = self.current() {
            if present == next {
                return same_frame(frame, &candidate)
                    .then_some(false)
                    .ok_or(ReplicaError::InvalidTransition);
            }
            if next.view.epoch < present.view.epoch
                || (next.view.epoch == present.view.epoch
                    && (next.view != present.view
                        || next.revision < present.revision
                        || candidate.tick < frame.tick
                        || candidate.time_seconds < frame.time_seconds))
            {
                return Err(ReplicaError::InvalidTransition);
            }
        }
        self.current = Some((next, candidate));
        Ok(true)
    }
}

fn same_frame(a: &ObservationFrame, b: &ObservationFrame) -> bool {
    a.tick == b.tick
        && a.time_seconds.to_bits() == b.time_seconds.to_bits()
        && a.agents.len() == b.agents.len()
        && a.agents
            .iter()
            .zip(&b.agents)
            .all(|(left, right)| crate::observation_delta::same_row(left, right))
}

mod archive;
pub use archive::{ArchiveError, ResumeError, ResumeOutcome};
