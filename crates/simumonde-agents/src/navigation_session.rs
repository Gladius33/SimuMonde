//! Single-writer native navigation owner. Each receipt, scheduler state and
//! actual MobilityWorld state share one checkpoint. Omits services, economy,
//! social/behaviour, rendering/UI and legacy World compatibility.
mod road_command;
use crate::mobility::{MobilityWorld, NavigationFileError, ScheduleError};
use crate::mobility_observation::observe_mobility;
use crate::occupancy::Rectangle;
use crate::road::RoadNetwork;
pub use road_command::{RoadCommandReply, RoadObservation};
use simumonde_core::command_checkpoint::{CheckpointError, CommandSession};
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use simumonde_core::render_frame::ObservationFrame;
use simumonde_core::scheduler::{Config, Counters, Error, Scheduler};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMNSES01";
/// Largest population supported by an authoritative navigation session.
pub const MAX_POPULATION: u16 = 1024;
const MAX_PLACES: usize = 1024;
const MAX_ELAPSED_MS: u16 = 1000;

#[derive(Clone)]
pub struct NavigationSetup {
    pub population: u16,
    pub seed: u32,
    pub places: Vec<(Rectangle, u32)>,
}

pub struct NavigationStatus {
    pub clock: Counters,
    pub frame: ObservationFrame,
}

#[derive(Debug, PartialEq, Eq)]
pub struct AdvanceReply {
    pub ticks: u32,
    pub world_tick: u64,
}

#[derive(Debug)]
pub enum NavigationSessionError {
    Checkpoint(CheckpointError),
    Navigation(NavigationFileError),
    World(ScheduleError),
    Road(crate::road::RoadError),
    Clock(Error),
    InvalidState,
    InvalidSetup,
    InvalidElapsed,
}

pub type AdvanceError = CommandError<NavigationSessionError, CheckpointError>;

pub struct NavigationSession {
    setup: NavigationSetup,
    session: CommandSession,
}

impl NavigationSession {
    /// Initialize a fresh navigation world without overwriting existing files.
    /// The caller provides the same setup on every open. The initial goals are
    /// persisted; only the last bounded window of receipt keys can be replayed.
    pub fn create(
        path: &Path,
        setup: NavigationSetup,
        observer: [f64; 2],
        goals: &[(usize, [f32; 2])],
    ) -> Result<Self, NavigationSessionError> {
        if goals.len() > usize::from(setup.population) {
            return Err(NavigationSessionError::InvalidSetup);
        }
        let mut world = new_world(&setup)?;
        world
            .set_observer(observer)
            .map_err(NavigationSessionError::World)?;
        for &(slot, goal) in goals {
            world
                .set_goal(slot, goal)
                .map_err(NavigationSessionError::World)?;
        }
        let state = encode(&setup, &world, Counters::default())?;
        let session =
            CommandSession::create(path, state).map_err(NavigationSessionError::Checkpoint)?;
        Ok(Self { setup, session })
    }

    /// Reopen a matching checkpoint. Unknown or invalid state is never reset.
    pub fn open(path: &Path, setup: NavigationSetup) -> Result<Self, NavigationSessionError> {
        let session = CommandSession::open(path).map_err(NavigationSessionError::Checkpoint)?;
        decode(&setup, session.state())?;
        Ok(Self { setup, session })
    }

    pub fn status(&self) -> Result<NavigationStatus, NavigationSessionError> {
        let (world, clock) = decode(&self.setup, self.session.state())?;
        Ok(NavigationStatus {
            clock,
            frame: observe_mobility(&world),
        })
    }

    /// Supply at most 1,000 ms of measured input per command. The scheduler
    /// applies up to four fixed 100 ms model steps; each moves the actual
    /// world once, and any unconsumed scheduling debt survives a reopen.
    pub fn advance(
        &mut self,
        key: &str,
        elapsed_ms: u16,
    ) -> Result<CommandOutcome<AdvanceReply>, AdvanceError> {
        if elapsed_ms > MAX_ELAPSED_MS {
            return Err(CommandError::Apply(NavigationSessionError::InvalidElapsed));
        }
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(MAGIC);
        digest[8..10].copy_from_slice(&elapsed_ms.to_le_bytes());
        let reply = self.session.submit(key, digest, |bytes| {
            let (mut world, saved) = decode(&self.setup, bytes)?;
            let config = Config::default();
            let forecast = restored_scheduler(saved)?
                .preview(f64::from(elapsed_ms), false)
                .map_err(NavigationSessionError::Clock)?;
            for _ in 0..forecast.batch {
                world
                    .step(config.tick_ms / 1000.0, 1.0)
                    .map_err(NavigationSessionError::World)?;
            }
            if world.tick() != forecast.counters.ticks {
                return Err(NavigationSessionError::InvalidState);
            }
            let mut answer = Vec::with_capacity(12);
            answer.extend_from_slice(&forecast.batch.to_le_bytes());
            answer.extend_from_slice(&world.tick().to_le_bytes());
            *bytes = encode(&self.setup, &world, forecast.counters)?;
            Ok(answer)
        })?;
        match reply {
            CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(parse_reply(&bytes)?)),
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(parse_reply(&bytes)?)),
        }
    }
}

