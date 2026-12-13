//! Withdraw a single observed venue request in the authoritative navigation owner.
use super::{AdvanceError, NavigationSession, NavigationSessionError, decode, encode, field};
use simumonde_core::command_transaction::{CommandError, CommandOutcome};

pub(super) const WAIT_WITHDRAWAL_COMMAND: &[u8; 8] = b"SMNWD001";
const ARGUMENT_BYTES: usize = 22;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaitWithdrawal {
    pub place: u16,
    pub resident: u32,
    pub tick: u64,
    pub first: f64,
}

impl WaitWithdrawal {
    fn request(self, places: usize, population: u16) -> Result<[u8; 32], NavigationSessionError> {
        if usize::from(self.place) >= places
            || !(1..=u32::from(population)).contains(&self.resident)
            || !self.first.is_finite()
            || self.first.is_sign_negative()
        {
            return Err(NavigationSessionError::InvalidSetup);
        }
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(WAIT_WITHDRAWAL_COMMAND);
        digest[8..10].copy_from_slice(&self.place.to_le_bytes());
        digest[10..14].copy_from_slice(&self.resident.to_le_bytes());
        digest[14..22].copy_from_slice(&self.tick.to_le_bytes());
        digest[22..30].copy_from_slice(&self.first.to_bits().to_le_bytes());
        Ok(digest)
    }
}

fn read(mut bytes: &[u8]) -> Result<WaitWithdrawal, NavigationSessionError> {
    if bytes.len() != ARGUMENT_BYTES {
        return Err(NavigationSessionError::InvalidState);
    }
    Ok(WaitWithdrawal {
        place: u16::from_le_bytes(field(&mut bytes)?),
        resident: u32::from_le_bytes(field(&mut bytes)?),
        tick: u64::from_le_bytes(field(&mut bytes)?),
        first: f64::from_bits(u64::from_le_bytes(field(&mut bytes)?)),
    })
}

pub(super) fn verified_tick(
    arguments: &[u8],
    response: &[u8],
    places: usize,
    population: u16,
) -> Option<u64> {
    let reply = read(response).ok()?;
    let request = reply.request(places, population).ok()?;
    (arguments == &request[8..]).then_some(reply.tick)
}

