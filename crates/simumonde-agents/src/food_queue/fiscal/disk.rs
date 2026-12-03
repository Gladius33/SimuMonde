use super::{
    DailyLevy, FIRM_ORDER, FiscalCheckpoint, FiscalLedger, FoodError, LevyEntry, MAX_ACCOUNT_VALUE,
    TaxableFirm, firm_code, validated_positions,
};
use crate::wage::{Firm, claim_index::PayrollReserves};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMFISC01";
const FIXED: usize = MAGIC.len() + 2 + 5 * 8;
const FIRM_ROW: usize = 1 + 8 + 1;
const ENTRY_ROW: usize = 1 + 8 + 8;

#[derive(Debug)]
pub enum FiscalFileError {
    State(FoodError),
    Storage(command_checkpoint::CheckpointError),
    UnexpectedReceipts,
}

impl From<FoodError> for FiscalFileError {
    fn from(error: FoodError) -> Self {
        Self::State(error)
    }
}

impl From<command_checkpoint::CheckpointError> for FiscalFileError {
    fn from(error: command_checkpoint::CheckpointError) -> Self {
        Self::Storage(error)
    }
}

/// A bounded snapshot of the daily levy owner, with actual firm cash and
/// public account balances. Only the most recent levy entries are retained;
/// the owner supplies payroll eligibility and clocks for later assessments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiscalWorldCheckpoint {
    pub world_seconds: u64,
    pub public: FiscalCheckpoint,
    pub firms: Vec<TaxableFirm>,
    pub last_entries: Vec<LevyEntry>,
}

impl FiscalWorldCheckpoint {
    pub(in crate::food_queue) fn validate(&self) -> Result<(), FoodError> {
        FiscalLedger::from_checkpoint(self.public, self.world_seconds)?;
        let positions = validated_positions(&self.firms)?;
        if self.last_entries.len() > FIRM_ORDER.len() {
            return Err(FoodError);
        }
        let mut sequence = self
            .public
            .ledger_seq
            .checked_sub(self.last_entries.len() as u64)
            .ok_or(FoodError)?;
        let mut previous = None;
        let mut total = 0u64;
        for entry in &self.last_entries {
            let code = firm_code(entry.firm);
            sequence += 1;
            if entry.sequence != sequence
                || entry.amount == 0
                || entry.amount > MAX_ACCOUNT_VALUE
                || previous.is_some_and(|p| p >= code)
                || positions[code].is_none()
            {
                return Err(FoodError);
            }
            total += entry.amount;
            previous = Some(code);
        }
        if total > self.public.revenue {
            return Err(FoodError);
        }
        Ok(())
    }

    /// Save a single-writer, native fiscal slice. The shared core container
    /// provides framing and staged replacement, not a power-loss journal.
    pub fn save_file(&self, path: &Path) -> Result<(), FiscalFileError> {
        self.validate()?;
        command_checkpoint::save(path, &self.encode(), &CommandReceipts::default())?;
        Ok(())
    }

    pub fn load_file(path: &Path) -> Result<Self, FiscalFileError> {
        let saved = command_checkpoint::load(path)?;
        if !saved.receipts.is_empty() {
            return Err(FiscalFileError::UnexpectedReceipts);
        }
        Ok(Self::decode(&saved.state)?)
    }

    /// Assess on a committed day crossing using the shared payroll reserve
    /// data, then replace the file before publishing the new live balances.
    /// A retry on the same day does not transfer or write again; neither
    /// arithmetic deferral nor a write failure consumes the day.
    pub fn assess_and_save(
        &mut self,
        path: &Path,
        world_seconds: u64,
        payroll: &PayrollReserves,
    ) -> Result<DailyLevy, FiscalFileError> {
        self.validate()?;
        if world_seconds < self.world_seconds {
            return Err(FoodError.into());
        }
        let mut next = self.clone();
        let mut ledger = FiscalLedger::from_checkpoint(self.public, world_seconds)?;
        let result = ledger.assess(world_seconds, world_seconds, &mut next.firms, payroll)?;
        if let DailyLevy::Collected { entries, .. } = &result {
            next.world_seconds = world_seconds;
            next.public = ledger.checkpoint();
            next.last_entries.clone_from(entries);
            next.save_file(path)?;
            *self = next;
        }
        Ok(result)
    }

    pub(in crate::food_queue) fn encode(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(
            FIXED + self.firms.len() * FIRM_ROW + self.last_entries.len() * ENTRY_ROW,
        );
        data.extend_from_slice(MAGIC);
        data.push(self.firms.len() as u8);
        data.push(self.last_entries.len() as u8);
        for value in [
            self.world_seconds,
            self.public.assessed_day,
            self.public.treasury,
            self.public.revenue,
            self.public.ledger_seq,
        ] {
            data.extend_from_slice(&value.to_le_bytes());
        }
        for f in &self.firms {
            data.push(firm_code(f.firm) as u8);
            data.extend_from_slice(&f.cash.to_le_bytes());
            data.push(u8::from(f.operating));
        }
        for e in &self.last_entries {
            data.push(firm_code(e.firm) as u8);
            data.extend_from_slice(&e.amount.to_le_bytes());
            data.extend_from_slice(&e.sequence.to_le_bytes());
        }
        data
    }

    pub(in crate::food_queue) fn decode(data: &[u8]) -> Result<Self, FoodError> {
        let mut bytes = data.strip_prefix(MAGIC).ok_or(FoodError)?;
        let n = usize::from(field::<1>(&mut bytes)?[0]);
        let m = usize::from(field::<1>(&mut bytes)?[0]);
        if n > FIRM_ORDER.len() || m > n || data.len() != FIXED + n * FIRM_ROW + m * ENTRY_ROW {
            return Err(FoodError);
        }
        let world_seconds = u64::from_le_bytes(field(&mut bytes)?);
        let public = FiscalCheckpoint {
            assessed_day: u64::from_le_bytes(field(&mut bytes)?),
            treasury: u64::from_le_bytes(field(&mut bytes)?),
            revenue: u64::from_le_bytes(field(&mut bytes)?),
            ledger_seq: u64::from_le_bytes(field(&mut bytes)?),
        };
        let mut firms = Vec::with_capacity(n);
        for _ in 0..n {
            let firm = read_firm(&mut bytes)?;
            let cash = u64::from_le_bytes(field(&mut bytes)?);
            let operating = match field::<1>(&mut bytes)?[0] {
                0 => false,
                1 => true,
                _ => return Err(FoodError),
            };
            firms.push(TaxableFirm {
                firm,
                cash,
                operating,
            });
        }
        let mut last_entries = Vec::with_capacity(m);
        for _ in 0..m {
            last_entries.push(LevyEntry {
                firm: read_firm(&mut bytes)?,
                amount: u64::from_le_bytes(field(&mut bytes)?),
                sequence: u64::from_le_bytes(field(&mut bytes)?),
            });
        }
        let checkpoint = Self {
            world_seconds,
            public,
            firms,
            last_entries,
        };
        checkpoint.validate()?;
        Ok(checkpoint)
    }
}

fn field<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], FoodError> {
    let (a, rest) = bytes.split_first_chunk().ok_or(FoodError)?;
    *bytes = rest;
    Ok(*a)
}

fn read_firm(bytes: &mut &[u8]) -> Result<Firm, FoodError> {
    let code = usize::from(field::<1>(bytes)?[0]);
    FIRM_ORDER.get(code).copied().ok_or(FoodError)
}
