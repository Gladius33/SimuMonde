//! Transactional administrative capacity edits on the native navigation owner.
use super::{AdvanceError, NavigationSession, NavigationSessionError, decode, encode, field};
use simumonde_core::command_transaction::{CommandError, CommandOutcome};

pub(super) const CAPACITY_COMMAND: &[u8; 8] = b"SMNCAP01";
const REQUEST_BYTES: usize = 6;
const RESPONSE_BYTES: usize = REQUEST_BYTES + 8;

#[derive(Debug, PartialEq, Eq)]
pub struct CapacityCommandReply {
    pub place: u16,
    pub limit: u32,
    pub world_tick: u64,
}

impl NavigationSession {
    /// Set a place's capacity and commit its receipt without advancing time.
    /// Closing a place clears that queue, but never removes its occupants.
    /// Replaying the same key returns the original reply, even after reopening.
    pub fn edit_capacity(
        &mut self,
        key: &str,
        place: u16,
        limit: u32,
    ) -> Result<CommandOutcome<CapacityCommandReply>, AdvanceError> {
        if usize::from(place) >= self.setup.places.len() {
            return Err(CommandError::Apply(NavigationSessionError::InvalidSetup));
        }
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(CAPACITY_COMMAND);
        digest[8..10].copy_from_slice(&place.to_le_bytes());
        digest[10..14].copy_from_slice(&limit.to_le_bytes());
        let reply = self.session.submit_cooperative(key, digest, |state| {
            let (mut world, counters, controls) = decode(&self.setup, state)?;
            world
                .set_building_limit(usize::from(place), limit)
                .map_err(NavigationSessionError::World)?;
            let mut answer = Vec::with_capacity(RESPONSE_BYTES);
            answer.extend_from_slice(&digest[8..8 + REQUEST_BYTES]);
            answer.extend_from_slice(&world.tick().to_le_bytes());
            *state = encode(&self.setup, &world, counters, controls)?;
            Ok(answer)
        })?;
        match reply {
            CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(
                read(&bytes).map_err(CommandError::Apply)?,
            )),
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(
                read(&bytes).map_err(CommandError::Apply)?,
            )),
        }
    }
}

fn read(mut bytes: &[u8]) -> Result<CapacityCommandReply, NavigationSessionError> {
    if bytes.len() != RESPONSE_BYTES {
        return Err(NavigationSessionError::InvalidState);
    }
    Ok(CapacityCommandReply {
        place: u16::from_le_bytes(field(&mut bytes)?),
        limit: u32::from_le_bytes(field(&mut bytes)?),
        world_tick: u64::from_le_bytes(field(&mut bytes)?),
    })
}

pub(super) fn verified_receipt_tick(
    args: &[u8],
    response: &[u8],
    place_count: usize,
) -> Option<u64> {
    let reply = read(response).ok()?;
    (usize::from(reply.place) < place_count
        && args[..REQUEST_BYTES] == response[..REQUEST_BYTES]
        && args[REQUEST_BYTES..].iter().all(|&b| b == 0))
    .then_some(reply.world_tick)
}
