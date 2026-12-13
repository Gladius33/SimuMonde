//! Transactional administrative capacity edits on the native navigation owner.
use super::{
    AdvanceError, HistoricalLayout, NavigationSession, NavigationSessionError, decode, encode,
    field, historical_candidate_setup,
};
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use simumonde_core::{command_checkpoint, command_receipts::ReceiptError};
use std::path::Path;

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

pub(super) const CAPACITY_PAIR_COMMAND: &[u8; 8] = b"SMNCAP02";
const PAIR_BYTES: usize = 8 + 2 * REQUEST_BYTES;

#[derive(Debug, PartialEq, Eq)]
pub struct CapacityPairReply {
    pub world_tick: u64,
    pub places: [(u16, u32); 2],
}

#[derive(Debug, PartialEq, Eq)]
pub enum CapacityPairReceipt {
    Matched {
        recorded: CapacityPairReply,
        current_tick: u64,
        current_places: [(u16, u32); 2],
    },
    Conflict,
    /// Never submitted and already evicted cannot be distinguished.
    UnknownOrEvicted,
}

impl NavigationSession {
    /// Set two distinct capacities in one committed navigation checkpoint.
    /// No time advances. An exact older receipt replays even at a later tick.
    /// The tick guard does not identify edits made at the same tick.
    pub fn edit_capacity_pair_at_tick(
        &mut self,
        key: &str,
        expected_tick: u64,
        places: [(u16, u32); 2],
    ) -> Result<CommandOutcome<CapacityPairReply>, AdvanceError> {
        let place_count = self.setup.places.len();
        let digest =
            pair_digest(expected_tick, places, place_count).map_err(CommandError::Apply)?;
        let places = read_pair(&digest[8..8 + PAIR_BYTES], place_count)
            .map_err(CommandError::Apply)?
            .places;
        self.session
            .submit_cooperative(key, digest, |state| {
                let (mut world, counters, controls) = decode(&self.setup, state)?;
                if world.tick() != expected_tick {
                    return Err(NavigationSessionError::CapacityPairTickChanged);
                }
                for (place, limit) in places {
                    world
                        .set_building_limit(usize::from(place), limit)
                        .map_err(NavigationSessionError::World)?;
                }
                *state = encode(&self.setup, &world, counters, controls)?;
                Ok(digest[8..8 + PAIR_BYTES].to_vec())
            })
            .and_then(|outcome| {
                let validate = |bytes: Vec<u8>| {
                    if digest[8..8 + PAIR_BYTES] != bytes {
                        return Err(CommandError::Apply(NavigationSessionError::InvalidState));
                    }
                    read_pair(&bytes, place_count).map_err(CommandError::Apply)
                };
                match outcome {
                    CommandOutcome::Applied(bytes) => validate(bytes).map(CommandOutcome::Applied),
                    CommandOutcome::Replayed(bytes) => {
                        validate(bytes).map(CommandOutcome::Replayed)
                    }
                }
            })
    }

    /// Reconcile an uncertain response from exactly one published checkpoint.
    /// No request is submitted; current limits and the older receipt are
    /// separate observations. Temporary candidates never become authority.
    pub fn check_historical_capacity_pair_receipt(
        path: &Path,
        layout: HistoricalLayout,
        key: &str,
        expected_tick: u64,
        places: [(u16, u32); 2],
    ) -> Result<CapacityPairReceipt, AdvanceError> {
        let (_, candidate) =
            command_checkpoint::read_published_v2(path).map_err(CommandError::Persist)?;
        let setup = historical_candidate_setup(&candidate, layout).map_err(CommandError::Apply)?;
        let count = setup.places.len();
        let digest = pair_digest(expected_tick, places, count).map_err(CommandError::Apply)?;
        let bytes = match candidate.receipts.lookup(key, digest) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(CapacityPairReceipt::UnknownOrEvicted),
            Err(ReceiptError::ConflictingPayload) => return Ok(CapacityPairReceipt::Conflict),
            Err(error) => return Err(CommandError::Receipt(error)),
        };
        let recorded = read_pair(bytes, count).map_err(CommandError::Apply)?;
        let (world, _, _) = decode(&setup, &candidate.state).map_err(CommandError::Apply)?;
        let occupancy = world.mobility().occupancy();
        let mut current_places = recorded.places;
        for (place, limit) in &mut current_places {
            *limit = occupancy
                .building_load(usize::from(*place))
                .ok_or(CommandError::Apply(NavigationSessionError::InvalidState))?
                .capacity;
        }
        Ok(CapacityPairReceipt::Matched {
            recorded,
            current_tick: world.tick(),
            current_places,
        })
    }
}

