//! Single-writer restart of a native essential payroll period.
use super::{
    EssentialAidBudget, EssentialArrearsAccount, EssentialPayrollPeriod, EssentialPayrollReport,
};
use crate::{
    food_queue::{
        FoodError,
        fiscal::{FiscalCheckpoint, FiscalFileError, FiscalLedger},
    },
    wage::{
        Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
        payroll_checkpoint::PayrollCheckpoint,
    },
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMESSP01";

// One ordered debtor set, one original-claims index, one population wallet
// column. Additional captured debtors are preserved, not settled here.
type PayrollBalances<'a> = (
    &'a mut [PayrollSettlement],
    &'a mut ClaimIndex,
    &'a mut [u16],
);

impl EssentialPayrollPeriod {
    /// Stage the real funding and payroll period, replace one bounded native
    /// checkpoint, then publish. Supply current operating flags in Farm,
    /// Clinic order and all captured payroll balances as (accounts, claims,
    /// wallets). A single writer must own the path and the live balances.
    pub fn advance_and_save(
        &mut self,
        path: &Path,
        world_seconds: u64,
        fiscal: &mut FiscalLedger,
        open: [bool; 2],
        balances: PayrollBalances<'_>,
    ) -> Result<EssentialPayrollReport, FiscalFileError> {
        let (accounts, claims, wallets) = balances;
        let before =
            PayrollCheckpoint::capture(claims, accounts, wallets).map_err(|_| FoodError)?;
        let positions = essential_positions(&before.accounts)?;
        let [mut farm, mut clinic] = positions.map(|i| accounts[i]);
        let mut next = *self;
        let mut next_fiscal = FiscalLedger::from_checkpoint(fiscal.checkpoint(), world_seconds)?;
        let mut next_claims = claims.clone();
        let mut next_wallets = before.wallets;
        let report = next.advance(
            world_seconds,
            &mut next_fiscal,
            EssentialArrearsAccount {
                payroll: &mut farm,
                open: open[0],
            },
            EssentialArrearsAccount {
                payroll: &mut clinic,
                open: open[1],
            },
            &mut next_claims,
            &mut next_wallets,
        )?;
        let mut next_accounts = before.accounts;
        next_accounts[positions[0]] = farm;
        next_accounts[positions[1]] = clinic;
        let payroll = PayrollCheckpoint::capture(&next_claims, &next_accounts, &next_wallets)
            .map_err(|_| FoodError)?;
        let state = State {
            period: next,
            fiscal: next_fiscal,
            world_seconds,
            payroll,
        };
        command_checkpoint::save(path, &state.encode()?, &CommandReceipts::default())?;

        *self = state.period;
        *fiscal = state.fiscal;
        *claims = next_claims;
        accounts.copy_from_slice(&next_accounts);
        wallets.copy_from_slice(&next_wallets);
        Ok(report)
    }

    /// Reopen into the receiving debtor set and population. Validation of the
    /// entire frame precedes publication; returns capture time for the caller's
    /// externally owned clock. Workplace flags and other public envelopes are
    /// not restored. The core container does not guarantee power-loss recovery.
    pub fn restore_file(
        &mut self,
        path: &Path,
        fiscal: &mut FiscalLedger,
        balances: PayrollBalances<'_>,
    ) -> Result<u64, FiscalFileError> {
        let file = command_checkpoint::load(path)?;
        if !file.receipts.is_empty() {
            return Err(FiscalFileError::UnexpectedReceipts);
        }
        let state = State::decode(&file.state)?;
        let (accounts, claims, wallets) = balances;
        state
            .payroll
            .restore(claims, accounts, wallets)
            .map_err(|_| FoodError)?;
        *self = state.period;
        *fiscal = state.fiscal;
        Ok(state.world_seconds)
    }
}

struct State {
    period: EssentialPayrollPeriod,
    fiscal: FiscalLedger,
    world_seconds: u64,
    payroll: PayrollCheckpoint,
}

impl State {
    fn encode(&self) -> Result<Vec<u8>, FoodError> {
        let payroll = self.payroll.encode_v1().map_err(|_| FoodError)?;
        let p = self.fiscal.checkpoint();
        let [farm, clinic] = self.period.budget.spent();
        let mut frame = Vec::with_capacity(MAGIC.len() + 8 * 8 + payroll.len());
        frame.extend_from_slice(MAGIC);
        for value in [
            self.world_seconds,
            self.period.day,
            farm,
            clinic,
            p.assessed_day,
            p.treasury,
            p.revenue,
            p.ledger_seq,
        ] {
            frame.extend_from_slice(&value.to_le_bytes());
        }
        frame.extend_from_slice(&payroll);
        Ok(frame)
    }

    fn decode(frame: &[u8]) -> Result<Self, FoodError> {
        let mut rest = frame.strip_prefix(MAGIC).ok_or(FoodError)?;
        let mut read = || -> Result<u64, FoodError> {
            let (field, after) = rest.split_first_chunk().ok_or(FoodError)?;
            rest = after;
            Ok(u64::from_le_bytes(*field))
        };
        let world_seconds = read()?;
        let day = read()?;
        let budget = EssentialAidBudget::from_spent(read()?, read()?)?;
        let period = EssentialPayrollPeriod::from_snapshot(day, budget, world_seconds)?;
        // This frame is only emitted after a successful period advance.
        if day != world_seconds / super::super::DAY_SECONDS {
            return Err(FoodError);
        }
        let fiscal = FiscalLedger::from_checkpoint(
            FiscalCheckpoint {
                assessed_day: read()?,
                treasury: read()?,
                revenue: read()?,
                ledger_seq: read()?,
            },
            world_seconds,
        )?;
        let payroll = PayrollCheckpoint::decode_v1(rest).map_err(|_| FoodError)?;
        essential_positions(&payroll.accounts)?;
        Ok(Self {
            period,
            fiscal,
            world_seconds,
            payroll,
        })
    }
}

fn essential_positions(accounts: &[PayrollSettlement]) -> Result<[usize; 2], FoodError> {
    let extract = |firm| {
        accounts
            .iter()
            .position(|debtor| debtor.firm == firm)
            .ok_or(FoodError)
    };
    Ok([extract(Firm::Farm)?, extract(Firm::Clinic)?])
}
