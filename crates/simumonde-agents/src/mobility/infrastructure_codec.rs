//! Bounded little-endian wire format for native road and admission checkpoints.
//! It contains no population positions, clock, world JSON, or authentication.

use crate::MAX_AGENTS;
use crate::admission::Request;
use crate::occupancy::AdmissionCheckpoint;
use crate::road::{ROAD_EDGES, RoadClosureCheckpoint, RoadError, RoadNetwork};
use std::collections::BTreeSet;

const MAGIC: &[u8; 8] = b"SMINFRA1";
const HEADER_BYTES: usize = MAGIC.len() + 2 + 1 + 4 + 4;
pub const MAX_INFRASTRUCTURE_BYTES: usize = 16 * 1024 * 1024;

pub type InfrastructureCheckpoint = (RoadClosureCheckpoint, AdmissionCheckpoint);

/// Bounds from the receiving simulation. Times are historical simulation
/// seconds, not host timestamps. The world still validates on actual restore.
#[derive(Debug, Clone, Copy)]
pub struct InfrastructureBounds {
    pub places: usize,
    pub population: usize,
    pub now: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfrastructureCodecError {
    Format,
    TooLarge,
    Bounds,
    Admission,
    Road(RoadError),
}

/// Layout: magic, u16 road version, u8 edge count, u32 override count and
/// u32 queue count, followed by (u8,u8) edges, (u32,u32) overrides,
/// and (u32 place,u32 request count) queues with (u32 id,f64 first,f64 last).
/// No padding or trailing data is permitted.
pub fn encode(
    checkpoint: &InfrastructureCheckpoint,
    bounds: InfrastructureBounds,
) -> Result<Vec<u8>, InfrastructureCodecError> {
    let len = validate(checkpoint, bounds)?;
    let (roads, admission) = checkpoint;
    let mut result = Vec::with_capacity(len);
    result.extend_from_slice(MAGIC);
    result.extend_from_slice(&roads.version.to_le_bytes());
    result.push(roads.closed_edges.len() as u8);
    write_u32(&mut result, admission.capacity_overrides.len() as u32);
    write_u32(&mut result, admission.queues.len() as u32);
    for &(a, b) in &roads.closed_edges {
        result.extend_from_slice(&[a, b]);
    }
    for &(place, limit) in &admission.capacity_overrides {
        write_u32(&mut result, place as u32);
        write_u32(&mut result, limit);
    }
    for (place, requests) in &admission.queues {
        write_u32(&mut result, *place as u32);
        write_u32(&mut result, requests.len() as u32);
        for request in requests {
            write_u32(&mut result, request.id);
            result.extend_from_slice(&request.first.to_le_bytes());
            result.extend_from_slice(&request.last.to_le_bytes());
        }
    }
    Ok(result)
}

pub fn decode(
    input: &[u8],
    bounds: InfrastructureBounds,
) -> Result<InfrastructureCheckpoint, InfrastructureCodecError> {
    use InfrastructureCodecError::{Admission, Format, TooLarge};
    validate_bounds(bounds)?;
    if input.len() > MAX_INFRASTRUCTURE_BYTES {
        return Err(TooLarge);
    }
    let mut r = Reader(input.strip_prefix(MAGIC).ok_or(Format)?);
    let version = u16::from_le_bytes(r.read()?);
    let [edges] = r.read()?;
    let edges = usize::from(edges);
    let overrides = r.u32()? as usize;
    let queues = r.u32()? as usize;
    if edges > ROAD_EDGES.len() || overrides > bounds.places || queues > bounds.places {
        return Err(Admission);
    }
    r.require_records(edges, 2)?;
    let mut closed_edges = Vec::with_capacity(edges);
    for _ in 0..edges {
        let [a, b] = r.read()?;
        closed_edges.push((a, b));
    }
    r.require_records(overrides, 8)?;
    let mut capacity_overrides = Vec::with_capacity(overrides);
    for _ in 0..overrides {
        capacity_overrides.push((r.u32()? as usize, r.u32()?));
    }
    r.require_records(queues, 8)?;
    let mut saved_queues = Vec::new();
    for _ in 0..queues {
        let place = r.u32()? as usize;
        let count = r.u32()? as usize;
        if count > bounds.population {
            return Err(Admission);
        }
        r.require_records(count, 20)?;
        let mut requests = Vec::with_capacity(count);
        for _ in 0..count {
            requests.push(Request {
                id: r.u32()?,
                first: f64::from_le_bytes(r.read()?),
                last: f64::from_le_bytes(r.read()?),
            });
        }
        saved_queues.push((place, requests));
    }
    if !r.0.is_empty() {
        return Err(Format);
    }
    let result = (
        RoadClosureCheckpoint {
            version,
            closed_edges,
        },
        AdmissionCheckpoint {
            capacity_overrides,
            queues: saved_queues,
        },
    );
    validate(&result, bounds)?;
    Ok(result)
}

fn validate_bounds(bounds: InfrastructureBounds) -> Result<(), InfrastructureCodecError> {
    if !bounds.now.is_finite()
        || bounds.now < 0.0
        || bounds.population > MAX_AGENTS
        || u32::try_from(bounds.places).is_err()
    {
        return Err(InfrastructureCodecError::Bounds);
    }
    Ok(())
}

fn validate(
    (roads, admission): &InfrastructureCheckpoint,
    bounds: InfrastructureBounds,
) -> Result<usize, InfrastructureCodecError> {
    use InfrastructureCodecError::{Admission, TooLarge};
    validate_bounds(bounds)?;
    RoadNetwork::default()
        .restore_closures(roads)
        .map_err(InfrastructureCodecError::Road)?;
    let mut size = HEADER_BYTES + roads.closed_edges.len() * 2;
    let mut add = |count: usize, record_len: usize| {
        size = count
            .checked_mul(record_len)
            .and_then(|bytes| size.checked_add(bytes))
            .ok_or(TooLarge)?;
        if size > MAX_INFRASTRUCTURE_BYTES {
            return Err(TooLarge);
        }
        Ok(())
    };
    add(admission.capacity_overrides.len(), 8)?;
    add(admission.queues.len(), 8)?;
    if admission.capacity_overrides.len() > bounds.places || admission.queues.len() > bounds.places
    {
        return Err(Admission);
    }
    let mut places = BTreeSet::new();
    let mut explicitly_closed = BTreeSet::new();
    for &(place, limit) in &admission.capacity_overrides {
        if place >= bounds.places || !places.insert(place) {
            return Err(Admission);
        }
        if limit == 0 {
            explicitly_closed.insert(place);
        }
    }
    places.clear();
    for (place, requests) in &admission.queues {
        add(requests.len(), 20)?;
        if *place >= bounds.places
            || !places.insert(*place)
            || explicitly_closed.contains(place)
            || requests.len() > bounds.population
        {
            return Err(Admission);
        }
        let mut agents = BTreeSet::new();
        for r in requests {
            if r.id as usize >= bounds.population
                || !agents.insert(r.id)
                || !r.first.is_finite()
                || !r.last.is_finite()
                || r.first < 0.0
                || r.first > r.last
                || r.last > bounds.now
            {
                return Err(Admission);
            }
        }
    }
    Ok(size)
}

fn write_u32(buffer: &mut Vec<u8>, value: u32) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn read<const N: usize>(&mut self) -> Result<[u8; N], InfrastructureCodecError> {
        let (prefix, rest) = self
            .0
            .split_first_chunk()
            .ok_or(InfrastructureCodecError::Format)?;
        self.0 = rest;
        Ok(*prefix)
    }

