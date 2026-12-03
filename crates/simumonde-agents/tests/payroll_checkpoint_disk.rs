#![cfg(feature = "economy")]

use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
    payroll_checkpoint::{PayrollCheckpoint, PayrollDiskError},
};
use simumonde_core::command_checkpoint;
use simumonde_core::command_receipts::CommandReceipts;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-payroll-{}-{}",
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

fn accounts() -> [PayrollSettlement; 2] {
    [Firm::Market, Firm::Farm].map(|firm| PayrollSettlement {
        firm,
        liquidating: false,
        account: ArrearsAccount {
            cash: 10,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        },
    })
}

#[test]
fn closing_the_file_and_reopening_resumes_the_remaining_debts() {
    let dir = TempDir::new();
    let path = dir.0.join("payroll.sm");
    {
        let mut claims = ClaimIndex::new(1).unwrap();
        claims.set(Firm::Market, 0, 4).unwrap();
        claims.set(Firm::Farm, 0, 7).unwrap();
        let mut payroll = accounts();
        let mut wallets = [u16::MAX - 5];
        assert_eq!(
            PayrollCheckpoint::settle_and_save(&path, &mut claims, &mut payroll, &mut wallets)
                .unwrap(),
            [4, 1]
        );
        assert_eq!(wallets, [u16::MAX]);
        assert_eq!(claims.total(Firm::Farm), 6);
    }
    let snapshot = PayrollCheckpoint::load_file(&path).unwrap();
    let mut claims = ClaimIndex::new(1).unwrap();
    let mut payroll = accounts();
    let mut wallets = [0];
    snapshot
        .restore(&mut claims, &mut payroll, &mut wallets)
        .unwrap();
    assert_eq!(wallets, [u16::MAX]);
    assert_eq!(payroll.map(|p| p.account.cash), [6, 9]);
    assert_eq!(claims.total(Firm::Market), 0);
    assert_eq!(claims.total(Firm::Farm), 6);

    wallets[0] -= 3; // The worker spent three units since resuming.
    assert_eq!(
        PayrollCheckpoint::settle_and_save(&path, &mut claims, &mut payroll, &mut wallets).unwrap(),
        [0, 3]
    );
    let reopened = PayrollCheckpoint::load_file(&path).unwrap();
    assert_eq!(
        reopened,
        PayrollCheckpoint::capture(&claims, &payroll, &wallets).unwrap()
    );
    assert_eq!(payroll.map(|p| p.account.cash), [6, 6]);
    assert_eq!(payroll.map(|p| p.account.wages_paid), [4, 4]);
    assert_eq!(claims.total(Firm::Farm), 3);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
}

#[test]
fn errors_before_publish_leave_checkpoint_and_live_payroll_untouched() {
    let dir = TempDir::new();
    let path = dir.0.join("payroll.sm");
    let blocked = dir.0.join("not-a-file");
    fs::create_dir(&blocked).unwrap();
    let mut claims = ClaimIndex::new(1).unwrap();
    claims.set(Firm::Market, 0, 4).unwrap();
    let mut payroll = accounts();
    let mut wallets = [0];
    let before = PayrollCheckpoint::capture(&claims, &payroll, &wallets).unwrap();
    before.save_file(&path).unwrap();
    let original_file = fs::read(&path).unwrap();

    assert!(matches!(
        PayrollCheckpoint::settle_and_save(&blocked, &mut claims, &mut payroll, &mut wallets),
        Err(PayrollDiskError::Storage(_))
    ));
    assert_eq!(
        PayrollCheckpoint::capture(&claims, &payroll, &wallets).unwrap(),
        before
    );
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);

    payroll[1].account.cursor = 1;
    assert!(matches!(
        PayrollCheckpoint::settle_and_save(&path, &mut claims, &mut payroll, &mut wallets),
        Err(PayrollDiskError::Payroll(_))
    ));
    assert_eq!(claims.total(Firm::Market), 4);
    assert_eq!(wallets, [0]);
    assert_eq!(payroll[1].account.cursor, 1);
    assert_eq!(fs::read(path).unwrap(), original_file);
}

#[test]
fn corrupt_or_foreign_command_container_is_not_payroll() {
    let dir = TempDir::new();
    let path = dir.0.join("payroll.sm");
    let snapshot =
        PayrollCheckpoint::capture(&ClaimIndex::new(1).unwrap(), &accounts(), &[0]).unwrap();
    let mut receipts = CommandReceipts::default();
    receipts
        .record_success("example-key-0001", [1; 32], vec![1])
        .unwrap();
    command_checkpoint::save(&path, &snapshot.encode_v1().unwrap(), &receipts).unwrap();
    assert!(matches!(
        PayrollCheckpoint::load_file(&path),
        Err(PayrollDiskError::UnexpectedReceipts)
    ));
    snapshot.save_file(&path).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    let last = bytes.last_mut().unwrap();
    *last ^= 1;
    fs::write(&path, bytes).unwrap();
    assert!(matches!(
        PayrollCheckpoint::load_file(&path),
        Err(PayrollDiskError::Storage(_))
    ));
}
