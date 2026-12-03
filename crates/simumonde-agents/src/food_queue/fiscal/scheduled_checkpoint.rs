use super::{
    FiscalCycle, FiscalCycleResult, FiscalFileError, FiscalLedger, FiscalWorldCheckpoint, FoodError,
};
use crate::wage::claim_index::PayrollReserves;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMFSCY01";

/// Native scheduled fiscal owner with the exact next 300-second boundary.
/// Daily-only fiscal files are deliberately a different format: a day and
/// timestamp cannot recover the original period alignment without input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledFiscalCheckpoint {
    clock: FiscalCycle,
    fiscal: FiscalWorldCheckpoint,
}

impl ScheduledFiscalCheckpoint {
    pub fn from_parts(
        clock: FiscalCycle,
        fiscal: FiscalWorldCheckpoint,
    ) -> Result<Self, FoodError> {
        fiscal.validate()?;
        if clock.phase().1 != fiscal.world_seconds {
            return Err(FoodError);
        }
        Ok(Self { clock, fiscal })
    }

    pub fn clock(&self) -> FiscalCycle {
        self.clock
    }

    pub fn fiscal(&self) -> &FiscalWorldCheckpoint {
        &self.fiscal
    }

    /// Save a single-writer scoped fiscal image with exact phase. No legacy
    /// World or power-loss durability is implied.
    pub fn save_file(&self, path: &Path) -> Result<(), FiscalFileError> {
        let fiscal = self.fiscal.encode();
        let mut body = Vec::with_capacity(MAGIC.len() + 8 + fiscal.len());
        body.extend_from_slice(MAGIC);
        body.extend_from_slice(&self.clock.last_period().to_le_bytes());
        body.extend_from_slice(&fiscal);
        command_checkpoint::save(path, &body, &CommandReceipts::default())?;
        Ok(())
    }

    pub fn load_file(path: &Path) -> Result<Self, FiscalFileError> {
        let saved = command_checkpoint::load(path)?;
        if !saved.receipts.is_empty() {
            return Err(FiscalFileError::UnexpectedReceipts);
        }
        let bytes = saved.state.strip_prefix(MAGIC).ok_or(FoodError)?;
        let (last, fiscal) = bytes.split_first_chunk().ok_or(FoodError)?;
        let fiscal = FiscalWorldCheckpoint::decode(fiscal)?;
        let clock = FiscalCycle::from_phase(u64::from_le_bytes(*last), fiscal.world_seconds)?;
        Ok(Self::from_parts(clock, fiscal)?)
    }

    /// Run the same 300-second fiscal stage as the linked live economy.
    /// Commit the new phase, accounts and latest levy entries together. Even
    /// an observation between boundaries is saved if its time changes.
    /// Invalid time, deferral or write failure cannot publish anything.
    pub fn advance_and_save(
        &mut self,
        path: &Path,
        now_seconds: u64,
        reserves: &PayrollReserves,
    ) -> Result<FiscalCycleResult, FiscalFileError> {
        let mut next = self.clone();
        let mut ledger = FiscalLedger::from_checkpoint(next.fiscal.public, now_seconds)?;
        let result =
            next.clock
                .advance_firms(now_seconds, &mut ledger, &mut next.fiscal.firms, reserves)?;
        if let FiscalCycleResult::Advanced { entries, .. } = &result {
            if now_seconds != self.fiscal.world_seconds {
                next.fiscal.world_seconds = now_seconds;
                next.fiscal.public = ledger.checkpoint();
                if next.fiscal.public.assessed_day != self.fiscal.public.assessed_day {
                    next.fiscal.last_entries.clone_from(entries);
                }
                next.save_file(path)?;
                *self = next;
            }
        }
        Ok(result)
    }
}
