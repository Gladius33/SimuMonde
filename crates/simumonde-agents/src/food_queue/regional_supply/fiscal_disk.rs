use super::{
    RegionalFiscalAdvance, RegionalPayrollFile, RegionalPayrollPolicy, RegionalSupplyCheckpoint,
    RegionalSupplyFileError,
};
use crate::food_queue::{
    FoodError, MarketPeriodCheckpoint,
    fiscal::{DailyLevy, FiscalLedger, FiscalWorldCheckpoint},
};
use crate::wage::Firm;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMRSFY01";

#[derive(Debug)]
pub enum RegionalFiscalFileError {
    Regional(RegionalSupplyFileError),
    Fiscal(FoodError),
    Storage(command_checkpoint::CheckpointError),
    InvalidFrame,
    UnexpectedReceipts,
}

impl From<RegionalSupplyFileError> for RegionalFiscalFileError {
    fn from(error: RegionalSupplyFileError) -> Self {
        Self::Regional(error)
    }
}

impl From<command_checkpoint::CheckpointError> for RegionalFiscalFileError {
    fn from(error: command_checkpoint::CheckpointError) -> Self {
        Self::Storage(error)
    }
}

/// One native file owner for the live regional market, payroll, and daily
/// tax boundary. It retains cash and levy receipts for the latest committed
/// period, not the complete historical World or a payment journal.
pub struct RegionalFiscalFile {
    linked: RegionalPayrollFile,
    fiscal: FiscalWorldCheckpoint,
}

impl RegionalFiscalFile {
    pub fn from_checkpoints(
        supply: RegionalSupplyCheckpoint,
        market: MarketPeriodCheckpoint,
        fiscal: FiscalWorldCheckpoint,
    ) -> Result<Self, RegionalFiscalFileError> {
        let linked = RegionalPayrollFile::from_checkpoints(supply, market)?;
        let owner = Self { linked, fiscal };
        owner.validate_scope()?;
        Ok(owner)
    }

    pub fn checkpoints(
        &self,
    ) -> (
        RegionalSupplyCheckpoint,
        MarketPeriodCheckpoint,
        FiscalWorldCheckpoint,
    ) {
        let (supply, market) = self.linked.checkpoints();
        (supply, market, self.fiscal.clone())
    }

    fn validate_scope(&self) -> Result<(), RegionalFiscalFileError> {
        use RegionalFiscalFileError::InvalidFrame;
        self.fiscal
            .validate()
            .map_err(RegionalFiscalFileError::Fiscal)?;
        let (supply, market) = self.linked.checkpoints();
        if self.fiscal.world_seconds != market.state.clock.phase().1
            || self.fiscal.public.ledger_seq < market.state.market.ledger_seq
        {
            return Err(InvalidFrame);
        }
        let cash = |firm| {
            self.fiscal
                .firms
                .iter()
                .find(|f| f.firm == firm)
                .map(|f| f.cash)
        };
        if cash(Firm::Farm) != Some(supply.farm.cash)
            || cash(supply.branch.firm()) != Some(supply.market.cash)
            || cash(Firm::Clinic).is_none()
        {
            return Err(InvalidFrame);
        }
        Ok(())
    }

    /// Save a single-writer image via the shared checksummed staging
    /// container. It does not imply power-loss recovery.
    pub fn save_file(&self, path: &Path) -> Result<(), RegionalFiscalFileError> {
        self.validate_scope()?;
        let linked = self.linked.state_bytes()?;
        let fiscal = self.fiscal.encode();
        let size =
            u32::try_from(linked.len()).map_err(|_| RegionalFiscalFileError::InvalidFrame)?;
        let mut frame = Vec::with_capacity(MAGIC.len() + 4 + linked.len() + fiscal.len());
        frame.extend_from_slice(MAGIC);
        frame.extend_from_slice(&size.to_le_bytes());
        frame.extend_from_slice(&linked);
        frame.extend_from_slice(&fiscal);
        command_checkpoint::save(path, &frame, &CommandReceipts::default())?;
        Ok(())
    }

