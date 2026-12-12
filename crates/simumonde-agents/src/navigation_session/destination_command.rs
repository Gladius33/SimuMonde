//! Receipt-bearing destination edit for a scoped local simulation.
use super::{AdvanceError, NavigationSession, NavigationSessionError, decode, encode, field};
use simumonde_core::command_transaction::{CommandError, CommandOutcome};

pub(super) const DESTINATION_COMMAND: &[u8; 8] = b"SMNGL001";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DestinationReply {
    pub resident_id: u32,
    pub goal: [f32; 2],
    pub world_tick: u64,
}

fn valid_goal(goal: [f32; 2]) -> bool {
    (0.0..=2400.0).contains(&goal[0]) && (0.0..=1600.0).contains(&goal[1])
}

fn normalize_zero(n: f32) -> f32 {
    if n == 0.0 { 0.0 } else { n }
}

impl NavigationSession {
    /// Set a resident's exact destination and rebuild its route on the live
    /// graph without a time step. A supplied world tick prevents applying a
    /// fresh command at a later tick; it is not a guard against other edits
    /// made at the same tick. The planner cancels that resident's stale waits.
    pub fn set_destination(
        &mut self,
        key: &str,
        resident_id: u32,
        goal: [f32; 2],
        expected_tick: u64,
    ) -> Result<CommandOutcome<DestinationReply>, AdvanceError> {
        if resident_id == 0 || !valid_goal(goal) {
            return Err(CommandError::Apply(NavigationSessionError::InvalidSetup));
        }
        let [x, y] = goal.map(normalize_zero);
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(DESTINATION_COMMAND);
        digest[8..12].copy_from_slice(&resident_id.to_le_bytes());
        digest[12..16].copy_from_slice(&x.to_le_bytes());
        digest[16..20].copy_from_slice(&y.to_le_bytes());
        digest[20..28].copy_from_slice(&expected_tick.to_le_bytes());
        let reply = self.session.submit_cooperative(key, digest, |state| {
            let (mut world, saved, controls) = decode(&self.setup, state)?;
            if world.tick() != expected_tick {
                return Err(NavigationSessionError::DestinationTickChanged);
            }
            let slot = world
                .mobility()
                .population()
                .agent_ids()
                .iter()
                .position(|id| *id == resident_id)
                .ok_or(NavigationSessionError::InvalidSetup)?;
            world
                .set_goal(slot, [x, y])
                .map_err(NavigationSessionError::World)?;
            *state = encode(&self.setup, &world, saved, controls)?;
            Ok(digest[8..28].to_vec())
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

pub(super) fn read(mut bytes: &[u8]) -> Result<DestinationReply, NavigationSessionError> {
    let resident_id = u32::from_le_bytes(field(&mut bytes)?);
    let goal = [
        f32::from_le_bytes(field(&mut bytes)?),
        f32::from_le_bytes(field(&mut bytes)?),
    ];
    let world_tick = u64::from_le_bytes(field(&mut bytes)?);
    if !bytes.is_empty()
        || resident_id == 0
        || !valid_goal(goal)
        || goal.iter().any(|n| n.to_bits() == (-0.0_f32).to_bits())
    {
        return Err(NavigationSessionError::InvalidState);
    }
    Ok(DestinationReply {
        resident_id,
        goal,
        world_tick,
    })
}
