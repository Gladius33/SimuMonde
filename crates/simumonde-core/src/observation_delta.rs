//! Sparse observations over two committed renderer-neutral frames.
//! The caller owns stream identity (e.g. epoch, revision and viewer limit).
use crate::render_frame::{FrameError, ObservationFrame, ObservedAgent};

/// A delta bound to its borrowed source frame, not a save or a model command.
pub struct SparseObservation<'a> {
    base: &'a ObservationFrame,
    tick: u64,
    time_seconds: f64,
    remove: Vec<u32>,
    upsert: Vec<ObservedAgent>,
}

impl<'a> SparseObservation<'a> {
    /// Diff valid observations without changing either frame. Equal ticks are
    /// valid: visibility and flags can change without advancing model time.
    pub fn between(
        base: &'a ObservationFrame,
        next: &ObservationFrame,
    ) -> Result<Self, FrameError> {
        base.validate()?;
        next.validate()?;
        if next.tick < base.tick || next.time_seconds < base.time_seconds {
            return Err(FrameError::InvalidFrame);
        }
        let mut remove = Vec::new();
        let mut upsert = Vec::new();
        let mut old = base.agents.iter().peekable();
        for row in &next.agents {
            while let Some(previous) = old.next_if(|item| item.id < row.id) {
                remove.push(previous.id);
            }
            if old
                .next_if(|item| item.id == row.id)
                .is_none_or(|item| !same_row(item, row))
            {
                upsert.push(*row);
            }
        }
        remove.extend(old.map(|row| row.id));
        Ok(Self {
            base,
            tick: next.tick,
            time_seconds: next.time_seconds,
            remove,
            upsert,
        })
    }

    pub fn removed(&self) -> &[u32] {
        &self.remove
    }

    pub fn upserted(&self) -> &[ObservedAgent] {
        &self.upsert
    }

    pub fn frontier(&self) -> (u64, f64) {
        (self.tick, self.time_seconds)
    }

    /// Rebuild the exact observation over the bound base, without a model
    /// step, write to the source, or dependence on a renderer.
    pub fn rebuild(&self) -> Result<ObservationFrame, FrameError> {
        let mut saved = self.base.agents.iter().peekable();
        let mut removed = self.remove.iter().peekable();
        let mut agents = Vec::with_capacity(self.base.agents.len());
        let push_if_retained =
            |agents: &mut Vec<_>,
             row: &ObservedAgent,
             removed: &mut std::iter::Peekable<std::slice::Iter<'_, u32>>| {
                if removed.next_if(|id| **id == row.id).is_none() {
                    agents.push(*row);
                }
            };
        for row in &self.upsert {
            while let Some(previous) = saved.next_if(|item| item.id < row.id) {
                push_if_retained(&mut agents, previous, &mut removed);
            }
            saved.next_if(|item| item.id == row.id);
            agents.push(*row);
        }
        for previous in saved {
            push_if_retained(&mut agents, previous, &mut removed);
        }
        let rebuilt = ObservationFrame {
            tick: self.tick,
            time_seconds: self.time_seconds,
            agents,
        };
        rebuilt.validate()?;
        Ok(rebuilt)
    }

    pub fn source(&self) -> &ObservationFrame {
        self.base
    }
}

pub(crate) fn same_row(a: &ObservedAgent, b: &ObservedAgent) -> bool {
    a.id == b.id
        && a.x.to_bits() == b.x.to_bits()
        && a.y.to_bits() == b.y.to_bits()
        && a.moving == b.moving
        && a.at_goal == b.at_goal
}
