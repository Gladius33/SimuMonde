//! Bounded renderer-neutral observations. Frames are committed by the
//! caller; storing and reading them neither modifies nor advances the model.
use crate::render_frame::{FRAME_AGENT_LIMIT, FrameError, ObservationFrame};
use std::collections::VecDeque;

pub const MAX_RETAINED_FRAMES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub epoch: u64,
    pub agent_limit: usize,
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
    EpochNotNew,
    NonIncreasingRevision,
    ClockRewind,
    Frame(FrameError),
}

impl From<FrameError> for HistoryError {
    fn from(error: FrameError) -> Self {
        Self::Frame(error)
    }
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
