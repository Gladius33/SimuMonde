//! Renderer-independent V1 observation stream. Records are concatenated,
//! self-framing and little-endian: eight-byte SMRFRM01 magic, u64 tick,
//! f64 simulation seconds, u32 count, then count rows of u32 stable ID,
//! f32 x, f32 y, u8 flags (bit 0 moving, bit 1 at goal). IDs are positive
//! and strictly increasing. This is a read-only observation, not a save.
use std::io::{self, Read, Write};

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

    fn validate(&self) -> Result<(), FrameError> {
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

fn read_array<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut value = [0; N];
    input.read_exact(&mut value)?;
    Ok(value)
}
