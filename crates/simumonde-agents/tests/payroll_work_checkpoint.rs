#![cfg(feature = "economy")]

use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
    payroll_checkpoint::{PayrollWorkCheckpoint, PayrollWorkColumns},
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
                "simumonde-payroll-work-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("temporary work-close directory: {e}"),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn owners() -> [PayrollSettlement; 2] {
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

fn market<'a>(credits: &'a mut [f32], remainders: &'a mut [f64]) -> PayrollWorkColumns<'a> {
    PayrollWorkColumns {
        firm: Firm::Market,
        credits,
        remainders,
    }
}

#[test]
fn closing_work_reopens_with_both_paid_units_owed_and_residual_seconds() {
    let tmp = TempDir::new();
    let path = tmp.0.join("work.sm");
    {
        let mut claims = ClaimIndex::new(2).unwrap();
        claims.set(Firm::Farm, 0, 7).unwrap();
        let mut credits = [799.0, 301.0];
        let mut remainders = [2.0, 0.0];
        let report = PayrollWorkCheckpoint::close_and_save(
            &path,
            &mut claims,
            &owners(),
            &[0, 5],
            market(&mut credits, &mut remainders),
            &[0],
        )
        .unwrap();
        assert_eq!((report[0].accrued, report[0].remainder_seconds), (2, 1.0));
        assert_eq!(claims.total(Firm::Market), 2);
    }
    let file = PayrollWorkCheckpoint::load_file(&path).unwrap();
    let mut claims = ClaimIndex::new(2).unwrap();
    let mut accounts = owners();
    let mut wallets = [0; 2];
    let mut credits = [0.0; 2];
    let mut remainders = [0.0; 2];
    file.restore(
        &mut claims,
        &mut accounts,
        &mut wallets,
        market(&mut credits, &mut remainders),
    )
    .unwrap();
    assert_eq!(credits, [0.0, 301.0]);
    assert_eq!(remainders, [1.0, 0.0]);
    assert_eq!(claims.total(Firm::Market), 2);
    assert_eq!(claims.total(Firm::Farm), 7);

    credits[0] = 399.0;
    PayrollWorkCheckpoint::close_and_save(
        &path,
        &mut claims,
        &accounts,
        &wallets,
        market(&mut credits, &mut remainders),
        &[0],
    )
    .unwrap();
    let next = PayrollWorkCheckpoint::load_file(&path).unwrap();
    next.restore(
        &mut claims,
        &mut accounts,
        &mut wallets,
        market(&mut credits, &mut remainders),
    )
    .unwrap();
    assert_eq!(remainders, [0.0, 0.0]);
    assert_eq!(
        claims.settle(Firm::Market, &mut accounts[0].account, &mut wallets, false),
        Ok(3)
    );
    assert_eq!(wallets, [3, 5]);
    assert_eq!(claims.total(Firm::Farm), 7);
}

#[test]
fn failed_write_or_foreign_work_does_not_consume_credits_or_publish_claims() {
    let tmp = TempDir::new();
    let path = tmp.0.join("not-a-file");
    fs::create_dir(&path).unwrap();
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Market, 0, 3).unwrap();
    let mut credits = [400.0, 5.0];
    let mut remainders = [11.0, 2.0];
    let before = (credits, remainders, claims.snapshot().collect::<Vec<_>>());

    assert!(
        PayrollWorkCheckpoint::close_and_save(
            &path,
            &mut claims,
            &owners(),
            &[0, 0],
            market(&mut credits, &mut remainders),
            &[0],
        )
        .is_err()
    );
    assert_eq!(
        (credits, remainders, claims.snapshot().collect::<Vec<_>>()),
        before
    );
    assert!(path.is_dir());
    assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 1);

    let valid_path = tmp.0.join("work.sm");
    PayrollWorkCheckpoint::close_and_save(
        &valid_path,
        &mut claims,
        &owners(),
        &[0, 0],
        market(&mut credits, &mut remainders),
        &[0],
    )
    .unwrap();
    let file = PayrollWorkCheckpoint::load_file(&valid_path).unwrap();
    let rows = claims.snapshot().collect::<Vec<_>>();
    let mut accounts = owners();
    let mut wallets = [0, 0];
    assert!(
        file.restore(
            &mut claims,
            &mut accounts,
            &mut wallets,
            PayrollWorkColumns {
                firm: Firm::Farm,
                credits: &mut credits,
                remainders: &mut remainders,
            }
        )
        .is_err()
    );
    assert_eq!(claims.snapshot().collect::<Vec<_>>(), rows);

    let mut frame = command_checkpoint::load(&valid_path).unwrap().state;
    frame.pop();
    command_checkpoint::save(&valid_path, &frame, &CommandReceipts::default()).unwrap();
    assert!(PayrollWorkCheckpoint::load_file(&valid_path).is_err());
}
