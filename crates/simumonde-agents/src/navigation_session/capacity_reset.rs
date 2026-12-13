//! Restore the original layout capacity as one explicit native transaction.
use super::{
    AdvanceError, HistoricalLayout, NavigationSession, NavigationSessionError, decode, encode,
    field, historical_candidate_setup,
};
use crate::occupancy::Rectangle;
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use simumonde_core::{command_checkpoint, command_receipts::ReceiptError};
use std::path::Path;

pub(super) const CAPACITY_RESET_COMMAND: &[u8; 8] = b"SMNCRS01";
const RECEIPT_SIZE: usize = 2 + 4 + 8;

#[derive(Debug, PartialEq, Eq)]
pub struct CapacityResetReply {
    pub place: u16,
    pub default_limit: u32,
    pub world_tick: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CapacityResetReceipt {
    Matched {
        recorded: CapacityResetReply,
        current_tick: u64,
        current_limit: u32,
    },
    Conflict,
    /// Never applied and evicted cannot be distinguished from this checkpoint.
    UnknownOrEvicted,
}

fn request(place: u16, default_limit: u32, expected_tick: u64) -> [u8; 32] {
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(CAPACITY_RESET_COMMAND);
    digest[8..10].copy_from_slice(&place.to_le_bytes());
    digest[10..14].copy_from_slice(&default_limit.to_le_bytes());
    digest[14..22].copy_from_slice(&expected_tick.to_le_bytes());
    digest
}

fn read(mut bytes: &[u8]) -> Result<CapacityResetReply, NavigationSessionError> {
    if bytes.len() != RECEIPT_SIZE {
        return Err(NavigationSessionError::InvalidState);
    }
    Ok(CapacityResetReply {
        place: u16::from_le_bytes(field(&mut bytes)?),
        default_limit: u32::from_le_bytes(field(&mut bytes)?),
        world_tick: u64::from_le_bytes(field(&mut bytes)?),
    })
}

pub(super) fn verified_tick(
    args: &[u8],
    response: &[u8],
    places: &[(Rectangle, u32)],
) -> Option<u64> {
    let reply = read(response).ok()?;
    let (_, default) = places.get(usize::from(reply.place))?;
    let (expected, suffix) = args.split_at_checked(RECEIPT_SIZE)?;
    (reply.default_limit == *default && response == expected && suffix.iter().all(|v| *v == 0))
        .then_some(reply.world_tick)
}

impl NavigationSession {
    /// Restore the original configured limit without advancing time or
    /// removing occupants. The tick binds a fresh request, not the order of
    /// different controls at the same tick. The exact replay returns only
    /// its committed receipt, not the current limit after later controls.
    pub fn reset_capacity_at_tick(
        &mut self,
        key: &str,
        place: u16,
        expected_tick: u64,
    ) -> Result<CommandOutcome<CapacityResetReply>, AdvanceError> {
        let (_, default) = self
            .setup
            .places
            .get(usize::from(place))
            .ok_or(CommandError::Apply(NavigationSessionError::InvalidSetup))?;
        let digest = request(place, *default, expected_tick);
        let reply = self.session.submit_cooperative(key, digest, |state| {
            let (mut world, counters, controls) = decode(&self.setup, state)?;
            if world.tick() != expected_tick {
                return Err(NavigationSessionError::CapacityResetTickChanged);
            }
            world
                .reset_building_limit(usize::from(place))
                .map_err(NavigationSessionError::World)?;
            *state = encode(&self.setup, &world, counters, controls)?;
            Ok(digest[8..8 + RECEIPT_SIZE].to_vec())
        })?;
        let validate = |bytes: Vec<u8>| {
            if bytes != digest[8..8 + RECEIPT_SIZE] {
                return Err(CommandError::Apply(NavigationSessionError::InvalidState));
            }
            read(&bytes).map_err(CommandError::Apply)
        };
        match reply {
            CommandOutcome::Applied(bytes) => validate(bytes).map(CommandOutcome::Applied),
            CommandOutcome::Replayed(bytes) => validate(bytes).map(CommandOutcome::Replayed),
        }
    }

    /// Check one exact reset request without applying it or opening a writer.
    /// The current limit and the recorded reset are separate observations.
    pub fn check_historical_capacity_reset_receipt(
        path: &Path,
        layout: HistoricalLayout,
        key: &str,
        place: u16,
        expected_tick: u64,
    ) -> Result<CapacityResetReceipt, AdvanceError> {
        let (_, candidate) =
            command_checkpoint::read_published_v2(path).map_err(CommandError::Persist)?;
        let setup = historical_candidate_setup(&candidate, layout).map_err(CommandError::Apply)?;
        let (_, limit) = setup
            .places
            .get(usize::from(place))
            .ok_or(CommandError::Apply(NavigationSessionError::InvalidSetup))?;
        let digest = request(place, *limit, expected_tick);
        let bytes = match candidate.receipts.lookup(key, digest) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(CapacityResetReceipt::UnknownOrEvicted),
            Err(ReceiptError::ConflictingPayload) => return Ok(CapacityResetReceipt::Conflict),
            Err(error) => return Err(CommandError::Receipt(error)),
        };
        let recorded = read(bytes).map_err(CommandError::Apply)?;
        let (world, _, _) = decode(&setup, &candidate.state).map_err(CommandError::Apply)?;
        let current_limit = world
            .mobility()
            .occupancy()
            .building_load(usize::from(place))
            .ok_or(CommandError::Apply(NavigationSessionError::InvalidState))?
            .capacity;
        Ok(CapacityResetReceipt::Matched {
            recorded,
            current_tick: world.tick(),
            current_limit,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_receipt_requires_configured_default_place_and_exact_tick() {
        let places = [(
            Rectangle {
                x: 1.0,
                y: 1.0,
                width: 10.0,
                height: 10.0,
            },
            4,
        )];
        let good = request(0, 4, 17);
        let rest = &good[8..];
        let reply = &rest[..RECEIPT_SIZE];
        assert_eq!(verified_tick(rest, reply, &places), Some(17));
        for change in [request(0, 3, 17), request(1, 4, 17)] {
            let args = &change[8..];
            assert_eq!(verified_tick(args, &args[..RECEIPT_SIZE], &places), None);
        }
        let mut bad = good;
        bad[14] ^= 1;
        assert_eq!(verified_tick(&bad[8..], reply, &places), None);
        let mut bad = good;
        bad[31] ^= 1;
        assert_eq!(verified_tick(&bad[8..], reply, &places), None);
    }
}
