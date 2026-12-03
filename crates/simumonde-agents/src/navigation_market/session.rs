//! Receipt-bearing owner of the joined navigation and market disk state.
use super::{
    NavigationMarket, NavigationMarketCheckpoint, NavigationMarketError, NavigationMarketFileError,
};
use crate::food_queue::{MarketAvailability, MarketBranch, MarketPeriodPolicy};
use crate::navigation_session::NavigationSetup;
use simumonde_core::command_checkpoint::{CheckpointError, CommandSession};
use simumonde_core::command_receipts::CommandDigest;
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use std::path::Path;

const LEGACY_MAGIC: &[u8; 8] = b"SMNMRC01";
const STATE_MAGIC: &[u8; 8] = b"SMNMRC02";
const PAUSE_DIGEST: &[u8; 8] = b"SMNPAUS1";
const MAX_CLOSE_SLOTS: usize = 8;
const REPLY_BYTES: usize = 33;

#[derive(Clone, Copy)]
pub struct MarketAdvance<'a> {
    pub now_seconds: u64,
    pub policy: MarketPeriodPolicy,
    pub closing_slots: &'a [usize],
}

#[derive(Debug, PartialEq, Eq)]
pub struct NavigationMarketReceipt {
    pub advanced: bool,
    pub simulation_second: u64,
    pub navigation_tick: u64,
    pub payroll_wages: Option<u64>,
    pub procurement_quantity: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct NavigationMarketPauseReceipt {
    pub paused: bool,
    pub changed: bool,
    pub simulation_second: u64,
    pub navigation_tick: u64,
}

#[derive(Debug)]
pub enum NavigationMarketSessionError {
    Paused,
    Storage(CheckpointError),
    State(NavigationMarketFileError),
    Advance(NavigationMarketError),
    InvalidInput,
    InvalidReceipt,
}

pub struct NavigationMarketSession {
    setup: NavigationSetup,
    session: CommandSession,
}

impl NavigationMarketSession {
    /// Initialize a distinct, receipt-bearing checkpoint without overwriting
    /// any existing file. Run one writer and use a private local directory.
    pub fn create(
        path: &Path,
        initial: &NavigationMarket,
    ) -> Result<Self, NavigationMarketSessionError> {
        let session = CommandSession::create(path, encode(initial, false)?)
            .map_err(NavigationMarketSessionError::Storage)?;
        Ok(Self {
            setup: initial.setup.clone(),
            session,
        })
    }

    pub fn open(path: &Path, setup: NavigationSetup) -> Result<Self, NavigationMarketSessionError> {
        let session = CommandSession::open(path).map_err(NavigationMarketSessionError::Storage)?;
        decode(session.state(), setup.clone())?;
        Ok(Self { setup, session })
    }

    pub fn checkpoint(&self) -> Result<NavigationMarketCheckpoint, NavigationMarketSessionError> {
        Ok(decode(self.session.state(), self.setup.clone())?
            .0
            .checkpoint())
    }

    pub fn is_paused(&self) -> Result<bool, NavigationMarketSessionError> {
        Ok(state_body(self.session.state())?.1)
    }

    /// Pause or resume authoritative advancement without consuming time.
    /// The switch and its receipt commit together. Historical replay can
    /// return an old transition result but never reapply the switch.
    pub fn set_paused(
        &mut self,
        key: &str,
        paused: bool,
    ) -> Result<
        CommandOutcome<NavigationMarketPauseReceipt>,
        CommandError<NavigationMarketSessionError, CheckpointError>,
    > {
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(PAUSE_DIGEST);
        digest[8] = u8::from(paused);
        let result = self.session.submit(key, digest, |state| {
            let (active, old_paused) = decode(state, self.setup.clone())?;
            let mut answer = Vec::with_capacity(17);
            answer.push(u8::from(paused) | (u8::from(paused != old_paused) << 1));
            answer.extend_from_slice(&active.time().to_le_bytes());
            answer.extend_from_slice(&active.world.tick().to_le_bytes());
            *state = encode(&active, paused)?;
            Ok(answer)
        })?;
        let parse = |bytes: Vec<u8>| {
            if bytes.len() != 17 || bytes[0] > 3 {
                return Err(CommandError::Apply(
                    NavigationMarketSessionError::InvalidReceipt,
                ));
            }
            let flags = bytes[0];
            let time = <[u8; 8]>::try_from(&bytes[1..9])
                .map_err(|_| CommandError::Apply(NavigationMarketSessionError::InvalidReceipt))?;
            let tick = <[u8; 8]>::try_from(&bytes[9..17])
                .map_err(|_| CommandError::Apply(NavigationMarketSessionError::InvalidReceipt))?;
            Ok(NavigationMarketPauseReceipt {
                paused: flags & 1 != 0,
                changed: flags & 2 != 0,
                simulation_second: u64::from_le_bytes(time),
                navigation_tick: u64::from_le_bytes(tick),
            })
        };
        match result {
            CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(parse(bytes)?)),
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(parse(bytes)?)),
        }
    }

    /// Retained keys return the original result even after time advances.
    /// A successful same-second observation consumes a receipt but does not
    /// advance either domain. Failed commands leave the key retryable.
    /// The at-most-eight closure slots are part of the command in supplied order.
    pub fn submit(
        &mut self,
        key: &str,
        command: MarketAdvance<'_>,
    ) -> Result<
        CommandOutcome<NavigationMarketReceipt>,
        CommandError<NavigationMarketSessionError, CheckpointError>,
    > {
        let digest = fingerprint(command).map_err(CommandError::Apply)?;
        let result = self.session.submit(key, digest, |state| {
            let (mut active, paused) = decode(state, self.setup.clone())?;
            if paused {
                return Err(NavigationMarketSessionError::Paused);
            }
            let report = active
                .advance_to(command.now_seconds, command.policy, command.closing_slots)
                .map_err(NavigationMarketSessionError::Advance)?;
            let payroll = report
                .as_ref()
                .and_then(|step| step.market.as_ref())
                .map(|r| r.market.cash);
            let receipt = NavigationMarketReceipt {
                advanced: report.is_some(),
                simulation_second: active.time(),
                navigation_tick: active.world.tick(),
                payroll_wages: payroll.map(|cash| cash.wages),
                procurement_quantity: payroll.map(|cash| cash.procurement.quantity),
            };
            *state = encode(&active, false)?;
            Ok(encode_reply(&receipt).to_vec())
        })?;
        match result {
            CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(
                decode_reply(&bytes).map_err(CommandError::Apply)?,
            )),
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(
                decode_reply(&bytes).map_err(CommandError::Apply)?,
            )),
        }
    }
}

