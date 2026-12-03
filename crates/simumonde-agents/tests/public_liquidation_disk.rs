#![cfg(feature = "economy")]

use simumonde_agents::{
    food_queue::fiscal::{
        FiscalFileError, FiscalLedger, PublicLiquidationCheckpoint, PublicLiquidationPayroll,
        PublicLiquidationSettlement,
    },
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, ClosedPayrollWork, PayrollSettlement},
        payroll_checkpoint::PayrollWorkColumns,
    },
};
use std::path::{Path, PathBuf};

struct Estate {
    fiscal: FiscalLedger,
    claims: ClaimIndex,
    accounts: [PayrollSettlement; 2],
    credits: [f32; 2],
    remainders: [f64; 2],
    wallets: [u16; 2],
}

impl Estate {
    fn new() -> Self {
        let account = ArrearsAccount {
            cash: 44,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        };
        Self {
            fiscal: FiscalLedger::from_legacy_without_tax(6000, 0, 86_400).unwrap(),
            claims: ClaimIndex::new(2).unwrap(),
            accounts: [
                PayrollSettlement {
                    firm: Firm::Farm,
                    account,
                    liquidating: true,
                },
                PayrollSettlement {
                    firm: Firm::Clinic,
                    account,
                    liquidating: false,
                },
            ],
            credits: [75.0, 0.0],
            remainders: [0.1, 0.0],
            wallets: [u16::MAX, 0],
        }
    }

    fn settle(&mut self, path: &Path) -> Result<PublicLiquidationSettlement, FiscalFileError> {
        PublicLiquidationCheckpoint::settle_and_save(
            path,
            86_700,
            &mut self.fiscal,
            true,
            0,
            PublicLiquidationPayroll {
                firm: Firm::Farm,
                accounts: &mut self.accounts,
                claims: &mut self.claims,
                work: ClosedPayrollWork {
                    assignments: &[Some(Firm::Clinic), None],
                    credits: &mut self.credits,
                    debtor_remainders: &mut self.remainders,
                    wallets: &mut self.wallets,
                },
            },
        )
    }

    fn recover(&mut self, path: &Path, firm: Firm) -> Result<u64, FiscalFileError> {
        PublicLiquidationCheckpoint::load_file(path)?.restore(
            &mut self.fiscal,
            &mut self.claims,
            &mut self.accounts,
            &mut self.wallets,
            PayrollWorkColumns {
                firm,
                credits: &mut self.credits,
                remainders: &mut self.remainders,
            },
        )
    }
}

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("simumonde-liq304-{}-{name}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn actual_reopen_retains_unpaid_debtor_and_later_pays_and_sweeps_once() {
    let dir = Temp::new("reopen");
    let path = dir.0.join("state");
    let mut before = Estate::new();
    before.claims.set(Firm::Farm, 1, 1).unwrap();
    before.claims.set(Firm::Clinic, 0, 7).unwrap();
    let partial = before.settle(&path).unwrap();
    assert_eq!(partial.payroll.allocated, 1);
    assert!(partial.residual.is_none());

    let mut after = Estate::new();
    assert_eq!(after.recover(&path, Firm::Farm).unwrap(), 86_700);
    assert_eq!(after.accounts[0].account.cash, 43);
    assert_eq!(after.accounts[0].account.ledger_seq, 1);
    assert_eq!(after.claims.claim(Firm::Farm, 0), Some(1));
    assert_eq!(after.claims.claim(Firm::Clinic, 0), Some(7));
    assert_eq!(after.remainders, [0.0; 2]);
    assert_eq!(after.credits, [75.0, 0.0]);
    assert_eq!(after.wallets, [u16::MAX, 1]);
    assert_eq!(after.fiscal.checkpoint().treasury, 6000);

    // Independent spending frees one wallet unit before retry.
    after.wallets[0] -= 1;
    let cleared = after.settle(&path).unwrap();
    assert_eq!(cleared.payroll.allocated, 1);
    assert_eq!(cleared.residual.unwrap().amount, 42);
    let mut reopened = Estate::new();
    reopened.recover(&path, Firm::Farm).unwrap();
    assert_eq!(reopened.fiscal.checkpoint().treasury, 6042);
    assert_eq!(reopened.fiscal.checkpoint().ledger_seq, 1);
    assert_eq!(reopened.accounts[0].account.wages_paid, 2);
    assert_eq!(reopened.accounts[0].account.ledger_seq, 2);
    let replay = reopened.settle(&path).unwrap();
    assert_eq!(replay.payroll.allocated, 0);
    assert_eq!(replay.residual.unwrap().sequence, None);
    assert_eq!(reopened.fiscal.checkpoint().treasury, 6042);
}

#[test]
fn failed_write_or_wrong_debtor_publishes_no_live_change() {
    let dir = Temp::new("rollback");
    let path = dir.0.join("state");
    let mut original = Estate::new();
    original.wallets[0] = 0;
    original.settle(&path).unwrap();
    let file = std::fs::read(&path).unwrap();

    let mut candidate = Estate::new();
    candidate.wallets[0] = 0;
    candidate.claims.set(Firm::Farm, 0, 1).unwrap();
    let public = candidate.fiscal.checkpoint();
    let accounts = candidate.accounts;
    assert!(
        candidate
            .settle(&dir.0.join("missing").join("state"))
            .is_err()
    );
    assert!(candidate.recover(&path, Firm::Clinic).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), file);
    assert_eq!(candidate.fiscal.checkpoint(), public);
    assert_eq!(candidate.accounts, accounts);
    assert_eq!(candidate.claims.claim(Firm::Farm, 0), Some(1));
    assert_eq!(candidate.credits, [75.0, 0.0]);
    assert_eq!(candidate.remainders, [0.1, 0.0]);
    assert_eq!(candidate.wallets, [0; 2]);
}