    fn u32(&mut self) -> Result<u32, InfrastructureCodecError> {
        Ok(u32::from_le_bytes(self.read()?))
    }

    fn require_records(&self, count: usize, width: usize) -> Result<(), InfrastructureCodecError> {
        if count > self.0.len() / width {
            return Err(InfrastructureCodecError::Format);
        }
        Ok(())
    }
}

/// Failures while saving or recovering a native infrastructure file.
#[derive(Debug)]
pub enum InfrastructureFileError {
    Storage(simumonde_core::command_checkpoint::CheckpointError),
    Codec(InfrastructureCodecError),
    UnexpectedReceipts,
    World(super::ScheduleError),
}

impl super::MobilityWorld {
    fn infrastructure_bounds(&self) -> InfrastructureBounds {
        InfrastructureBounds {
            places: self.mobility().occupancy().counts().count(),
            population: self.mobility().population().count(),
            now: self.time(),
        }
    }

    /// Write or replace an infrastructure-only file in the core's bounded,
    /// checksummed, atomically replaced container. Use a private local
    /// directory and serialize writers. This does not save positions/time or
    /// promise power-loss recovery.
    pub fn save_infrastructure_file(
        &self,
        path: &std::path::Path,
    ) -> Result<(), InfrastructureFileError> {
        use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
        let state = encode(
            &self.infrastructure_checkpoint(),
            self.infrastructure_bounds(),
        )
        .map_err(InfrastructureFileError::Codec)?;
        command_checkpoint::save(path, &state, &CommandReceipts::default())
            .map_err(InfrastructureFileError::Storage)
    }

    /// Recover roads and admission into the currently running world. Use the
    /// same configured building layout/IDs and timeline as the writer. The
    /// file holds no clock or coordinates; validation and all replans complete
    /// before both sections are committed.
    pub fn recover_infrastructure_file(
        &mut self,
        path: &std::path::Path,
    ) -> Result<super::RoadChange, InfrastructureFileError> {
        let checkpoint = simumonde_core::command_checkpoint::load(path)
            .map_err(InfrastructureFileError::Storage)?;
        if !checkpoint.receipts.is_empty() {
            return Err(InfrastructureFileError::UnexpectedReceipts);
        }
        let state = decode(&checkpoint.state, self.infrastructure_bounds())
            .map_err(InfrastructureFileError::Codec)?;
        self.restore_infrastructure_checkpoint(&state)
            .map_err(InfrastructureFileError::World)
    }
}
