#![cfg(feature = "economy")]

use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
    payroll_checkpoint::PayrollCheckpoint,
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-payroll-resume-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("temporary payroll directory: {e}"),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn initial_payroll() -> PayrollCheckpoint {
    let accounts = [Firm::Market, Firm::Farm, Firm::Clinic].map(|firm| PayrollSettlement {
        firm,
        liquidating: false,
        account: ArrearsAccount {
            cash: 10,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        },
    });
    let mut claims = ClaimIndex::new(1).unwrap();
    claims.set(Firm::Market, 0, 4).unwrap();
    claims.set(Firm::Farm, 0, 4).unwrap();
    claims.set(Firm::Clinic, 0, 4).unwrap();
    PayrollCheckpoint::capture(&claims, &accounts, &[u16::MAX - 5]).unwrap()
}

#[test]
fn disk_based_subset_obeys_supplied_order_without_changing_persisted_owner_order() {
    let dir = TempDir::new();
    let snapshot = initial_payroll();
    for (first, second, cash) in [
        (Firm::Farm, Firm::Market, [9, 6, 10]),
        (Firm::Market, Firm::Farm, [6, 9, 10]),
    ] {
        let path = dir.0.join(format!("{first:?}.sm"));
        snapshot.save_file(&path).unwrap();
        assert_eq!(
            PayrollCheckpoint::settle_file_batch(&path, &[first, second]).unwrap(),
            [4, 1]
        );
        let reopened = PayrollCheckpoint::load_file(&path).unwrap();
        assert_eq!(reopened.wallets, [u16::MAX]);
        assert_eq!(
            reopened.accounts.iter().map(|x| x.firm).collect::<Vec<_>>(),
            [Firm::Market, Firm::Farm, Firm::Clinic]
        );
        assert_eq!(
            reopened
                .accounts
                .iter()
                .map(|x| x.account.cash)
                .collect::<Vec<_>>(),
            cash
        );
        assert_eq!(reopened.accounts[2], snapshot.accounts[2]);
        assert!(reopened.claims.iter().all(|x| x.firm != first));
        assert_eq!(
            reopened
                .claims
                .iter()
                .find(|x| x.firm == second)
                .unwrap()
                .due,
            3
        );
        assert_eq!(
            reopened
                .claims
                .iter()
                .find(|x| x.firm == Firm::Clinic)
                .unwrap()
                .due,
            4
        );
        let money = reopened
            .accounts
            .iter()
            .map(|x| x.account.cash)
            .sum::<u64>()
            + u64::from(reopened.wallets[0]);
        assert_eq!(money, 30 + u64::from(u16::MAX - 5));
        let committed = fs::read(&path).unwrap();
        assert_eq!(
            PayrollCheckpoint::settle_file_batch(&path, &[first, second]).unwrap(),
            [0, 0]
        );
        assert_eq!(fs::read(path).unwrap(), committed);
    }
}

#[test]
fn invalid_later_owner_or_account_never_replaces_the_committed_file() {
    let dir = TempDir::new();
    let path = dir.0.join("payroll.sm");
    let snapshot = initial_payroll();
    snapshot.save_file(&path).unwrap();
    let original = fs::read(&path).unwrap();
    for invalid in [Firm::Market, Firm::EastMarket] {
        assert!(PayrollCheckpoint::settle_file_batch(&path, &[Firm::Market, invalid]).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
    }

    // Repack a malformed second account with a valid outer checksum.
    let mut damaged = snapshot.encode_v1().unwrap();
    damaged[73] = 1; // Second account's cursor; the population has one wallet.
    command_checkpoint::save(&path, &damaged, &CommandReceipts::default()).unwrap();
    let bad_file = fs::read(&path).unwrap();
    assert!(PayrollCheckpoint::settle_file_batch(&path, &[Firm::Market, Firm::Farm]).is_err());
    assert_eq!(fs::read(path).unwrap(), bad_file);
}
