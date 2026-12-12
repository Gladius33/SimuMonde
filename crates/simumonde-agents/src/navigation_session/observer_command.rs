//! Receipt-bearing movement of the same observer used by the mobility LOD.

use super::{AdvanceError, NavigationSession, NavigationSessionError, decode, encode, field};
use simumonde_core::command_transaction::{CommandError, CommandOutcome};

pub(super) const OBSERVER_COMMAND: &[u8; 8] = b"SMNOBS01";
pub(super) const OBSERVER_AT_TICK_COMMAND: &[u8; 8] = b"SMNOBS02";
const STEP: f64 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ObserverDirection {
    North = 1,
    East,
    South,
    West,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObserverPosition {
    pub world_tick: u64,
    pub point: [f64; 2],
}

fn valid_observer([x, y]: [f64; 2]) -> bool {
    (0.0..=2400.0).contains(&x) && (0.0..=1600.0).contains(&y)
}

pub(super) fn read_position(mut bytes: &[u8]) -> Result<ObserverPosition, NavigationSessionError> {
    let world_tick = u64::from_le_bytes(field(&mut bytes)?);
    let point = [
        f64::from_le_bytes(field(&mut bytes)?),
        f64::from_le_bytes(field(&mut bytes)?),
    ];
    if !bytes.is_empty() || !valid_observer(point) {
        return Err(NavigationSessionError::InvalidState);
    }
    Ok(ObserverPosition { world_tick, point })
}

fn decode_reply(
    outcome: CommandOutcome<Vec<u8>>,
) -> Result<CommandOutcome<ObserverPosition>, AdvanceError> {
    match outcome {
        CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(
            read_position(&bytes).map_err(CommandError::Apply)?,
        )),
        CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(
            read_position(&bytes).map_err(CommandError::Apply)?,
        )),
    }
}

pub(super) fn request_digest(
    point: [f64; 2],
    expected_tick: u64,
) -> Result<[u8; 32], NavigationSessionError> {
    if !valid_observer(point) {
        return Err(NavigationSessionError::InvalidSetup);
    }
    let [x, y] = point.map(|n| if n == 0.0 { 0.0 } else { n });
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(OBSERVER_AT_TICK_COMMAND);
    digest[8..16].copy_from_slice(&x.to_le_bytes());
    digest[16..24].copy_from_slice(&y.to_le_bytes());
    digest[24..32].copy_from_slice(&expected_tick.to_le_bytes());
    Ok(digest)
}

impl NavigationSession {
    pub fn observer_position(&self) -> Result<ObserverPosition, NavigationSessionError> {
        let (world, _, _) = decode(&self.setup, self.session.state())?;
        Ok(ObserverPosition {
            world_tick: world.tick(),
            point: world.observer(),
        })
    }

    /// Place the scenario observer at exact native coordinates without
    /// moving residents or advancing the clock. The tick binds only the
    /// current clock, not the ordering of multiple commands at one tick.
    pub fn set_observer_at_tick(
        &mut self,
        key: &str,
        point: [f64; 2],
        expected_tick: u64,
    ) -> Result<CommandOutcome<ObserverPosition>, AdvanceError> {
        let digest = request_digest(point, expected_tick).map_err(CommandError::Apply)?;
        let [x, y] = point.map(|n| if n == 0.0 { 0.0 } else { n });
        let reply = self.session.submit_cooperative(key, digest, |state| {
            let (mut world, saved, controls) = decode(&self.setup, state)?;
            if world.tick() != expected_tick {
                return Err(NavigationSessionError::ObserverTickChanged);
            }
            world
                .set_observer([x, y])
                .map_err(NavigationSessionError::World)?;
            let mut answer = Vec::with_capacity(24);
            answer.extend_from_slice(&digest[24..32]);
            answer.extend_from_slice(&digest[8..24]);
            *state = encode(&self.setup, &world, saved, controls)?;
            Ok(answer)
        })?;
        decode_reply(reply)
    }

    /// Move one bounded cardinal step through the same observer used by LOD.
    /// This does not move residents, step the clock or sample engine timing.
    /// A replay returns the original position, without applying motion twice.
    pub fn move_observer(
        &mut self,
        key: &str,
        direction: ObserverDirection,
    ) -> Result<CommandOutcome<ObserverPosition>, AdvanceError> {
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(OBSERVER_COMMAND);
        digest[8] = direction as u8;
        let result = self.session.submit_cooperative(key, digest, |state| {
            let (mut world, saved, controls) = decode(&self.setup, state)?;
            let [x, y] = world.observer();
            let next = match direction {
                ObserverDirection::North => [x, y - STEP],
                ObserverDirection::East => [x + STEP, y],
                ObserverDirection::South => [x, y + STEP],
                ObserverDirection::West => [x - STEP, y],
            };
            world
                .set_observer(next)
                .map_err(NavigationSessionError::World)?;
            let [x, y] = world.observer();
            let mut answer = Vec::with_capacity(24);
            answer.extend_from_slice(&world.tick().to_le_bytes());
            answer.extend_from_slice(&x.to_le_bytes());
            answer.extend_from_slice(&y.to_le_bytes());
            *state = encode(&self.setup, &world, saved, controls)?;
            Ok(answer)
        })?;
        decode_reply(result)
    }
}
