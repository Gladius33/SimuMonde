//! Receipt-bearing movement of the same observer used by the mobility LOD.

use super::{AdvanceError, NavigationSession, NavigationSessionError, decode, encode, field};
use simumonde_core::command_transaction::{CommandError, CommandOutcome};

pub(super) const OBSERVER_COMMAND: &[u8; 8] = b"SMNOBS01";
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

impl NavigationSession {
    pub fn observer_position(&self) -> Result<ObserverPosition, NavigationSessionError> {
        let (world, _, _) = decode(&self.setup, self.session.state())?;
        Ok(ObserverPosition {
            world_tick: world.tick(),
            point: world.observer(),
        })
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
        fn read(mut bytes: &[u8]) -> Result<ObserverPosition, AdvanceError> {
            let position = (|| {
                let world_tick = u64::from_le_bytes(field(&mut bytes)?);
                let x = f64::from_le_bytes(field(&mut bytes)?);
                let y = f64::from_le_bytes(field(&mut bytes)?);
                if !bytes.is_empty() || !(0.0..=2400.0).contains(&x) || !(0.0..=1600.0).contains(&y)
                {
                    return Err(NavigationSessionError::InvalidState);
                }
                Ok(ObserverPosition {
                    world_tick,
                    point: [x, y],
                })
            })();
            position.map_err(CommandError::Apply)
        }
        match result {
            CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(read(&bytes)?)),
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(read(&bytes)?)),
        }
    }
}