impl NavigationSession {
    /// Remove exactly one observed wait, with no route, position, clock or
    /// capacity edits. A resident may request again on later movement.
    pub fn withdraw_admission_wait(
        &mut self,
        key: &str,
        command: WaitWithdrawal,
    ) -> Result<CommandOutcome<WaitWithdrawal>, AdvanceError> {
        let digest = command
            .request(self.setup.places.len(), self.setup.population)
            .map_err(CommandError::Apply)?;
        let observed = self.session.submit_cooperative(key, digest, |state| {
            let (mut world, counters, controls) = decode(&self.setup, state)?;
            if world.tick() != command.tick {
                return Err(NavigationSessionError::WaitWithdrawalChanged);
            }
            let slot = world
                .mobility()
                .population()
                .agent_ids()
                .iter()
                .position(|id| *id == command.resident)
                .and_then(|slot| u32::try_from(slot).ok())
                .ok_or(NavigationSessionError::InvalidSetup)?;
            if !world.withdraw_exact_admission(usize::from(command.place), slot, command.first) {
                return Err(NavigationSessionError::WaitWithdrawalChanged);
            }
            *state = encode(&self.setup, &world, counters, controls)?;
            Ok(digest[8..8 + ARGUMENT_BYTES].to_vec())
        })?;
        let checked = |bytes: Vec<u8>| {
            if bytes != digest[8..8 + ARGUMENT_BYTES] {
                return Err(CommandError::Apply(NavigationSessionError::InvalidState));
            }
            read(&bytes).map_err(CommandError::Apply)
        };
        match observed {
            CommandOutcome::Applied(bytes) => checked(bytes).map(CommandOutcome::Applied),
            CommandOutcome::Replayed(bytes) => checked(bytes).map(CommandOutcome::Replayed),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WaitWithdrawalReceipt {
    Matched {
        recorded: WaitWithdrawal,
        current_tick: u64,
    },
    Conflict,
    UnknownOrEvicted,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoricalWaitObservation {
    pub tick: u64,
    pub time: f64,
    pub request: Option<(f64, f64)>,
}

impl NavigationSession {
    /// Read one exact resident's request (first arrival and last contact)
    /// from a published historical navigation cut, without opening a writer.
    /// No request is inferred from proximity or a prior command receipt.
    pub fn historical_wait_observation(
        path: &std::path::Path,
        layout: super::HistoricalLayout,
        place: u16,
        resident: u32,
    ) -> Result<HistoricalWaitObservation, AdvanceError> {
        let (_, candidate) = simumonde_core::command_checkpoint::read_published_v2(path)
            .map_err(CommandError::Persist)?;
        let setup =
            super::historical_candidate_setup(&candidate, layout).map_err(CommandError::Apply)?;
        if usize::from(place) >= setup.places.len()
            || !(1..=u32::from(setup.population)).contains(&resident)
        {
            return Err(CommandError::Apply(NavigationSessionError::InvalidSetup));
        }
        let (world, _, _) = decode(&setup, &candidate.state).map_err(CommandError::Apply)?;
        let mobility = world.mobility();
        let slot = mobility
            .population()
            .agent_ids()
            .iter()
            .position(|id| *id == resident)
            .and_then(|slot| u32::try_from(slot).ok())
            .ok_or(CommandError::Apply(NavigationSessionError::InvalidSetup))?;
        let queue = mobility
            .occupancy()
            .queue(usize::from(place))
            .ok_or(CommandError::Apply(NavigationSessionError::InvalidState))?;
        Ok(HistoricalWaitObservation {
            tick: world.tick(),
            time: world.time(),
            request: queue
                .exact_request(slot)
                .map(|request| (request.first, request.last)),
        })
    }

    /// Recover an exact retained withdrawal receipt without applying it again.
    pub fn check_historical_wait_withdrawal(
        path: &std::path::Path,
        layout: super::HistoricalLayout,
        key: &str,
        command: WaitWithdrawal,
    ) -> Result<WaitWithdrawalReceipt, AdvanceError> {
        use simumonde_core::{command_checkpoint, command_receipts::ReceiptError};
        let (_, candidate) =
            command_checkpoint::read_published_v2(path).map_err(CommandError::Persist)?;
        let setup =
            super::historical_candidate_setup(&candidate, layout).map_err(CommandError::Apply)?;
        let digest = command
            .request(setup.places.len(), setup.population)
            .map_err(CommandError::Apply)?;
        let bytes = match candidate.receipts.lookup(key, digest) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(WaitWithdrawalReceipt::UnknownOrEvicted),
            Err(ReceiptError::ConflictingPayload) => return Ok(WaitWithdrawalReceipt::Conflict),
            Err(error) => return Err(CommandError::Receipt(error)),
        };
        let recorded = read(bytes).map_err(CommandError::Apply)?;
        let (world, _, _) = decode(&setup, &candidate.state).map_err(CommandError::Apply)?;
        Ok(WaitWithdrawalReceipt::Matched {
            recorded,
            current_tick: world.tick(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn withdrawal_receipt_requires_exact_observed_request() {
        let cmd = WaitWithdrawal {
            place: 1,
            resident: 4,
            tick: 20,
            first: 12.5,
        };
        let request = cmd.request(2, 4).unwrap();
        let reply = &request[8..8 + ARGUMENT_BYTES];
        assert_eq!(verified_tick(&request[8..], reply, 2, 4), Some(20));
        assert_eq!(verified_tick(&request[8..], reply, 1, 4), None);
        assert_eq!(verified_tick(&request[8..], reply, 2, 3), None);
        assert!(WaitWithdrawal { first: -0.0, ..cmd }.request(2, 4).is_err());
        let mut bad = request;
        bad[22] ^= 1;
        assert_eq!(verified_tick(&bad[8..], reply, 2, 4), None);
        bad = request;
        bad[31] = 1;
        assert_eq!(verified_tick(&bad[8..], reply, 2, 4), None);
    }
}
