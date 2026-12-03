#![cfg(feature = "economy")]

use simumonde_agents::{
    food_queue::fiscal::{
        EssentialAidBudget, EssentialArrearsAccount, EssentialPayrollPeriod,
        EssentialPayrollReport, FiscalLedger,
    },
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
        payroll_checkpoint::PayrollCheckpoint,
    },
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::{Path, PathBuf};

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "simumonde-essential-322-{}-{name}",
            std::process::id()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Runtime {
    period: EssentialPayrollPeriod,
    fiscal: FiscalLedger,
    accounts: [PayrollSettlement; 3],
    claims: ClaimIndex,
    wallets: [u16; 1],
}
impl Runtime {
    fn new() -> Self {
        let accounts = [Firm::Farm, Firm::Clinic, Firm::Market].map(|firm| PayrollSettlement {
            firm,
            liquidating: false,
            account: ArrearsAccount {
                cash: 0,
                wages_paid: 0,
                ledger_seq: 0,
                cursor: 0,
            },
        });
        let mut claims = ClaimIndex::new(1).unwrap();
        claims.set(Firm::Farm, 0, 4).unwrap();
        claims.set(Firm::Clinic, 0, 7).unwrap();
        claims.set(Firm::Market, 0, 9).unwrap();
        Self {
            period: EssentialPayrollPeriod::from_snapshot(
                0,
                EssentialAidBudget::from_spent(120, 120).unwrap(),
                86_399,
            )
            .unwrap(),
            fiscal: FiscalLedger::from_legacy_without_tax(128, 0, 0).unwrap(),
            accounts,
            claims,
            wallets: [u16::MAX - 5],
        }
    }

    fn advance_memory(&mut self, time: u64) -> EssentialPayrollReport {
        let [farm, clinic, _] = &mut self.accounts;
        self.period
            .advance(
                time,
                &mut self.fiscal,
                EssentialArrearsAccount {
                    payroll: farm,
                    open: true,
                },
                EssentialArrearsAccount {
                    payroll: clinic,
                    open: true,
                },
                &mut self.claims,
                &mut self.wallets,
            )
            .unwrap()
    }

    fn save(&mut self, path: &Path, time: u64) -> EssentialPayrollReport {
        self.period
            .advance_and_save(
                path,
                time,
                &mut self.fiscal,
                [true; 2],
                (&mut self.accounts, &mut self.claims, &mut self.wallets),
            )
            .unwrap()
    }

    fn restore(&mut self, path: &Path) -> bool {
        self.period
            .restore_file(
                path,
                &mut self.fiscal,
                (&mut self.accounts, &mut self.claims, &mut self.wallets),
            )
            .is_ok()
    }
    fn payroll(&self) -> PayrollCheckpoint {
        PayrollCheckpoint::capture(&self.claims, &self.accounts, &self.wallets).unwrap()
    }
}

#[test]
fn same_ordered_day_crossing_and_shared_wallet_after_restart() {
    let dir = Temp::new("reopen");
    let path = dir.0.join("essential");
    let mut memory = Runtime::new();
    let mut disk = Runtime::new();
    assert_eq!(memory.advance_memory(86_399), disk.save(&path, 86_399));
    let crossing = disk.save(&path, 86_400);
    assert_eq!(crossing, memory.advance_memory(86_400));
    assert!(crossing.renewed);
    assert_eq!(
        crossing
            .funding
            .iter()
            .map(|f| f.amount)
            .collect::<Vec<_>>(),
        [4, 4]
    );
    assert_eq!(crossing.wages, [4, 1]);
    assert_eq!(disk.wallets, [u16::MAX]);
    assert_eq!(disk.accounts[1].account.cash, 3);

    let mut reopened = Runtime::new();
    assert_eq!(
        reopened
            .period
            .restore_file(
                &path,
                &mut reopened.fiscal,
                (
                    &mut reopened.accounts,
                    &mut reopened.claims,
                    &mut reopened.wallets
                )
            )
            .unwrap(),
        86_400
    );
    assert_eq!(reopened.payroll(), memory.payroll());
    assert_eq!(reopened.fiscal.checkpoint().treasury, 120);
    assert_eq!(reopened.fiscal.checkpoint().ledger_seq, 2);
    assert_eq!(reopened.period.snapshot().1.spent(), [4, 4]);

    let repeat = reopened.save(&path, 86_400);
    assert_eq!(repeat, memory.advance_memory(86_400));
    assert!(!repeat.renewed);
    assert_eq!(repeat.wages, [0, 0]);
    assert!(repeat.funding.is_empty());

    // External spending frees headroom. It cannot consume another
    // envelope or spend more than the Clinic's already-funded cash.
    memory.wallets[0] -= 6;
    reopened.wallets[0] -= 6;
    let next = reopened.save(&path, 86_700);
    assert_eq!(next, memory.advance_memory(86_700));
    assert_eq!(next.wages, [0, 3]);
    assert!(next.funding.is_empty());
    assert_eq!(reopened.payroll(), memory.payroll());
    assert_eq!(reopened.fiscal.checkpoint(), memory.fiscal.checkpoint());
    assert_eq!(reopened.period, memory.period);
    assert_eq!(reopened.claims.claim(Firm::Clinic, 0), Some(3));
    assert_eq!(reopened.claims.claim(Firm::Market, 0), Some(9));
}

#[test]
fn late_malformed_frame_or_failed_write_does_not_publish() {
    let dir = Temp::new("bad");
    let path = dir.0.join("essential");
    Runtime::new().save(&path, 86_400);
    let mut bad_frame = command_checkpoint::load(&path).unwrap().state;
    // Leave the full fiscal/epoch header present, but truncate the final
    // payroll record and regenerate outer checksum to reach late decode.
    bad_frame.pop().unwrap();
    let bad = dir.0.join("truncated");
    command_checkpoint::save(&bad, &bad_frame, &CommandReceipts::default()).unwrap();

    let mut runtime = Runtime::new();
    let public = runtime.fiscal.checkpoint();
    let payroll = runtime.payroll();
    let period = runtime.period;
    let before = std::fs::read(&path).unwrap();
    assert!(!runtime.restore(&bad));
    assert!(
        runtime
            .period
            .advance_and_save(
                &dir.0.join("missing/state"),
                86_400,
                &mut runtime.fiscal,
                [true; 2],
                (
                    &mut runtime.accounts,
                    &mut runtime.claims,
                    &mut runtime.wallets
                ),
            )
            .is_err()
    );
    assert_eq!(runtime.period, period);
    assert_eq!(runtime.fiscal.checkpoint(), public);
    assert_eq!(runtime.payroll(), payroll);
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
