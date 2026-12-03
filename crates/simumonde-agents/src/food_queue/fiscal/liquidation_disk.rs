//! Single-writer native liquidation checkpoint, not a World save.
use super::{
    FiscalCheckpoint, FiscalFileError, FiscalLedger, FoodError, PublicLiquidationSettlement,
};
use crate::wage::{
    Firm,
    claim_index::{ClaimIndex, ClosedPayrollWork, PayrollSettlement},
    payroll_checkpoint::{PayrollCheckpoint, PayrollWorkCheckpoint, PayrollWorkColumns},
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMLIQP01";

pub struct PublicLiquidationPayroll<'a> {
    pub firm: Firm,
    /// Full captured payroll owner scope, including other debtors' claims.
    pub accounts: &'a mut [PayrollSettlement],
    pub claims: &'a mut ClaimIndex,
    pub work: ClosedPayrollWork<'a>,
}

/// Public treasury/time and one debtor's payroll/work in one native file.
/// Workplace closure, live job assignments and unsold stock remain external
/// authoritative inputs. This is not a dissolution or asset sale journal.
pub struct PublicLiquidationCheckpoint {
    pub(in crate::food_queue) world_seconds: u64,
    pub(in crate::food_queue) public: FiscalCheckpoint,
    pub(in crate::food_queue) payroll: PayrollWorkCheckpoint,
}

impl PublicLiquidationCheckpoint {
    /// Stage the real final payroll and any public residual sweep, then
    /// replace one file before publishing the two live owners. The caller
    /// serializes writers and supplies current workplace/stock facts.
    pub fn settle_and_save(
        path: &Path,
        world_seconds: u64,
        ledger: &mut FiscalLedger,
        closed: bool,
        stock: u64,
        payroll: PublicLiquidationPayroll<'_>,
    ) -> Result<PublicLiquidationSettlement, FiscalFileError> {
        let PublicLiquidationPayroll {
            firm,
            accounts,
            claims,
            work,
        } = payroll;
        let mut staged_ledger = FiscalLedger::from_checkpoint(ledger.checkpoint(), world_seconds)?;
        let baseline =
            PayrollCheckpoint::capture(claims, accounts, work.wallets).map_err(|_| FoodError)?;
        let mut staged_claims = ClaimIndex::new(work.wallets.len()).map_err(|_| FoodError)?;
        let mut staged_accounts = baseline.accounts.clone();
        let mut wallets = baseline.wallets.clone();
        baseline
            .restore(&mut staged_claims, &mut staged_accounts, &mut wallets)
            .map_err(|_| FoodError)?;
        let debtor = staged_accounts
            .iter_mut()
            .find(|row| row.firm == firm)
            .ok_or(FoodError)?;
        if work.credits.len() != wallets.len() || work.debtor_remainders.len() != wallets.len() {
            return Err(FoodError.into());
        }
        let mut credits = work.credits.to_vec();
        let mut remainders = work.debtor_remainders.to_vec();
        let report = staged_ledger.settle_public_liquidation(
            closed,
            stock,
            debtor,
            &mut staged_claims,
            ClosedPayrollWork {
                assignments: work.assignments,
                credits: &mut credits,
                debtor_remainders: &mut remainders,
                wallets: &mut wallets,
            },
        )?;
        let state = Self {
            world_seconds,
            public: staged_ledger.checkpoint(),
            payroll: PayrollWorkCheckpoint::capture(
                PayrollCheckpoint::capture(&staged_claims, &staged_accounts, &wallets)
                    .map_err(|_| FoodError)?,
                firm,
                credits.clone(),
                remainders.clone(),
            )
            .map_err(|_| FoodError)?,
        };
        command_checkpoint::save(path, &state.encode()?, &CommandReceipts::default())?;

        *ledger = staged_ledger;
        *claims = staged_claims;
        accounts.copy_from_slice(&staged_accounts);
        work.wallets.copy_from_slice(&wallets);
        work.credits.copy_from_slice(&credits);
        work.debtor_remainders.copy_from_slice(&remainders);
        Ok(report)
    }

    /// Reopen bounded framing in the ordinary core checkpoint container.
    /// This does not promise power-loss recovery or authenticate the file.
    pub fn load_file(path: &Path) -> Result<Self, FiscalFileError> {
        let file = command_checkpoint::load(path)?;
        if !file.receipts.is_empty() {
            return Err(FiscalFileError::UnexpectedReceipts);
        }
        Self::decode(&file.state)
    }

    pub(in crate::food_queue) fn decode(bytes: &[u8]) -> Result<Self, FiscalFileError> {
        let mut rest = bytes.strip_prefix(MAGIC).ok_or(FoodError)?;
        let mut read = || -> Result<u64, FoodError> {
            let (field, after) = rest.split_first_chunk().ok_or(FoodError)?;
            rest = after;
            Ok(u64::from_le_bytes(*field))
        };
        let world_seconds = read()?;
        let public = FiscalCheckpoint {
            assessed_day: read()?,
            treasury: read()?,
            revenue: read()?,
            ledger_seq: read()?,
        };
        FiscalLedger::from_checkpoint(public, world_seconds)?;
        let payroll = PayrollWorkCheckpoint::decode(rest).map_err(|_| FoodError)?;
        if !payroll
            .payroll
            .accounts
            .iter()
            .any(|a| a.firm == payroll.firm && a.liquidating)
        {
            return Err(FoodError.into());
        }
        Ok(Self {
            world_seconds,
            public,
            payroll,
        })
    }

    /// Restore the same payroll ownership set and debtor work columns. The
    /// returned capture time is not a World scheduler or assignment restore.
    pub fn restore(
        &self,
        ledger: &mut FiscalLedger,
        claims: &mut ClaimIndex,
        accounts: &mut [PayrollSettlement],
        wallets: &mut [u16],
        work: PayrollWorkColumns<'_>,
    ) -> Result<u64, FiscalFileError> {
        let next = FiscalLedger::from_checkpoint(self.public, self.world_seconds)?;
        self.payroll
            .restore(claims, accounts, wallets, work)
            .map_err(|_| FoodError)?;
        *ledger = next;
        Ok(self.world_seconds)
    }

    pub(in crate::food_queue) fn encode(&self) -> Result<Vec<u8>, FoodError> {
        let work = self.payroll.encode().map_err(|_| FoodError)?;
        let mut bytes = Vec::with_capacity(MAGIC.len() + 40 + work.len());
        bytes.extend_from_slice(MAGIC);
        for value in [
            self.world_seconds,
            self.public.assessed_day,
            self.public.treasury,
            self.public.revenue,
            self.public.ledger_seq,
        ] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&work);
        Ok(bytes)
    }
}
