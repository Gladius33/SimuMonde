//! Read-only typed validation of a candidate supplied by the local operator.

use super::{
    EXACT_STEP_COMMAND, HISTORICAL_EXACT_STEP_COMMAND, HISTORICAL_RATE_COMMAND, MAGIC,
    MAX_ELAPSED_MS, NavigationSession, NavigationSessionError, NavigationSetup, NavigationSpeed,
    PAUSE_COMMAND, SAVE_COMMAND, SPEED_COMMAND, WEATHER_COMMAND, decode, field, parse_reply,
    read_weather,
};
use crate::road::ROAD_EDGES;
use simumonde_core::command_checkpoint::{self, CommandCheckpoint, CommandSession};
use std::path::Path;
use std::sync::Arc;

/// This transport intentionally leaves large files to the native offline tools.
pub const MAX_PREVIEW_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationCheckpointPreviewError {
    TooLarge,
    Envelope,
    IncompatibleState,
    Receipts,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavigationCheckpointPreview {
    pub matches_current: bool,
    pub world_tick: u64,
    pub sim_time_s: f64,
    pub population: u16,
    pub paused: bool,
    pub speed: NavigationSpeed,
}

/// A candidate already validated against its source owner's native setup.
pub struct PreparedNavigationFork {
    bytes: Arc<[u8]>,
    setup: NavigationSetup,
}

impl PreparedNavigationFork {
    pub fn population(&self) -> u16 {
        self.setup.population
    }

    /// Publish once to a new path and transfer ownership to the new session.
    /// Preserves the candidate's actual file bytes and receipt window.
    pub fn create(self, path: &Path) -> Result<NavigationSession, NavigationSessionError> {
        let session = CommandSession::create_from_v2(path, &self.bytes)
            .map_err(NavigationSessionError::Checkpoint)?;
        Ok(NavigationSession {
            setup: self.setup,
            session,
            timing: Default::default(),
        })
    }
}

impl NavigationSession {
    pub fn prepare_checkpoint_fork(
        &self,
        bytes: Arc<[u8]>,
    ) -> Result<PreparedNavigationFork, NavigationCheckpointPreviewError> {
        self.preview_checkpoint(&bytes)?;
        Ok(PreparedNavigationFork {
            bytes,
            setup: self.setup.clone(),
        })
    }

    /// Check a candidate against the running owner's native setup without
    /// assuming that matching seed/layout proves provenance. A compatible
    /// candidate can describe a different time or receipt window. Never
    /// restore, write or accept it as authoritative here.
    pub fn preview_checkpoint(
        &self,
        bytes: &[u8],
    ) -> Result<NavigationCheckpointPreview, NavigationCheckpointPreviewError> {
        use NavigationCheckpointPreviewError::{Envelope, IncompatibleState, Receipts, TooLarge};
        if bytes.len() > MAX_PREVIEW_BYTES {
            return Err(TooLarge);
        }
        let candidate = command_checkpoint::decode_v2(bytes).map_err(|_| Envelope)?;
        let (world, _, controls) =
            decode(&self.setup, &candidate.state).map_err(|_| IncompatibleState)?;
        let tick = world.tick();
        if !valid_receipts(&candidate, tick, &self.setup) {
            return Err(Receipts);
        }
        Ok(NavigationCheckpointPreview {
            matches_current: self
                .session
                .matches_checkpoint(&candidate)
                .map_err(|_| Receipts)?,
            world_tick: tick,
            sim_time_s: world.time(),
            population: self.setup.population,
            paused: controls.paused,
            speed: controls.speed,
        })
    }
}

/// A valid envelope can still carry foreign receipt kinds or impossible
/// replies. Check recognizable request payloads and native response shapes
/// in insertion order. This does not re-execute history or authenticate it.
pub(super) fn valid_receipts(
    candidate: &CommandCheckpoint,
    tick: u64,
    setup: &NavigationSetup,
) -> bool {
    let population = setup.population;
    let place_count = setup.places.len();
    let mut previous_tick = 0;
    for row in candidate.receipts.snapshot() {
        let (kind, args) = row
            .digest
            .split_first_chunk::<8>()
            .expect("fixed command digest");
        let response = row.response.as_slice();
        let zero_suffix = |start| args[start..].iter().all(|&b| b == 0);
        let reply_tick = match kind {
            MAGIC if zero_suffix(2) => {
                let elapsed = u16::from_le_bytes([args[0], args[1]]);
                let Ok(reply) = parse_reply(response) else {
                    return false;
                };
                if elapsed > MAX_ELAPSED_MS
                    || reply.ticks > 4
                    || u64::from(reply.ticks) > reply.world_tick
                {
                    return false;
                }
                Some(reply.world_tick)
            }
            EXACT_STEP_COMMAND if zero_suffix(9) => {
                let Ok(reply) = parse_reply(response) else {
                    return false;
                };
                let expected =
                    u64::from_le_bytes(args[..8].try_into().expect("fixed command digest"));
                if NavigationSpeed::from_wire_code(args[8]).is_none()
                    || reply.ticks != 1
                    || expected.checked_add(1) != Some(reply.world_tick)
                {
                    return false;
                }
                Some(reply.world_tick)
            }
            HISTORICAL_EXACT_STEP_COMMAND if zero_suffix(16) => {
                let Ok(reply) = parse_reply(response) else {
                    return false;
                };
                let expected =
                    u64::from_le_bytes(args[..8].try_into().expect("fixed command digest"));
                if NavigationSpeed::from_historical_bits(
                    args[8..16].try_into().expect("fixed command digest"),
                )
                .is_none()
                    || reply.ticks != 1
                    || expected.checked_add(1) != Some(reply.world_tick)
                {
                    return false;
                }
                Some(reply.world_tick)
            }
            super::frontier_step::FRONTIER_PAIR_STEP_COMMAND => {
                let Some(tick) =
                    super::frontier_step::verified_tick(args, response, place_count, population)
                else {
                    return false;
                };
                Some(tick)
            }
            super::observed_step::OBSERVED_STEP_COMMAND => {
                let Some(tick) =
                    super::observed_step::verified_tick(args, response, place_count, population)
                else {
                    return false;
                };
                Some(tick)
            }
            HISTORICAL_RATE_COMMAND
                if zero_suffix(8)
                    && NavigationSpeed::from_historical_bits(
                        args[..8].try_into().expect("fixed command digest"),
                    )
                    .is_some()
                    && response == &args[..8] =>
            {
                None
            }
            SPEED_COMMAND
                if zero_suffix(1)
                    && NavigationSpeed::from_wire_code(args[0]).is_some()
                    && response == [args[0]] =>
            {
                None
            }
            PAUSE_COMMAND if zero_suffix(1) && args[0] <= 1 && response == [args[0]] => None,
            WEATHER_COMMAND
                if zero_suffix(1) && read_weather(args[0]).is_ok() && response == [args[0]] =>
            {
                None
            }
            SAVE_COMMAND if zero_suffix(0) => {
                let Ok(bytes) = <[u8; 8]>::try_from(response) else {
                    return false;
                };
                Some(u64::from_le_bytes(bytes))
            }
            super::wait_withdrawal::WAIT_WITHDRAWAL_COMMAND => {
                let Some(tick) =
                    super::wait_withdrawal::verified_tick(args, response, place_count, population)
                else {
                    return false;
                };
                Some(tick)
            }
            super::capacity_reset::CAPACITY_RESET_COMMAND => {
                let Some(tick) =
                    super::capacity_reset::verified_tick(args, response, &setup.places)
                else {
                    return false;
                };
                Some(tick)
            }
            super::capacity_command::CAPACITY_COMMAND => {
                let Some(tick) =
                    super::capacity_command::verified_receipt_tick(args, response, place_count)
                else {
                    return false;
                };
                Some(tick)
            }
            super::capacity_command::CAPACITY_PAIR_COMMAND => {
                let Some(tick) =
                    super::capacity_command::verified_pair_tick(args, response, place_count)
                else {
                    return false;
                };
                Some(tick)
            }
            super::destination_command::DESTINATION_COMMAND if zero_suffix(20) => {
                let Ok(reply) = super::destination_command::read(response) else {
                    return false;
                };
                if reply.resident_id > u32::from(population) || response != &args[..20] {
                    return false;
                }
                Some(reply.world_tick)
            }
            super::road_command::ROAD_COMMAND | super::road_command::ROAD_AT_TICK_COMMAND => {
                let guarded = kind == super::road_command::ROAD_AT_TICK_COMMAND;
                if !zero_suffix(if guarded { 11 } else { 3 }) {
                    return false;
                }
                let Ok(reply) = super::road_command::read(response) else {
                    return false;
                };
                if !ROAD_EDGES.contains(&reply.endpoints)
                    || (args[0], args[1], args[2])
                        != (reply.endpoints.0, reply.endpoints.1, u8::from(reply.closed))
                    || reply.replanned > u32::from(population)
                    || (!reply.changed && reply.replanned != 0)
                    || (guarded
                        && reply.world_tick
                            != u64::from_le_bytes(
                                args[3..11].try_into().expect("fixed command digest"),
                            ))
                {
                    return false;
                }
                Some(reply.world_tick)
            }
            super::maintenance_command::MAINTENANCE_COMMAND if zero_suffix(1) => {
                let Ok(reply) = super::maintenance_command::read(response) else {
                    return false;
                };
                if args[0] != u8::from(reply.active) {
                    return false;
                }
                Some(reply.world_tick)
            }
            super::observer_command::OBSERVER_AT_TICK_COMMAND => {
                let Ok(reply) = super::observer_command::read_position(response) else {
                    return false;
                };
                if response[..8] != args[16..24]
                    || response[8..24] != args[..16]
                    || reply
                        .point
                        .iter()
                        .any(|n| n.to_bits() == (-0.0_f64).to_bits())
                {
                    return false;
                }
                Some(reply.world_tick)
            }
            super::observer_command::OBSERVER_COMMAND if zero_suffix(1) => {
                let mut response = response;
                let (Ok(raw_tick), Ok(x), Ok(y)) = (
                    field(&mut response),
                    field(&mut response),
                    field(&mut response),
                ) else {
                    return false;
                };
                if !(1..=4).contains(&args[0])
                    || !response.is_empty()
                    || !(0.0..=2400.0).contains(&f64::from_le_bytes(x))
                    || !(0.0..=1600.0).contains(&f64::from_le_bytes(y))
                {
                    return false;
                }
                Some(u64::from_le_bytes(raw_tick))
            }
            _ => return false,
        };
        if let Some(reply_tick) = reply_tick {
            if !(previous_tick..=tick).contains(&reply_tick) {
                return false;
            }
            previous_tick = reply_tick;
        }
    }
    true
}
