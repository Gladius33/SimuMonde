use super::PayrollCheckpoint;
use crate::wage::claim_index::{ClaimIndex, PayrollSettlement};
use crate::work::WorkError;
use simumonde_core::command_checkpoint::{self, CheckpointError};
use simumonde_core::command_receipts::CommandReceipts;
use std::path::Path;

#[derive(Debug)]
pub enum PayrollDiskError {
    Payroll(WorkError),
    Storage(CheckpointError),
    UnexpectedReceipts,
}

impl From<WorkError> for PayrollDiskError {
    fn from(error: WorkError) -> Self {
        Self::Payroll(error)
    }
}

impl From<CheckpointError> for PayrollDiskError {
    fn from(error: CheckpointError) -> Self {
        Self::Storage(error)
    }
}

impl PayrollCheckpoint {
    /// Write a validated native payroll checkpoint using the shared bounded
    /// checkpoint container and same-directory staged replacement.
    /// This does not claim power-loss recovery or support concurrent writers.
    pub fn save_file(&self, path: &Path) -> Result<(), PayrollDiskError> {
        let bytes = self.encode_v1()?;
        command_checkpoint::save(path, &bytes, &CommandReceipts::default())?;
        Ok(())
    }

    /// Reopen a payroll-only container. Do not ignore command receipts:
    /// their presence indicates the file may belong to a different owner.
    pub fn load_file(path: &Path) -> Result<Self, PayrollDiskError> {
        let saved = command_checkpoint::load(path)?;
        if !saved.receipts.is_empty() {
            return Err(PayrollDiskError::UnexpectedReceipts);
        }
        Ok(Self::decode_v1(&saved.state)?)
    }

    /// Settle a subset of debtors from the committed file, in the order
    /// requested, and return the amounts in that same order. Accounts outside
    /// the request and the snapshot's original debtor order are preserved.
    /// No replacement is made if validation fails or nothing is paid; no
    /// amounts are returned until a replacement succeeds. The caller must
    /// serialize access to the file.
    pub fn settle_file_batch(
        path: &Path,
        ordered_firms: &[crate::wage::Firm],
    ) -> Result<Vec<u64>, PayrollDiskError> {
        let checkpoint = Self::load_file(path)?;
        if ordered_firms.len() > checkpoint.accounts.len() {
            return Err(WorkError.into());
        }
        let mut positions = Vec::with_capacity(ordered_firms.len());
        let mut selected = Vec::with_capacity(ordered_firms.len());
        for &firm in ordered_firms {
            let position = checkpoint
                .accounts
                .iter()
                .position(|row| row.firm == firm)
                .ok_or(WorkError)?;
            if positions.contains(&position) {
                return Err(WorkError.into());
            }
            positions.push(position);
            selected.push(checkpoint.accounts[position]);
        }

        let (_, mut claims) = checkpoint.validated_index()?;
        let mut wallets = checkpoint.wallets;
        let payments = claims.settle_batch(&mut selected, &mut wallets)?;
        if payments.iter().any(|&paid| paid != 0) {
            let mut accounts = checkpoint.accounts;
            for (position, updated) in positions.into_iter().zip(selected) {
                accounts[position] = updated;
            }
            Self::capture(&claims, &accounts, &wallets)?.save_file(path)?;
        }
        Ok(payments)
    }

    /// Settle the selected debtors in their supplied order, then commit a
    /// replacement checkpoint and publish accounts, debts and wallets only
    /// after writing succeeds. This saves the complete supplied payroll even
    /// when no payment is made. The caller serializes access to the path.
    pub fn settle_and_save(
        path: &Path,
        claims: &mut ClaimIndex,
        accounts: &mut [PayrollSettlement],
        wallets: &mut [u16],
    ) -> Result<Vec<u64>, PayrollDiskError> {
        let snapshot = Self::capture(claims, accounts, wallets)?;
        let (_, mut staged_claims) = snapshot.validated_index()?;
        let mut staged_accounts = snapshot.accounts;
        let mut staged_wallets = snapshot.wallets;
        let payments = staged_claims.settle_batch(&mut staged_accounts, &mut staged_wallets)?;
        Self::capture(&staged_claims, &staged_accounts, &staged_wallets)?.save_file(path)?;

        *claims = staged_claims;
        accounts.copy_from_slice(&staged_accounts);
        wallets.copy_from_slice(&staged_wallets);
        Ok(payments)
    }
}
