use super::{PAYROLL_CHECKPOINT_VERSION, PayrollCheckpoint, firm_bit};
use crate::wage::{
    ArrearsAccount, Firm,
    claim_index::{IndexedClaim, PayrollSettlement},
};
use crate::{MAX_AGENTS, work::WorkError};

const MAGIC: &[u8; 8] = b"SMPAYR01";
const HEADER_BYTES: usize = MAGIC.len() + 1 + 4 + 4;
const ACCOUNT_BYTES: usize = 1 + 1 + 8 + 8 + 8 + 4;
const CLAIM_BYTES: usize = 1 + 4 + 8;
const WALLET_BYTES: usize = 2;

impl PayrollCheckpoint {
    /// Write version 1: magic, account/claim/population counts, then accounts,
    /// claims and wallets in snapshot order. Integers are little-endian.
    /// Account fields are firm, liquidation flag, cash, wages paid, sequence,
    /// cursor; claim fields are firm, slot, due. No checksums or I/O guarantees.
    pub fn encode_v1(&self) -> Result<Vec<u8>, WorkError> {
        let size = encoded_size(self.accounts.len(), self.claims.len(), self.wallets.len())?;
        self.validated_index()?;
        let mut out = Vec::with_capacity(size);
        out.extend_from_slice(MAGIC);
        out.push(self.accounts.len() as u8);
        out.extend_from_slice(&(self.claims.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.wallets.len() as u32).to_le_bytes());
        for actor in &self.accounts {
            out.push(firm_bit(actor.firm));
            out.push(u8::from(actor.liquidating));
            out.extend_from_slice(&actor.account.cash.to_le_bytes());
            out.extend_from_slice(&actor.account.wages_paid.to_le_bytes());
            out.extend_from_slice(&actor.account.ledger_seq.to_le_bytes());
            out.extend_from_slice(&(actor.account.cursor as u32).to_le_bytes());
        }
        for row in &self.claims {
            out.push(firm_bit(row.firm));
            out.extend_from_slice(&(row.slot as u32).to_le_bytes());
            out.extend_from_slice(&row.due.to_le_bytes());
        }
        for wallet in &self.wallets {
            out.extend_from_slice(&wallet.to_le_bytes());
        }
        Ok(out)
    }

    /// Check exact framing and bounded counts before allocating; reject
    /// malformed typed rows, unsupported versions and trailing bytes.
    pub fn decode_v1(bytes: &[u8]) -> Result<Self, WorkError> {
        let mut rest = bytes.strip_prefix(MAGIC).ok_or(WorkError)?;
        let accounts_len = usize::from(field::<1>(&mut rest)?[0]);
        let claims_len =
            usize::try_from(u32::from_le_bytes(field(&mut rest)?)).map_err(|_| WorkError)?;
        let population =
            usize::try_from(u32::from_le_bytes(field(&mut rest)?)).map_err(|_| WorkError)?;
        if bytes.len() != encoded_size(accounts_len, claims_len, population)? {
            return Err(WorkError);
        }

        let mut accounts = Vec::with_capacity(accounts_len);
        for _ in 0..accounts_len {
            let firm = read_firm(&mut rest)?;
            let liquidating = match field::<1>(&mut rest)?[0] {
                0 => false,
                1 => true,
                _ => return Err(WorkError),
            };
            let cash = u64::from_le_bytes(field(&mut rest)?);
            let wages_paid = u64::from_le_bytes(field(&mut rest)?);
            let ledger_seq = u64::from_le_bytes(field(&mut rest)?);
            let cursor =
                usize::try_from(u32::from_le_bytes(field(&mut rest)?)).map_err(|_| WorkError)?;
            accounts.push(PayrollSettlement {
                firm,
                liquidating,
                account: ArrearsAccount {
                    cash,
                    wages_paid,
                    ledger_seq,
                    cursor,
                },
            });
        }
        let mut claims = Vec::with_capacity(claims_len);
        for _ in 0..claims_len {
            let firm = read_firm(&mut rest)?;
            let slot =
                usize::try_from(u32::from_le_bytes(field(&mut rest)?)).map_err(|_| WorkError)?;
            let due = u64::from_le_bytes(field(&mut rest)?);
            claims.push(IndexedClaim { firm, slot, due });
        }
        let mut wallets = Vec::with_capacity(population);
        for _ in 0..population {
            wallets.push(u16::from_le_bytes(field(&mut rest)?));
        }
        let candidate = Self {
            version: PAYROLL_CHECKPOINT_VERSION,
            accounts,
            claims,
            wallets,
        };
        candidate.validated_index()?;
        Ok(candidate)
    }
}

fn field<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], WorkError> {
    let (a, rest) = bytes.split_first_chunk().ok_or(WorkError)?;
    *bytes = rest;
    Ok(*a)
}

pub(super) fn read_firm(bytes: &mut &[u8]) -> Result<Firm, WorkError> {
    match field::<1>(bytes)?[0] {
        1 => Ok(Firm::Farm),
        2 => Ok(Firm::Clinic),
        4 => Ok(Firm::Market),
        8 => Ok(Firm::EastMarket),
        _ => Err(WorkError),
    }
}

fn encoded_size(accounts: usize, claims: usize, population: usize) -> Result<usize, WorkError> {
    if accounts > 4 || !(1..=MAX_AGENTS).contains(&population) || claims > accounts * population {
        return Err(WorkError);
    }
    HEADER_BYTES
        .checked_add(accounts.checked_mul(ACCOUNT_BYTES).ok_or(WorkError)?)
        .and_then(|n| n.checked_add(claims.checked_mul(CLAIM_BYTES)?))
        .and_then(|n| n.checked_add(population.checked_mul(WALLET_BYTES)?))
        .ok_or(WorkError)
}
