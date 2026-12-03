//! One CRC-framed authority for a household town and external wage claims.
//! The sole wallet column remains in the existing town section.

use super::super::{HouseholdEmploymentRow, HouseholdTownFileError, file as town};
use super::HouseholdTownFunding;
use crate::mobility::{HouseholdTownError, MobilityWorld};
use crate::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, IndexedClaim, PayrollSettlement},
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMTPAY01";
const HEADER_SIZE: usize = MAGIC.len() + 4 + 1 + 4;
const DEBTOR_SIZE: usize = 1 + 1 + 4 + 8 * 3;
const CLAIM_SIZE: usize = 1 + 4 + 8;
const MAX_ACCOUNT_VALUE: u64 = 9_007_199_254_740_991;

#[derive(Debug)]
pub enum HouseholdTownPayrollFileError {
    Storage(command_checkpoint::CheckpointError),
    NestedTown(HouseholdTownFileError),
    Town(HouseholdTownError),
    Payroll,
    Format,
    TooLarge,
    UnexpectedReceipts,
}

impl MobilityWorld {
    /// Save this town and external indexed wage owner together. Only the
    /// existing town payload contains resident wallet values; the payroll
    /// tail contains accounts and unpaid claims, not a second payment snapshot.
    pub fn save_household_town_payroll_file(
        &self,
        path: &Path,
        workplaces: &[Option<usize>],
        funding: &HouseholdTownFunding<'_>,
    ) -> Result<(), HouseholdTownPayrollFileError> {
        use HouseholdTownPayrollFileError::{NestedTown, Payroll, Storage, Town};
        let population = self.mobility.population().count();
        let mask = validate_accounts(funding.debtors, population)?;
        check_population(funding.claims, population)?;
        let rows: Vec<_> = funding.claims.snapshot().collect();
        if rows.iter().any(|row| !contains(mask, row.firm)) {
            return Err(Payroll);
        }
        size(0, funding.debtors.len(), rows.len())?;
        let saved = self
            .household_town_checkpoint(workplaces, &funding.outlets, funding.aid)
            .map_err(Town)?;
        let nested = town::encode(&saved).map_err(NestedTown)?;
        let mut bytes = Vec::with_capacity(size(nested.len(), funding.debtors.len(), rows.len())?);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&(nested.len() as u32).to_le_bytes());
        bytes.push(funding.debtors.len() as u8);
        bytes.extend_from_slice(&(rows.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&nested);
        for debtor in funding.debtors.iter() {
            bytes.extend_from_slice(&[firm_code(debtor.firm)?, u8::from(debtor.liquidating)]);
            let account = debtor.account;
            bytes.extend_from_slice(&(account.cursor as u32).to_le_bytes());
            for value in [account.cash, account.wages_paid, account.ledger_seq] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        for row in rows {
            bytes.push(firm_code(row.firm)?);
            bytes.extend_from_slice(&(row.slot as u32).to_le_bytes());
            bytes.extend_from_slice(&row.due.to_le_bytes());
        }
        command_checkpoint::save(path, &bytes, &CommandReceipts::default()).map_err(Storage)
    }

    /// Restore the same external debtor set in captured settlement order, with
    /// matching population/layout and ordered outlets. All payroll data is
    /// staged before the last fallible town commit. No accrual/journal replay.
    pub fn recover_household_town_payroll_file(
        &mut self,
        path: &Path,
        funding: HouseholdTownFunding<'_>,
    ) -> Result<Vec<Option<usize>>, HouseholdTownPayrollFileError> {
        self.recover_household_town_payroll_file_inner(path, funding, None)
    }

    /// Migrate a paid-town record containing an employed V1 town payload.
    /// Employer IDs must come from the trusted owner of that older state.
    pub fn recover_legacy_household_town_payroll_file(
        &mut self,
        path: &Path,
        funding: HouseholdTownFunding<'_>,
        employment: &[HouseholdEmploymentRow],
    ) -> Result<Vec<Option<usize>>, HouseholdTownPayrollFileError> {
        self.recover_household_town_payroll_file_inner(path, funding, Some(employment))
    }

    fn recover_household_town_payroll_file_inner(
        &mut self,
        path: &Path,
        funding: HouseholdTownFunding<'_>,
        legacy: Option<&[HouseholdEmploymentRow]>,
    ) -> Result<Vec<Option<usize>>, HouseholdTownPayrollFileError> {
        use HouseholdTownPayrollFileError::{
            Format, NestedTown, Payroll, Storage, Town, UnexpectedReceipts,
        };
        let data = command_checkpoint::load(path).map_err(Storage)?;
        if !data.receipts.is_empty() {
            return Err(UnexpectedReceipts);
        }
        let population = self.mobility.population().count();
        let mut body = data.state.strip_prefix(MAGIC).ok_or(Format)?;
        let nested_len = count(&mut body)?;
        let [accounts] = read(&mut body)?;
        let accounts = usize::from(accounts);
        let claims = count(&mut body)?;
        if accounts > 2
            || accounts != funding.debtors.len()
            || claims > population * accounts
            || size(nested_len, accounts, claims)? != data.state.len()
        {
            return Err(Format);
        }
        check_population(funding.claims, population)?;
        let (nested, mut tail) = body.split_at(nested_len);
        let mut debtors = Vec::with_capacity(accounts);
        for _ in 0..accounts {
            let [firm, liquidating] = read(&mut tail)?;
            if liquidating > 1 {
                return Err(Payroll);
            }
            debtors.push(PayrollSettlement {
                firm: decode_firm(firm)?,
                liquidating: liquidating == 1,
                account: ArrearsAccount {
                    cursor: count(&mut tail)?,
                    cash: u64::from_le_bytes(read(&mut tail)?),
                    wages_paid: u64::from_le_bytes(read(&mut tail)?),
                    ledger_seq: u64::from_le_bytes(read(&mut tail)?),
                },
            });
        }
        let mask = validate_accounts(&debtors, population)?;
        if account_mask(funding.debtors)? != mask {
            return Err(Payroll);
        }
        let mut rows = Vec::with_capacity(claims);
        let mut previous = None;
        for _ in 0..claims {
            let [code] = read(&mut tail)?;
            let slot = count(&mut tail)?;
            let firm = decode_firm(code)?;
            let key = (code, slot);
            if previous.is_some_and(|earlier| earlier >= key) || !contains(mask, firm) {
                return Err(Payroll);
            }
            rows.push(IndexedClaim {
                firm,
                slot,
                due: u64::from_le_bytes(read(&mut tail)?),
            });
            previous = Some(key);
        }
        let mut index = ClaimIndex::new(population).map_err(|_| Payroll)?;
        index.restore(&rows).map_err(|_| Payroll)?;
        let places = self.mobility.occupancy().configured_places().len();
        let outlets = [funding.outlets[0].building, funding.outlets[1].building];
        let saved = town::decode(nested, places, population, outlets).map_err(NestedTown)?;
        let assignments = self
            .restore_household_town_with_employment(funding.outlets, funding.aid, &saved, legacy)
            .map_err(Town)?;
        *funding.claims = index;
        funding.debtors.copy_from_slice(&debtors);
        Ok(assignments)
    }
}

fn check_population(
    index: &ClaimIndex,
    population: usize,
) -> Result<(), HouseholdTownPayrollFileError> {
    index
        .reserves(&vec![None; population])
        .map(|_| ())
        .map_err(|_| HouseholdTownPayrollFileError::Payroll)
}

fn account_mask(accounts: &[PayrollSettlement]) -> Result<u8, HouseholdTownPayrollFileError> {
    let mut mask = 0;
    for debtor in accounts {
        let bit = 1 << firm_code(debtor.firm)?;
        if mask & bit != 0 {
            return Err(HouseholdTownPayrollFileError::Payroll);
        }
        mask |= bit;
    }
    Ok(mask)
}

fn validate_accounts(
    accounts: &[PayrollSettlement],
    population: usize,
) -> Result<u8, HouseholdTownPayrollFileError> {
    let mask = account_mask(accounts)?;
    for debtor in accounts {
        let a = debtor.account;
        if a.cursor >= population
            || [a.cash, a.wages_paid, a.ledger_seq]
                .into_iter()
                .any(|v| v > MAX_ACCOUNT_VALUE)
        {
            return Err(HouseholdTownPayrollFileError::Payroll);
        }
    }
    Ok(mask)
}

fn contains(mask: u8, firm: Firm) -> bool {
    firm_code(firm).is_ok_and(|code| mask & (1 << code) != 0)
}
fn firm_code(firm: Firm) -> Result<u8, HouseholdTownPayrollFileError> {
    match firm {
        Firm::Farm => Ok(0),
        Firm::Clinic => Ok(1),
        _ => Err(HouseholdTownPayrollFileError::Payroll),
    }
}
fn decode_firm(code: u8) -> Result<Firm, HouseholdTownPayrollFileError> {
    match code {
        0 => Ok(Firm::Farm),
        1 => Ok(Firm::Clinic),
        _ => Err(HouseholdTownPayrollFileError::Payroll),
    }
}
fn size(
    nested: usize,
    accounts: usize,
    claims: usize,
) -> Result<usize, HouseholdTownPayrollFileError> {
    accounts
        .checked_mul(DEBTOR_SIZE)
        .and_then(|n| n.checked_add(claims.checked_mul(CLAIM_SIZE)?))
        .and_then(|n| n.checked_add(HEADER_SIZE))
        .and_then(|n| n.checked_add(nested))
        .filter(|&n| n <= command_checkpoint::STATE_LIMIT)
        .ok_or(HouseholdTownPayrollFileError::TooLarge)
}
fn count(bytes: &mut &[u8]) -> Result<usize, HouseholdTownPayrollFileError> {
    Ok(u32::from_le_bytes(read(bytes)?) as usize)
}
fn read<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], HouseholdTownPayrollFileError> {
    let (value, rest) = bytes
        .split_first_chunk()
        .ok_or(HouseholdTownPayrollFileError::Format)?;
    *bytes = rest;
    Ok(*value)
}
