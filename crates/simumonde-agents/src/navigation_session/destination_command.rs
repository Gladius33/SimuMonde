//! Receipt-bearing destination edit for a scoped local simulation.
use super::{
    AdvanceError, NavigationSession, NavigationSessionError, decode, encode, field,
    historical_candidate_setup,
};
use crate::mobility::geography::HistoricalLayout;
use simumonde_core::command_checkpoint;
use simumonde_core::command_receipts::ReceiptError;
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use std::path::Path;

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HistoricalDestinationReceipt {
    Matched(DestinationReply),
    Conflict,
    UnknownOrEvicted,
}

fn request_digest(
    resident_id: u32,
    goal: [f32; 2],
    expected_tick: u64,
) -> Result<[u8; 32], NavigationSessionError> {
    if resident_id == 0 || !valid_goal(goal) {
        return Err(NavigationSessionError::InvalidSetup);
    }
    let [x, y] = goal.map(normalize_zero);
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(DESTINATION_COMMAND);
    digest[8..12].copy_from_slice(&resident_id.to_le_bytes());
    digest[12..16].copy_from_slice(&x.to_le_bytes());
    digest[16..20].copy_from_slice(&y.to_le_bytes());
    digest[20..28].copy_from_slice(&expected_tick.to_le_bytes());
    Ok(digest)
}

impl NavigationSession {
    /// Reconcile destination receipts against one typed published checkpoint.
    /// No session is opened for mutation and no missing command is applied.
    /// An absent receipt cannot distinguish eviction from non-application.
    pub fn check_historical_destination_receipts(
        path: &Path,
        layout: HistoricalLayout,
        requests: &[(&str, u32, [f32; 2], u64)],
    ) -> Result<Vec<HistoricalDestinationReceipt>, AdvanceError> {
        if !(1..=128).contains(&requests.len()) {
            return Err(CommandError::Apply(NavigationSessionError::InvalidSetup));
        }
        let (_, candidate) =
            command_checkpoint::read_published_v2(path).map_err(CommandError::Persist)?;
        let setup = historical_candidate_setup(&candidate, layout).map_err(CommandError::Apply)?;
        requests
            .iter()
            .map(|(key, id, goal, tick)| {
                if *id > u32::from(setup.population) {
                    return Err(CommandError::Apply(NavigationSessionError::InvalidSetup));
                }
                let digest = request_digest(*id, *goal, *tick).map_err(CommandError::Apply)?;
                match candidate.receipts.lookup(key, digest) {
                    Ok(Some(bytes)) => Ok(HistoricalDestinationReceipt::Matched(
                        read(bytes).map_err(CommandError::Apply)?,
                    )),
                    Ok(None) => Ok(HistoricalDestinationReceipt::UnknownOrEvicted),
                    Err(ReceiptError::ConflictingPayload) => {
                        Ok(HistoricalDestinationReceipt::Conflict)
                    }
                    Err(error) => Err(CommandError::Receipt(error)),
                }
            })
            .collect()
    }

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
        let digest =
            request_digest(resident_id, goal, expected_tick).map_err(CommandError::Apply)?;
        let [x, y] = goal.map(normalize_zero);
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
