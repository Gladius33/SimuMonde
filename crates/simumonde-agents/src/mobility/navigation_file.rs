//! Disk binding for typed scheduled navigation state, independent of the
//! infrastructure-only format. No full simulator recovery guarantee.

use super::{
    NAVIGATION_CHECKPOINT_VERSION, NavigationCheckpoint, NavigationCheckpointError, NavigationRow,
};
use crate::ROUTE_CAP;
use crate::mobility::{MobilityWorld, infrastructure_codec};
use crate::occupancy::Rectangle;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMNAVD01";
const HEADER_BYTES: usize = MAGIC.len() + 2 + 8 + 8 + 1 + 16 + 4 + 4 + 4;
const PLACE_BYTES: usize = 4 * 8 + 4;
const AGENT_BYTES: usize = 4 + 4 * 4 + 8 + 3 + ROUTE_CAP;

#[derive(Debug)]
pub enum NavigationFileError {
    Storage(command_checkpoint::CheckpointError),
    Format,
    TooLarge,
    UnexpectedReceipts,
    Infrastructure(infrastructure_codec::InfrastructureCodecError),
    World(NavigationCheckpointError),
}

impl MobilityWorld {
    /// Save a navigation-only snapshot in the bounded checksummed container,
    /// replacing the old file only after the new data has been staged.
    /// Same filesystem/writer assumptions as the core container apply.
    pub fn save_navigation_file(&self, path: &Path) -> Result<(), NavigationFileError> {
        let data = self.navigation_state_bytes()?;
        command_checkpoint::save(path, &data, &CommandReceipts::default())
            .map_err(NavigationFileError::Storage)
    }

    /// Restore a file into a fresh matching world or rewind its navigation
    /// state. Checksum, framing and typed world validation precede publication.
    /// Only the navigation subset is restored; non-navigation columns,
    /// decision schedules, RNG, homes, services and diagnostics are omitted.
    pub fn recover_navigation_file(&mut self, path: &Path) -> Result<(), NavigationFileError> {
        let data = command_checkpoint::load(path).map_err(NavigationFileError::Storage)?;
        if !data.receipts.is_empty() {
            return Err(NavigationFileError::UnexpectedReceipts);
        }
        self.restore_navigation_state_bytes(&data.state)
    }

    pub(crate) fn navigation_state_bytes(&self) -> Result<Vec<u8>, NavigationFileError> {
        encode(&self.navigation_checkpoint())
    }

    pub(crate) fn restore_navigation_state_bytes(
        &mut self,
        data: &[u8],
    ) -> Result<(), NavigationFileError> {
        let checkpoint = decode(
            data,
            self.mobility().occupancy().configured_places().len(),
            self.mobility().population().count(),
        )?;
        self.restore_navigation_checkpoint(&checkpoint)
            .map_err(NavigationFileError::World)
    }
}

fn expected_size(
    places: usize,
    agents: usize,
    infrastructure: usize,
) -> Result<usize, NavigationFileError> {
    places
        .checked_mul(PLACE_BYTES)
        .and_then(|len| {
            agents
                .checked_mul(AGENT_BYTES)
                .and_then(|bytes| len.checked_add(bytes))
        })
        .and_then(|len| len.checked_add(HEADER_BYTES))
        .and_then(|len| len.checked_add(infrastructure))
        .filter(|&len| len <= command_checkpoint::STATE_LIMIT)
        .ok_or(NavigationFileError::TooLarge)
}

pub(in super::super) fn encode(
    checkpoint: &NavigationCheckpoint,
) -> Result<Vec<u8>, NavigationFileError> {
    let places = checkpoint.configured_places.len();
    let agents = checkpoint.agents.len();
    expected_size(places, agents, 0)?;
    let infrastructure = infrastructure_codec::encode(
        &checkpoint.infrastructure,
        infrastructure_codec::InfrastructureBounds {
            places,
            population: agents,
            now: checkpoint.time,
        },
    )
    .map_err(NavigationFileError::Infrastructure)?;
    let len = expected_size(places, agents, infrastructure.len())?;
    let mut output = Vec::with_capacity(len);
    output.extend_from_slice(MAGIC);
    output.extend_from_slice(&checkpoint.version.to_le_bytes());
    output.extend_from_slice(&checkpoint.time.to_le_bytes());
    output.extend_from_slice(&checkpoint.tick.to_le_bytes());
    output.push(u8::from(checkpoint.paused));
    for coord in checkpoint.observer {
        output.extend_from_slice(&coord.to_le_bytes());
    }
    output.extend_from_slice(&(places as u32).to_le_bytes());
    output.extend_from_slice(&(agents as u32).to_le_bytes());
    output.extend_from_slice(&(infrastructure.len() as u32).to_le_bytes());
    for (rect, limit) in &checkpoint.configured_places {
        for coord in [rect.x, rect.y, rect.width, rect.height] {
            output.extend_from_slice(&coord.to_le_bytes());
        }
        output.extend_from_slice(&limit.to_le_bytes());
    }
    for agent in &checkpoint.agents {
        output.extend_from_slice(&agent.id.to_le_bytes());
        for coord in agent.position.into_iter().chain(agent.goal) {
            output.extend_from_slice(&coord.to_le_bytes());
        }
        output.extend_from_slice(&agent.last_update.to_le_bytes());
        output.extend_from_slice(&[
            u8::from(agent.moving),
            agent.route_count,
            agent.route_cursor,
        ]);
        output.extend_from_slice(&agent.route_nodes);
    }
    output.extend_from_slice(&infrastructure);
    Ok(output)
}

