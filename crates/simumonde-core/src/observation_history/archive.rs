//! Portable restart of retained observations, not the simulation itself.
//! These formats do not authenticate the producer.
use super::{HistoryError, ObservationHistory, View};
use crate::render_frame::{FrameError, ObservationFrame};
use std::io::{self, Read, Write};

const HISTORY_MAGIC: &[u8; 8] = b"SMOHST01";

#[derive(Debug)]
pub enum ArchiveError {
    Io(io::Error),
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
