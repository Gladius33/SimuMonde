//! Renderer-independent V1 observation stream. Records are concatenated,
//! self-framing and little-endian: eight-byte SMRFRM01 magic, u64 tick,
//! f64 simulation seconds, u32 count, then count rows of u32 stable ID,
//! f32 x, f32 y, u8 flags (bit 0 moving, bit 1 at goal). IDs are positive
//! and strictly increasing. This is a read-only observation, not a save.
use crate::command_checkpoint::{CheckpointError, publish_new_bytes};
use std::io::{self, Read, Write};
use std::path::Path;

const MAGIC: [u8; 8] = *b"SMRFRM01";
const ROW_BYTES: usize = 13;
pub const FRAME_AGENT_LIMIT: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObservedAgent {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub moving: bool,
    pub at_goal: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObservationFrame {
    pub tick: u64,
    pub time_seconds: f64,
    pub agents: Vec<ObservedAgent>,
}

#[derive(Debug)]
pub enum FrameError {
    Io(io::Error),
    UnsupportedVersion,
    InvalidFrame,
    TooManyAgents,
}

impl From<io::Error> for FrameError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl ObservationFrame {
    /// Validate the complete frame before emitting any bytes.
    pub fn write_to(&self, mut output: impl Write) -> Result<(), FrameError> {
        self.validate()?;
        output.write_all(&MAGIC)?;
        output.write_all(&self.tick.to_le_bytes())?;
        output.write_all(&self.time_seconds.to_le_bytes())?;
        output.write_all(&(self.agents.len() as u32).to_le_bytes())?;
        for agent in &self.agents {
            let mut row = [0; ROW_BYTES];
            row[..4].copy_from_slice(&agent.id.to_le_bytes());
            row[4..8].copy_from_slice(&agent.x.to_le_bytes());
            row[8..12].copy_from_slice(&agent.y.to_le_bytes());
            row[12] = u8::from(agent.moving) | (u8::from(agent.at_goal) << 1);
            output.write_all(&row)?;
        }
        Ok(())
    }

    /// Return None only on clean EOF before a new frame.
    pub fn read_from(mut input: impl Read) -> Result<Option<Self>, FrameError> {
        let mut magic = MAGIC;
        match input.read_exact(&mut magic[..1]) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(error) => return Err(error.into()),
        }
        input.read_exact(&mut magic[1..])?;
        if magic != MAGIC {
            return Err(FrameError::UnsupportedVersion);
        }
        let tick = u64::from_le_bytes(read_array(&mut input)?);
        let time_seconds = f64::from_le_bytes(read_array(&mut input)?);
        let count = u32::from_le_bytes(read_array(&mut input)?) as usize;
        if count > FRAME_AGENT_LIMIT {
            return Err(FrameError::TooManyAgents);
        }
        let mut agents = Vec::with_capacity(count);
        for _ in 0..count {
            let id = u32::from_le_bytes(read_array(&mut input)?);
            let x = f32::from_le_bytes(read_array(&mut input)?);
            let y = f32::from_le_bytes(read_array(&mut input)?);
            let [flags] = read_array(&mut input)?;
            if flags & !3 != 0 {
                return Err(FrameError::InvalidFrame);
            }
            agents.push(ObservedAgent {
                id,
                x,
                y,
                moving: flags & 1 != 0,
                at_goal: flags & 2 != 0,
            });
        }
        let frame = Self {
            tick,
            time_seconds,
            agents,
        };
        frame.validate()?;
        Ok(Some(frame))
    }

    pub(crate) fn validate(&self) -> Result<(), FrameError> {
        if self.agents.len() > FRAME_AGENT_LIMIT {
            return Err(FrameError::TooManyAgents);
        }
        if !self.time_seconds.is_finite() || self.time_seconds < 0.0 {
            return Err(FrameError::InvalidFrame);
        }
        let mut previous = 0;
        for a in &self.agents {
            if a.id <= previous || !a.x.is_finite() || !a.y.is_finite() {
                return Err(FrameError::InvalidFrame);
            }
            previous = a.id;
        }
        Ok(())
    }
}

const CLOCKED_MAGIC: [u8; 8] = *b"SMCFRM01";

/// One committed clocked extension observation. This wraps a standard
/// SMRFRM01 frame, adding an explicit phase and command revision so observers
/// can distinguish a pause or no-tick command from a prior clock frontier.
#[derive(Debug, Clone, PartialEq)]
pub struct ClockedObservation {
    pub phase_id: u32,
    pub revision: u64,
    pub frame: ObservationFrame,
}

#[derive(Debug)]
pub enum ObservationPublishError {
    Frame(FrameError),
    Publication(CheckpointError),
}

impl ClockedObservation {
    /// Write one observation. Its embedded V1 frame remains unchanged.
    pub fn write_to(&self, mut output: impl Write) -> Result<(), FrameError> {
        self.validate()?;
        output.write_all(&CLOCKED_MAGIC)?;
        output.write_all(&self.phase_id.to_le_bytes())?;
        output.write_all(&self.revision.to_le_bytes())?;
        self.frame.write_to(output)
    }

    /// Publish this bounded observation into a fresh path in a trusted
    /// directory. A failed parse or publication never overwrites a file.
    pub fn publish_new(&self, destination: &Path) -> Result<(), ObservationPublishError> {
        let mut bytes = Vec::new();
        self.write_to(&mut bytes)
            .map_err(ObservationPublishError::Frame)?;
        publish_new_bytes(destination, &bytes).map_err(ObservationPublishError::Publication)
    }

    /// Parse exactly one bounded record. Missing or trailing bytes fail.
    /// Expected phase is an explicit application contract, not authentication.
    pub fn read_exact_from(mut input: impl Read, expected_phase: u32) -> Result<Self, FrameError> {
        if read_array::<8>(&mut input)? != CLOCKED_MAGIC {
            return Err(FrameError::UnsupportedVersion);
        }
        let phase_id = u32::from_le_bytes(read_array(&mut input)?);
        if phase_id == 0 || phase_id != expected_phase {
            return Err(FrameError::InvalidFrame);
        }
        let revision = u64::from_le_bytes(read_array(&mut input)?);
        let frame = ObservationFrame::read_from(&mut input)?.ok_or(FrameError::InvalidFrame)?;
        if input.read(&mut [0])? != 0 {
            return Err(FrameError::InvalidFrame);
        }
        Ok(Self {
            phase_id,
            revision,
            frame,
        })
    }

    pub(crate) fn validate(&self) -> Result<(), FrameError> {
        if self.phase_id == 0 {
            return Err(FrameError::InvalidFrame);
        }
        self.frame.validate()
    }

    pub(crate) fn checked(
        phase_id: u32,
        revision: u64,
        frame: ObservationFrame,
    ) -> Result<Self, FrameError> {
        let observation = Self {
            phase_id,
            revision,
            frame,
        };
        observation.validate()?;
        Ok(observation)
    }
}

fn read_array<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut value = [0; N];
    input.read_exact(&mut value)?;
    Ok(value)
}
