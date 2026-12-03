use super::{
    RegionalPayrollPolicy, RegionalPayrollStep, RegionalSupply, RegionalSupplyCheckpoint,
    RegionalSupplyError, RegionalSupplyFileError, disk,
};
use crate::food_queue::{FoodError, MarketPeriodCheckpoint, MarketPeriodRuntime};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMRSPY01";

/// Single-writer native owner for a linked regional corridor and its live
/// market runtime. Both accounts, road closures, scarcity and exact period
/// phase are committed in one checksummed file. No whole World or power-loss
/// recovery guarantee is implied.
pub struct RegionalPayrollFile {
    pub(super) supply: RegionalSupply,
    pub(super) runtime: MarketPeriodRuntime,
}

impl RegionalPayrollFile {
    pub fn from_checkpoints(
        supply: RegionalSupplyCheckpoint,
        runtime: MarketPeriodCheckpoint,
    ) -> Result<Self, RegionalSupplyFileError> {
        if supply.branch != runtime.state.branch
            || supply.market != runtime.state.market
            || supply.farm != runtime.state.supplier
        {
            return Err(RegionalSupplyFileError::InvalidFrame);
        }
        Ok(Self {
            supply: RegionalSupply::from_checkpoint(supply)?,
            runtime: MarketPeriodRuntime::from_checkpoint(runtime).map_err(market_error)?,
        })
    }

    pub fn checkpoints(&self) -> (RegionalSupplyCheckpoint, MarketPeriodCheckpoint) {
        (self.supply.checkpoint(), self.runtime.checkpoint())
    }

    pub fn supply_route(&self) -> Result<Vec<u8>, RegionalSupplyFileError> {
        Ok(self.supply.supply_route()?)
    }

    pub fn save_file(&self, path: &Path) -> Result<(), RegionalSupplyFileError> {
        command_checkpoint::save(path, &self.state_bytes()?, &CommandReceipts::default())?;
        Ok(())
    }

    pub(super) fn state_bytes(&self) -> Result<Vec<u8>, RegionalSupplyFileError> {
        let marker = self.runtime.checkpoint().state.clock.last_period();
        let regional = disk::encode(&self.supply.checkpoint(), Some(marker));
        let market = self.runtime.period_state_bytes().map_err(market_error)?;
        let regional_len =
            u16::try_from(regional.len()).map_err(|_| RegionalSupplyFileError::InvalidFrame)?;
        let mut frame = Vec::with_capacity(MAGIC.len() + 2 + regional.len() + market.len());
        frame.extend_from_slice(MAGIC);
        frame.extend_from_slice(&regional_len.to_le_bytes());
        frame.extend_from_slice(&regional);
        frame.extend_from_slice(&market);
        Ok(frame)
    }

    pub fn open_file(path: &Path) -> Result<Self, RegionalSupplyFileError> {
        let container = command_checkpoint::load(path)?;
        if !container.receipts.is_empty() {
            return Err(RegionalSupplyFileError::UnexpectedReceipts);
        }
        Self::from_state_bytes(&container.state)
    }

    pub(super) fn from_state_bytes(data: &[u8]) -> Result<Self, RegionalSupplyFileError> {
        use RegionalSupplyFileError::InvalidFrame;
        let bytes = data.strip_prefix(MAGIC).ok_or(InvalidFrame)?;
        let (size, records) = bytes.split_first_chunk().ok_or(InvalidFrame)?;
        let (regional, market) = records
            .split_at_checked(usize::from(u16::from_le_bytes(*size)))
            .ok_or(InvalidFrame)?;
        let (supply, marker) = disk::decode(regional)?;
        let runtime = MarketPeriodRuntime::from_period_state_bytes(market).map_err(market_error)?;
        let snapshot = runtime.checkpoint();
        if marker != Some(snapshot.state.clock.last_period())
            || supply.branch != snapshot.state.branch
            || supply.market != snapshot.state.market
            || supply.farm != snapshot.state.supplier
        {
            return Err(InvalidFrame);
        }
        Ok(Self {
            supply: RegionalSupply::from_checkpoint(supply)?,
            runtime,
        })
    }

    /// Commit a road work edit independently of the payroll clock.
    pub fn set_closed_and_save(
        &mut self,
        path: &Path,
        a: u8,
        b: u8,
        closed: bool,
    ) -> Result<bool, RegionalSupplyFileError> {
        let (supply, runtime) = self.checkpoints();
        let mut next = Self::from_checkpoints(supply, runtime)?;
        let changed = next.supply.set_closed(a, b, closed)?;
        if changed {
            next.save_file(path)?;
            *self = next;
        }
        Ok(changed)
    }

    /// Stage a real linked period using current closures. A failed write
    /// leaves both live owners unchanged. Equal observations never perform
    /// another payroll or shipment; changed subperiod time is persisted.
    pub fn advance_and_save(
        &mut self,
        path: &Path,
        now_seconds: u64,
        policy: RegionalPayrollPolicy,
        closing_slots: &[usize],
    ) -> Result<Option<RegionalPayrollStep>, RegionalSupplyFileError> {
        let (supply, runtime) = self.checkpoints();
        let before = runtime.state.clock.phase().1;
        let mut next = Self::from_checkpoints(supply, runtime)?;
        let outcome = next.supply.advance_linked_payroll(
            &mut next.runtime,
            now_seconds,
            policy,
            closing_slots,
        )?;
        if now_seconds != before {
            next.save_file(path)?;
            *self = next;
        }
        Ok(outcome)
    }
}

fn market_error(error: FoodError) -> RegionalSupplyFileError {
    RegionalSupplyError::Account(error).into()
}