    pub fn open_file(path: &Path) -> Result<Self, RegionalFiscalFileError> {
        use RegionalFiscalFileError::InvalidFrame;
        let container = command_checkpoint::load(path)?;
        if !container.receipts.is_empty() {
            return Err(RegionalFiscalFileError::UnexpectedReceipts);
        }
        let frame = container.state.strip_prefix(MAGIC).ok_or(InvalidFrame)?;
        let (size, frame) = frame.split_first_chunk().ok_or(InvalidFrame)?;
        let size = usize::try_from(u32::from_le_bytes(*size)).map_err(|_| InvalidFrame)?;
        let (linked, fiscal) = frame.split_at_checked(size).ok_or(InvalidFrame)?;
        let candidate = Self {
            linked: RegionalPayrollFile::from_state_bytes(linked)?,
            fiscal: FiscalWorldCheckpoint::decode(fiscal)
                .map_err(RegionalFiscalFileError::Fiscal)?,
        };
        candidate.validate_scope()?;
        Ok(candidate)
    }

    /// Persist a roadwork edit without moving the regional payroll boundary.
    pub fn set_closed_and_save(
        &mut self,
        path: &Path,
        a: u8,
        b: u8,
        closed: bool,
    ) -> Result<bool, RegionalFiscalFileError> {
        let (supply, market, fiscal) = self.checkpoints();
        let mut next = Self::from_checkpoints(supply, market, fiscal)?;
        let changed = next
            .linked
            .supply
            .set_closed(a, b, closed)
            .map_err(RegionalSupplyFileError::from)?;
        if changed {
            next.save_file(path)?;
            *self = next;
        }
        Ok(changed)
    }

    /// Commit the actual route, payroll and fiscal transition, including
    /// its shared observation time. Deferred or failed writes leave both
    /// the in-memory owner and its committed file untouched.
    pub fn advance_and_save(
        &mut self,
        path: &Path,
        now_seconds: u64,
        policy: RegionalPayrollPolicy,
        closing_slots: &[usize],
    ) -> Result<RegionalFiscalAdvance, RegionalFiscalFileError> {
        let (supply, market, fiscal) = self.checkpoints();
        let firm = supply.branch.firm();
        let mut next = Self::from_checkpoints(supply, market, fiscal)?;
        let mut ledger = FiscalLedger::from_checkpoint(next.fiscal.public, now_seconds)
            .map_err(RegionalFiscalFileError::Fiscal)?;
        let mut other_firms: Vec<_> = next
            .fiscal
            .firms
            .iter()
            .copied()
            .filter(|f| f.firm != Firm::Farm && f.firm != firm)
            .collect();
        let result = next
            .linked
            .supply
            .advance_linked_fiscal(
                &mut next.linked.runtime,
                &mut ledger,
                &mut other_firms,
                now_seconds,
                policy,
                closing_slots,
            )
            .map_err(RegionalSupplyFileError::from)?;

        if matches!(result, RegionalFiscalAdvance::Deferred { .. })
            || now_seconds == self.fiscal.world_seconds
        {
            return Ok(result);
        }
        next.fiscal.world_seconds = now_seconds;
        next.fiscal.public = ledger.checkpoint();
        if let RegionalFiscalAdvance::Committed(report) = &result {
            next.fiscal.last_entries = match &report.tax {
                DailyLevy::Collected { entries, .. } => entries.clone(),
                _ => Vec::new(),
            };
            let (supply, market) = next.linked.checkpoints();
            let mut other = other_firms.into_iter();
            for f in &mut next.fiscal.firms {
                if f.firm == Firm::Farm {
                    f.cash = supply.farm.cash;
                    f.operating = true;
                } else if f.firm == firm {
                    f.cash = supply.market.cash;
                    f.operating = policy.market_open && !market.state.debtor.liquidating;
                } else if let Some(value) = other.next() {
                    *f = value;
                } else {
                    return Err(RegionalFiscalFileError::InvalidFrame);
                }
            }
        }
        next.save_file(path)?;
        *self = next;
        Ok(result)
    }
}