pub(in super::super) fn decode(
    data: &[u8],
    expected_places: usize,
    expected_agents: usize,
) -> Result<NavigationCheckpoint, NavigationFileError> {
    use NavigationFileError::{Format, Infrastructure, World};
    if data.len() > command_checkpoint::STATE_LIMIT {
        return Err(NavigationFileError::TooLarge);
    }
    let mut reader = Reader(data.strip_prefix(MAGIC).ok_or(Format)?);
    let version = u16::from_le_bytes(reader.read()?);
    if version != NAVIGATION_CHECKPOINT_VERSION {
        return Err(World(NavigationCheckpointError::Version));
    }
    let time = reader.f64()?;
    let tick = u64::from_le_bytes(reader.read()?);
    let paused = reader.boolean()?;
    let observer = [reader.f64()?, reader.f64()?];
    let place_count = reader.u32()? as usize;
    let agent_count = reader.u32()? as usize;
    let infrastructure_len = reader.u32()? as usize;
    // These dimensions come from an already constructed receiving world,
    // never from untrusted bytes alone. Check all region lengths before any
    // allocations or indexed reads from those regions.
    if place_count != expected_places {
        return Err(World(NavigationCheckpointError::Layout));
    }
    if agent_count != expected_agents {
        return Err(World(NavigationCheckpointError::Population));
    }
    if data.len() != expected_size(place_count, agent_count, infrastructure_len)? {
        return Err(Format);
    }

    let mut configured_places = Vec::with_capacity(place_count);
    for _ in 0..place_count {
        let rect = Rectangle {
            x: reader.f64()?,
            y: reader.f64()?,
            width: reader.f64()?,
            height: reader.f64()?,
        };
        configured_places.push((rect, reader.u32()?));
    }
    let mut agents = Vec::with_capacity(agent_count);
    for _ in 0..agent_count {
        agents.push(NavigationRow {
            id: reader.u32()?,
            position: [reader.f32()?, reader.f32()?],
            goal: [reader.f32()?, reader.f32()?],
            last_update: reader.f64()?,
            moving: reader.boolean()?,
            route_count: reader.read::<1>()?[0],
            route_cursor: reader.read::<1>()?[0],
            route_nodes: reader.read()?,
        });
    }
    let infrastructure = infrastructure_codec::decode(
        reader.0,
        infrastructure_codec::InfrastructureBounds {
            places: place_count,
            population: agent_count,
            now: time,
        },
    )
    .map_err(Infrastructure)?;
    Ok(NavigationCheckpoint {
        version,
        time,
        tick,
        paused,
        observer,
        configured_places,
        infrastructure,
        agents,
    })
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn read<const N: usize>(&mut self) -> Result<[u8; N], NavigationFileError> {
        let (prefix, rest) = self
            .0
            .split_first_chunk()
            .ok_or(NavigationFileError::Format)?;
        self.0 = rest;
        Ok(*prefix)
    }

    fn u32(&mut self) -> Result<u32, NavigationFileError> {
        Ok(u32::from_le_bytes(self.read()?))
    }

    fn f32(&mut self) -> Result<f32, NavigationFileError> {
        Ok(f32::from_le_bytes(self.read()?))
    }

    fn f64(&mut self) -> Result<f64, NavigationFileError> {
        Ok(f64::from_le_bytes(self.read()?))
    }

    fn boolean(&mut self) -> Result<bool, NavigationFileError> {
        match self.read()? {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(NavigationFileError::Format),
        }
    }
}
