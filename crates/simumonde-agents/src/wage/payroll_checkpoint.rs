//! Typed snapshots and native framing for indexed payroll, not a World save.
mod codec;
mod disk;
mod work;
use super::{
    Firm, MAX_SAFE,
    claim_index::{ClaimIndex, IndexedClaim, PayrollSettlement},
};
use crate::{MAX_AGENTS, work::WorkError};
pub use disk::PayrollDiskError;
pub use work::{PayrollWorkCheckpoint, PayrollWorkColumns};

pub const PAYROLL_CHECKPOINT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayrollCheckpoint {
    pub version: u32,
    /// Debtor order is significant for multi-employer settlement.
    pub accounts: Vec<PayrollSettlement>,
    pub claims: Vec<IndexedClaim>,
    pub wallets: Vec<u16>,
}

impl PayrollCheckpoint {
    /// Capture the supplied population and account owners. Every indexed
    /// claim must refer to a captured debtor and to this wallet population.
    pub fn capture(
        claims: &ClaimIndex,
        accounts: &[PayrollSettlement],
        wallets: &[u16],
    ) -> Result<Self, WorkError> {
        let mask = validate_accounts(accounts, wallets.len())?;
        check_population(claims, wallets.len())?;
        let rows: Vec<_> = claims.snapshot().collect();
        if rows.iter().any(|row| firm_bit(row.firm) & mask == 0) {
            return Err(WorkError);
        }
        Ok(Self {
            version: PAYROLL_CHECKPOINT_VERSION,
            accounts: accounts.to_vec(),
            claims: rows,
            wallets: wallets.to_vec(),
        })
    }

    /// Restore the same debtor set and population, in captured settlement
    /// order. Derived totals are rebuilt from checked claims. An incompatible
    /// version, unknown debtor, duplicate, or malformed row cannot publish.
    pub fn restore(
        &self,
        claims: &mut ClaimIndex,
        accounts: &mut [PayrollSettlement],
        wallets: &mut [u16],
    ) -> Result<(), WorkError> {
        let population = wallets.len();
        if self.wallets.len() != population {
            return Err(WorkError);
        }
        let (mask, candidate) = self.validated_index()?;
        if mask != owner_mask(accounts)? {
            return Err(WorkError);
        }
        check_population(claims, population)?;

        *claims = candidate;
        accounts.copy_from_slice(&self.accounts);
        wallets.copy_from_slice(&self.wallets);
        Ok(())
    }

    fn validated_index(&self) -> Result<(u8, ClaimIndex), WorkError> {
        if self.version != PAYROLL_CHECKPOINT_VERSION {
            return Err(WorkError);
        }
        let population = self.wallets.len();
        let mask = validate_accounts(&self.accounts, population)?;
        if self.claims.len() > population * self.accounts.len()
            || self.claims.iter().any(|row| firm_bit(row.firm) & mask == 0)
        {
            return Err(WorkError);
        }
        let mut candidate = ClaimIndex::new(population)?;
        candidate.restore(&self.claims)?;
        Ok((mask, candidate))
    }
}

fn check_population(claims: &ClaimIndex, population: usize) -> Result<(), WorkError> {
    // The existing reserves API checks population-size compatibility. All
    // assignments are empty because headcounts are outside this checkpoint.
    claims.reserves(&vec![None; population]).map(|_| ())
}

fn firm_bit(firm: Firm) -> u8 {
    match firm {
        Firm::Farm => 1,
        Firm::Clinic => 2,
        Firm::Market => 4,
        Firm::EastMarket => 8,
    }
}

fn owner_mask(accounts: &[PayrollSettlement]) -> Result<u8, WorkError> {
    let mut mask = 0;
    for debtor in accounts {
        let bit = firm_bit(debtor.firm);
        if bit & mask != 0 {
            return Err(WorkError);
        }
        mask |= bit;
    }
    Ok(mask)
}

fn validate_accounts(accounts: &[PayrollSettlement], population: usize) -> Result<u8, WorkError> {
    if !(1..=MAX_AGENTS).contains(&population) {
        return Err(WorkError);
    }
    let mask = owner_mask(accounts)?;
    for debtor in accounts {
        let a = debtor.account;
        if a.cursor >= population
            || [a.cash, a.wages_paid, a.ledger_seq]
                .iter()
                .any(|&v| v > MAX_SAFE)
        {
            return Err(WorkError);
        }
    }
    Ok(mask)
}