fn parse_reply(mut bytes: &[u8]) -> Result<AdvanceReply, AdvanceError> {
    if bytes.len() != 12 {
        return Err(CommandError::Apply(NavigationSessionError::InvalidState));
    }
    let ticks = field(&mut bytes)
        .map(u32::from_le_bytes)
        .map_err(CommandError::Apply)?;
    let world_tick = field(&mut bytes)
        .map(u64::from_le_bytes)
        .map_err(CommandError::Apply)?;
    Ok(AdvanceReply { ticks, world_tick })
}

fn new_world(setup: &NavigationSetup) -> Result<MobilityWorld, NavigationSessionError> {
    if !(1..=MAX_POPULATION).contains(&setup.population) || setup.places.len() > MAX_PLACES {
        return Err(NavigationSessionError::InvalidSetup);
    }
    MobilityWorld::new(
        usize::from(setup.population),
        setup.seed,
        RoadNetwork::default(),
        &setup.places,
    )
    .map_err(NavigationSessionError::World)
}

fn restored_scheduler(counters: Counters) -> Result<Scheduler, NavigationSessionError> {
    let mut scheduler = Scheduler::new(Config::default()).map_err(NavigationSessionError::Clock)?;
    scheduler
        .restore_checkpoint(counters, 0.0)
        .map_err(NavigationSessionError::Clock)?;
    Ok(scheduler)
}

fn encode(
    setup: &NavigationSetup,
    world: &MobilityWorld,
    c: Counters,
) -> Result<Vec<u8>, NavigationSessionError> {
    let state = world
        .navigation_state_bytes()
        .map_err(NavigationSessionError::Navigation)?;
    Ok([
        MAGIC.as_slice(),
        &setup.population.to_le_bytes(),
        &setup.seed.to_le_bytes(),
        &c.ticks.to_le_bytes(),
        &c.last_batch.to_le_bytes(),
        &c.debt_ms.to_le_bytes(),
        &c.dropped_ms.to_le_bytes(),
        &c.gap_events.to_le_bytes(),
        &c.catch_up_events.to_le_bytes(),
        &state,
    ]
    .concat())
}

fn decode(
    setup: &NavigationSetup,
    bytes: &[u8],
) -> Result<(MobilityWorld, Counters), NavigationSessionError> {
    let mut bytes = bytes
        .strip_prefix(MAGIC)
        .ok_or(NavigationSessionError::InvalidState)?;
    if u16::from_le_bytes(field(&mut bytes)?) != setup.population
        || u32::from_le_bytes(field(&mut bytes)?) != setup.seed
    {
        return Err(NavigationSessionError::InvalidSetup);
    }
    let counters = Counters {
        ticks: u64::from_le_bytes(field(&mut bytes)?),
        last_batch: u32::from_le_bytes(field(&mut bytes)?),
        debt_ms: f64::from_le_bytes(field(&mut bytes)?),
        dropped_ms: f64::from_le_bytes(field(&mut bytes)?),
        gap_events: u64::from_le_bytes(field(&mut bytes)?),
        catch_up_events: u64::from_le_bytes(field(&mut bytes)?),
    };
    restored_scheduler(counters)?;
    let mut world = new_world(setup)?;
    world
        .restore_navigation_state_bytes(bytes)
        .map_err(NavigationSessionError::Navigation)?;
    if world.tick() != counters.ticks || world.navigation_checkpoint().paused {
        return Err(NavigationSessionError::InvalidState);
    }
    Ok((world, counters))
}

fn field<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], NavigationSessionError> {
    let (value, rest) = bytes
        .split_first_chunk()
        .ok_or(NavigationSessionError::InvalidState)?;
    *bytes = rest;
    Ok(*value)
}
