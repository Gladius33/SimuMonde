//! Single-debtor work columns stored together with its indexed payroll.
use super::{PayrollCheckpoint, PayrollDiskError, codec::read_firm, firm_bit};
use crate::wage::{
    ClosedWorkAccrual, Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
};
use crate::work::WorkError;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMPWRK01";
const WORK_ROW_BYTES: usize = 4 + 8;

/// Work columns owned by one original debtor, not by current assignment.
pub struct PayrollWorkColumns<'a> {
    pub firm: Firm,
    pub credits: &'a mut [f32],
    pub remainders: &'a mut [f64],
}

/// A versioned native work-close file snapshot. It binds one debtor's
/// work columns to the full shared payroll snapshot. Other debtors'
/// separate work columns and World state are outside this format.
pub struct PayrollWorkCheckpoint {
    pub(crate) payroll: PayrollCheckpoint,
    pub(crate) firm: Firm,
    credits: Vec<f32>,
    remainders: Vec<f64>,
}

impl PayrollWorkCheckpoint {
    #[cfg(feature = "navigation")]
    pub(crate) fn work_seconds(&self) -> (&[f32], &[f64]) {
        (&self.credits, &self.remainders)
    }

    pub(crate) fn capture(
        payroll: PayrollCheckpoint,
        firm: Firm,
        credits: Vec<f32>,
        remainders: Vec<f64>,
    ) -> Result<Self, WorkError> {
        validate_work(&payroll, firm, &credits, &remainders)?;
        Ok(Self {
            payroll,
            firm,
            credits,
            remainders,
        })
    }

    /// Stage closures and write work columns and payroll together. The
    /// caller owns the path and serializes writers. Until replacement
    /// succeeds, neither borrowed work columns nor the claim index changes.
    pub fn close_and_save(
        path: &Path,
        claims: &mut ClaimIndex,
        accounts: &[PayrollSettlement],
        wallets: &[u16],
        work: PayrollWorkColumns<'_>,
        slots: &[usize],
    ) -> Result<Vec<ClosedWorkAccrual>, PayrollDiskError> {
        let baseline = PayrollCheckpoint::capture(claims, accounts, wallets)?;
        validate_work(&baseline, work.firm, work.credits, work.remainders)?;
        let (_, mut staged) = baseline.validated_index()?;
        let mut credits = work.credits.to_vec();
        let mut remainders = work.remainders.to_vec();
        let report = staged.close_work(work.firm, &mut credits, &mut remainders, slots)?;
        let next = Self {
            payroll: PayrollCheckpoint::capture(&staged, accounts, wallets)?,
            firm: work.firm,
            credits,
            remainders,
        };
        command_checkpoint::save(path, &next.encode()?, &CommandReceipts::default())?;

        *claims = staged;
        work.credits.copy_from_slice(&next.credits);
        work.remainders.copy_from_slice(&next.remainders);
        Ok(report)
    }

    /// Reopen a committed work-close snapshot. This does not detect hostile
    /// tampering or promise recovery after a power failure.
    pub fn load_file(path: &Path) -> Result<Self, PayrollDiskError> {
        let file = command_checkpoint::load(path)?;
        if !file.receipts.is_empty() {
            return Err(PayrollDiskError::UnexpectedReceipts);
        }
        Self::decode(&file.state).map_err(Into::into)
    }

    /// Restore the same debtor's work columns and the same payroll ownership
    /// scope. Any incompatibility is reported before publishing a column.
    pub fn restore(
        &self,
        claims: &mut ClaimIndex,
        accounts: &mut [PayrollSettlement],
        wallets: &mut [u16],
        work: PayrollWorkColumns<'_>,
    ) -> Result<(), WorkError> {
        if work.firm != self.firm
            || work.credits.len() != self.credits.len()
            || work.remainders.len() != self.remainders.len()
        {
            return Err(WorkError);
        }
        self.payroll.restore(claims, accounts, wallets)?;
        work.credits.copy_from_slice(&self.credits);
        work.remainders.copy_from_slice(&self.remainders);
        Ok(())
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>, WorkError> {
        let payroll = self.payroll.encode_v1()?;
        let mut out = Vec::with_capacity(
            MAGIC.len() + 5 + payroll.len() + self.credits.len() * WORK_ROW_BYTES,
        );
        out.extend_from_slice(MAGIC);
        out.push(firm_bit(self.firm));
        out.extend_from_slice(
            &u32::try_from(payroll.len())
                .map_err(|_| WorkError)?
                .to_le_bytes(),
        );
        out.extend_from_slice(&payroll);
        for (&credit, &remainder) in self.credits.iter().zip(&self.remainders) {
            out.extend_from_slice(&credit.to_le_bytes());
            out.extend_from_slice(&remainder.to_le_bytes());
        }
        Ok(out)
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, WorkError> {
        let mut bytes = bytes.strip_prefix(MAGIC).ok_or(WorkError)?;
        let firm = read_firm(&mut bytes)?;
        let (size, bytes) = bytes.split_first_chunk().ok_or(WorkError)?;
        let payroll_len = usize::try_from(u32::from_le_bytes(*size)).map_err(|_| WorkError)?;
        let (payroll, rows) = bytes.split_at_checked(payroll_len).ok_or(WorkError)?;
        let payroll = PayrollCheckpoint::decode_v1(payroll)?;
        if rows.len() != payroll.wallets.len() * WORK_ROW_BYTES {
            return Err(WorkError);
        }
        let mut credits = Vec::with_capacity(payroll.wallets.len());
        let mut remainders = Vec::with_capacity(payroll.wallets.len());
        for row in rows.as_chunks::<WORK_ROW_BYTES>().0 {
            let (credit, remainder) = row.split_first_chunk().ok_or(WorkError)?;
            credits.push(f32::from_le_bytes(*credit));
            remainders.push(f64::from_le_bytes(
                remainder.try_into().map_err(|_| WorkError)?,
            ));
        }
        validate_work(&payroll, firm, &credits, &remainders)?;
        Ok(Self {
            payroll,
            firm,
            credits,
            remainders,
        })
    }
}

fn validate_work(
    payroll: &PayrollCheckpoint,
    firm: Firm,
    credits: &[f32],
    remainders: &[f64],
) -> Result<(), WorkError> {
    let count = payroll.wallets.len();
    // Same native work-credit and residue domain as indexed closure.
    if !payroll.accounts.iter().any(|account| account.firm == firm)
        || credits.len() != count
        || remainders.len() != count
        || credits.iter().any(|v| !(0.0..=87_600.0).contains(v))
        || remainders.iter().any(|v| !(0.0..400.0).contains(v))
    {
        return Err(WorkError);
    }
    Ok(())
}
