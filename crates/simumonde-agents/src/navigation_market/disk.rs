//! Single bounded envelope around native market and navigation subrecords.
use super::{NavigationMarket, NavigationMarketError, fresh_world};
use crate::food_queue::{FoodError, MarketPeriodRuntime};
use crate::mobility::NavigationFileError;
use crate::navigation_session::NavigationSetup;
use simumonde_core::command_checkpoint::{self, CheckpointError};
use simumonde_core::command_receipts::CommandReceipts;
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMNVMK01";
const HEADER_BYTES: usize = MAGIC.len() + 4 + 8 + 4 + 4;
const MAX_FILE_STATE: usize = 2 * 1024 * 1024;
const MAX_MARKET_STATE: usize = 128 * 1024;

#[derive(Debug)]
pub enum NavigationMarketFileError {
    Storage(CheckpointError),
    Malformed,
    TooLarge,
    UnexpectedReceipts,
    WrongScope,
    Navigation(NavigationFileError),
    Market(FoodError),
    Coordinator(NavigationMarketError),
}

impl NavigationMarket {
    /// Stage the whole pair in one checksummed file and replace the old
    /// checkpoint together. This does not save other domains or guarantee
    /// power-loss recovery; use one writer and a private local directory.
    pub fn save_file(&self, path: &Path) -> Result<(), NavigationMarketFileError> {
        let data = self.encode_file_state()?;
        command_checkpoint::save(path, &data, &CommandReceipts::default())
            .map_err(NavigationMarketFileError::Storage)
    }

    pub(super) fn encode_file_state(&self) -> Result<Vec<u8>, NavigationMarketFileError> {
        let navigation = self
            .world
            .navigation_state_bytes()
            .map_err(NavigationMarketFileError::Navigation)?;
        let market = self
            .market
            .period_state_bytes()
            .map_err(NavigationMarketFileError::Market)?;
        check_lengths(navigation.len(), market.len())?;
        let seed = self.setup.seed.to_le_bytes();
        let time = self.time().to_le_bytes();
        let nav_len = (navigation.len() as u32).to_le_bytes();
        let market_len = (market.len() as u32).to_le_bytes();
        Ok([
            MAGIC.as_slice(),
            &seed,
            &time,
            &nav_len,
            &market_len,
            &navigation,
            &market,
        ]
        .concat())
    }

    /// Read and validate both sections and their shared simulation timestamp
    /// before returning a fresh coordinator for the given setup.
    pub fn open_file(
        path: &Path,
        setup: NavigationSetup,
    ) -> Result<Self, NavigationMarketFileError> {
        let container =
            command_checkpoint::load(path).map_err(NavigationMarketFileError::Storage)?;
        if !container.receipts.is_empty() {
            return Err(NavigationMarketFileError::UnexpectedReceipts);
        }
        Self::decode_file_state(&container.state, setup)
    }

    pub(super) fn decode_file_state(
        state: &[u8],
        setup: NavigationSetup,
    ) -> Result<Self, NavigationMarketFileError> {
        if state.len() > MAX_FILE_STATE {
            return Err(NavigationMarketFileError::TooLarge);
        }
        let mut bytes = state
            .strip_prefix(MAGIC)
            .ok_or(NavigationMarketFileError::Malformed)?;
        let seed = u32::from_le_bytes(field(&mut bytes)?);
        if seed != setup.seed {
            return Err(NavigationMarketFileError::WrongScope);
        }
        let time = u64::from_le_bytes(field(&mut bytes)?);
        let nav_len = u32::from_le_bytes(field(&mut bytes)?) as usize;
        let market_len = u32::from_le_bytes(field(&mut bytes)?) as usize;
        check_lengths(nav_len, market_len)?;
        if bytes.len() != nav_len + market_len {
            return Err(NavigationMarketFileError::Malformed);
        }
        let (nav, market) = bytes.split_at(nav_len);
        let mut world = fresh_world(&setup).map_err(NavigationMarketFileError::Coordinator)?;
        world
            .restore_navigation_state_bytes(nav)
            .map_err(NavigationMarketFileError::Navigation)?;
        let market = MarketPeriodRuntime::from_period_state_bytes(market)
            .map_err(NavigationMarketFileError::Market)?;
        let candidate = Self::from_subsystems(setup, world, market)
            .map_err(NavigationMarketFileError::Coordinator)?;
        if candidate.time() != time {
            return Err(NavigationMarketFileError::Malformed);
        }
        Ok(candidate)
    }

    /// Restore the same authored layout, seed and market branch as the
    /// running owner, leaving it untouched on any failure.
    pub fn restore_file(&mut self, path: &Path) -> Result<(), NavigationMarketFileError> {
        let candidate = Self::open_file(path, self.setup.clone())?;
        if candidate.market.checkpoint().state.branch != self.market.checkpoint().state.branch {
            return Err(NavigationMarketFileError::WrongScope);
        }
        *self = candidate;
        Ok(())
    }
}

fn check_lengths(nav: usize, market: usize) -> Result<(), NavigationMarketFileError> {
    if nav == 0 || market == 0 {
        return Err(NavigationMarketFileError::Malformed);
    }
    if market > MAX_MARKET_STATE
        || nav
            .checked_add(market)
            .is_none_or(|sum| sum > MAX_FILE_STATE - HEADER_BYTES)
    {
        return Err(NavigationMarketFileError::TooLarge);
    }
    Ok(())
}

fn field<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], NavigationMarketFileError> {
    let (value, rest) = bytes
        .split_first_chunk()
        .ok_or(NavigationMarketFileError::Malformed)?;
    *bytes = rest;
    Ok(*value)
}