fn encode(world: &NavigationMarket, paused: bool) -> Result<Vec<u8>, NavigationMarketSessionError> {
    let state = world
        .encode_file_state()
        .map_err(NavigationMarketSessionError::State)?;
    Ok([STATE_MAGIC.as_slice(), &[u8::from(paused)], &state].concat())
}

fn state_body(bytes: &[u8]) -> Result<(&[u8], bool), NavigationMarketSessionError> {
    if let Some(body) = bytes.strip_prefix(LEGACY_MAGIC) {
        return Ok((body, false));
    }
    if let Some((&flag, body)) = bytes
        .strip_prefix(STATE_MAGIC)
        .and_then(|state| state.split_first())
        && flag <= 1
    {
        return Ok((body, flag != 0));
    }
    Err(NavigationMarketSessionError::State(
        NavigationMarketFileError::Malformed,
    ))
}

fn decode(
    bytes: &[u8],
    setup: NavigationSetup,
) -> Result<(NavigationMarket, bool), NavigationMarketSessionError> {
    let (body, paused) = state_body(bytes)?;
    let owner = NavigationMarket::decode_file_state(body, setup)
        .map_err(NavigationMarketSessionError::State)?;
    Ok((owner, paused))
}

// The command has bounded finite fields, so no hash (or collision chance)
// is necessary: this is an injective fixed-width encoding, not authentication.
fn fingerprint(command: MarketAdvance<'_>) -> Result<CommandDigest, NavigationMarketSessionError> {
    use NavigationMarketSessionError::InvalidInput;
    if command.closing_slots.len() > MAX_CLOSE_SLOTS {
        return Err(InvalidInput);
    }
    let time = u32::try_from(command.now_seconds).map_err(|_| InvalidInput)?;
    let policy = command.policy;
    let branch = u8::from(policy.cash.branch == MarketBranch::East);
    let availability = |state| match state {
        MarketAvailability::Absent => 0,
        MarketAvailability::Open => 1,
        MarketAvailability::Closed => 2,
    };
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(LEGACY_MAGIC);
    digest[8..12].copy_from_slice(&time.to_le_bytes());
    digest[12] = branch
        | (u8::from(policy.cash.open) << 1)
        | (u8::from(policy.cash.connected) << 2)
        | (availability(policy.staffing.east) << 3)
        | (availability(policy.staffing.central) << 5);
    digest[13] = command.closing_slots.len() as u8;
    for (i, &slot) in command.closing_slots.iter().enumerate() {
        let offset = 14 + i * 2;
        digest[offset..offset + 2]
            .copy_from_slice(&u16::try_from(slot).map_err(|_| InvalidInput)?.to_le_bytes());
    }
    Ok(digest)
}

fn encode_reply(reply: &NavigationMarketReceipt) -> [u8; REPLY_BYTES] {
    let mut bytes = [0; REPLY_BYTES];
    bytes[0] = u8::from(reply.advanced) | (u8::from(reply.payroll_wages.is_some()) << 1);
    bytes[1..9].copy_from_slice(&reply.simulation_second.to_le_bytes());
    bytes[9..17].copy_from_slice(&reply.navigation_tick.to_le_bytes());
    bytes[17..25].copy_from_slice(&reply.payroll_wages.unwrap_or_default().to_le_bytes());
    bytes[25..33].copy_from_slice(&reply.procurement_quantity.unwrap_or_default().to_le_bytes());
    bytes
}

fn decode_reply(bytes: &[u8]) -> Result<NavigationMarketReceipt, NavigationMarketSessionError> {
    use NavigationMarketSessionError::InvalidReceipt;
    let Some((&flags, fields)) = bytes.split_first() else {
        return Err(InvalidReceipt);
    };
    if bytes.len() != REPLY_BYTES || !matches!(flags, 0 | 1 | 3) {
        return Err(InvalidReceipt);
    }
    let mut values = fields.chunks_exact(8).map(|field| {
        <[u8; 8]>::try_from(field)
            .map(u64::from_le_bytes)
            .map_err(|_| InvalidReceipt)
    });
    let mut next = || values.next().ok_or(InvalidReceipt)?;
    let (time, tick, wages, procurement) = (next()?, next()?, next()?, next()?);
    if flags != 3 && (wages != 0 || procurement != 0) {
        return Err(InvalidReceipt);
    }
    Ok(NavigationMarketReceipt {
        advanced: flags & 1 != 0,
        simulation_second: time,
        navigation_tick: tick,
        payroll_wages: (flags == 3).then_some(wages),
        procurement_quantity: (flags == 3).then_some(procurement),
    })
}