fn pair_digest(
    expected_tick: u64,
    mut places: [(u16, u32); 2],
    place_count: usize,
) -> Result<[u8; 32], NavigationSessionError> {
    places.sort_unstable_by_key(|row| row.0);
    if !valid_pair(places, place_count) {
        return Err(NavigationSessionError::InvalidSetup);
    }
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(CAPACITY_PAIR_COMMAND);
    digest[8..16].copy_from_slice(&expected_tick.to_le_bytes());
    for (row, (place, limit)) in digest[16..28]
        .as_chunks_mut::<REQUEST_BYTES>()
        .0
        .iter_mut()
        .zip(places)
    {
        row[..2].copy_from_slice(&place.to_le_bytes());
        row[2..].copy_from_slice(&limit.to_le_bytes());
    }
    Ok(digest)
}

fn valid_pair(places: [(u16, u32); 2], place_count: usize) -> bool {
    places[0].0 < places[1].0 && usize::from(places[1].0) < place_count
}

fn read_pair(
    mut bytes: &[u8],
    place_count: usize,
) -> Result<CapacityPairReply, NavigationSessionError> {
    if bytes.len() != PAIR_BYTES {
        return Err(NavigationSessionError::InvalidState);
    }
    let world_tick = u64::from_le_bytes(field(&mut bytes)?);
    let mut places = [(0, 0); 2];
    for row in &mut places {
        *row = (
            u16::from_le_bytes(field(&mut bytes)?),
            u32::from_le_bytes(field(&mut bytes)?),
        );
    }
    if !valid_pair(places, place_count) {
        return Err(NavigationSessionError::InvalidState);
    }
    Ok(CapacityPairReply { world_tick, places })
}

pub(super) fn verified_pair_tick(args: &[u8], response: &[u8], place_count: usize) -> Option<u64> {
    let reply = read_pair(response, place_count).ok()?;
    (args.get(..PAIR_BYTES)? == response && args[PAIR_BYTES..].iter().all(|&b| b == 0))
        .then_some(reply.world_tick)
}

#[cfg(test)]
mod pairing_tests {
    use super::{PAIR_BYTES, verified_pair_tick};

    #[test]
    fn exact_pair_receipt_requires_both_places_and_the_committed_tick() {
        let mut args = [0; 24];
        args[..8].copy_from_slice(&19_u64.to_le_bytes());
        args[8..10].copy_from_slice(&1_u16.to_le_bytes());
        args[10..14].copy_from_slice(&7_u32.to_le_bytes());
        args[14..16].copy_from_slice(&2_u16.to_le_bytes());
        let reply = args[..PAIR_BYTES].to_vec();
        assert_eq!(verified_pair_tick(&args, &reply, 3), Some(19));
        assert_eq!(verified_pair_tick(&args, &reply, 2), None);
        args[20] = 1;
        assert_eq!(verified_pair_tick(&args, &reply, 3), None);
        args[20] = 0;
        args[14] = 1;
        assert_eq!(verified_pair_tick(&args, &args[..PAIR_BYTES], 3), None);
        args[14] = 2;
        args[0] = 18;
        assert_eq!(verified_pair_tick(&args, &reply, 3), None);
    }
}
