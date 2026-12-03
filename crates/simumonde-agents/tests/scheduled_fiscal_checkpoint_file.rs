#![cfg(feature = "economy")]

use simumonde_agents::food_queue::fiscal::{
    FiscalCheckpoint, FiscalCycle, FiscalCycleResult, FiscalFileError, FiscalWorldCheckpoint,
    ScheduledFiscalCheckpoint, TaxableFirm,
};
use simumonde_agents::wage::{
    Firm,
    claim_index::{ClaimIndex, PayrollReserves},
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
                "simumonde-scheduled-fiscal-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("temporary fiscal directory: {e}"),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const ANCHOR: u64 = 86_123;
const BOUNDARY: u64 = ANCHOR + 300;

fn baseline() -> (FiscalWorldCheckpoint, PayrollReserves) {
    let own = FiscalWorldCheckpoint {
        world_seconds: ANCHOR,
        public: FiscalCheckpoint {
            assessed_day: 0,
            treasury: 40,
            revenue: 0,
            ledger_seq: 10,
        },
        firms: vec![
            TaxableFirm {
                firm: Firm::Market,
                cash: 320,
                operating: true,
            },
            TaxableFirm {
                firm: Firm::Farm,
                cash: 200,
                operating: true,
            },
        ],
        last_entries: Vec::new(),
    };
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Market, 0, 10).unwrap();
    (own, claims.reserves(&[None; 2]).unwrap())
}

#[test]
fn disk_reopen_keeps_shifted_frontier_and_assesses_once() {
    let tmp = TempDir::new();
    let path = tmp.0.join("scheduled.sm");
    let (base, reserves) = baseline();
    let mut active = ScheduledFiscalCheckpoint::from_parts(FiscalCycle::new(ANCHOR), base).unwrap();
    active.save_file(&path).unwrap();
    assert!(matches!(
        active
            .advance_and_save(&path, BOUNDARY - 1, &reserves)
            .unwrap(),
        FiscalCycleResult::Advanced { periods: 0, .. }
    ));
    let mut reopened = ScheduledFiscalCheckpoint::load_file(&path).unwrap();
    assert_eq!(reopened, active);
    assert_eq!(reopened.clock().last_period(), ANCHOR);
    assert_eq!(reopened.fiscal().world_seconds, BOUNDARY - 1);
    let unchanged = fs::read(&path).unwrap();
    assert!(
        reopened
            .advance_and_save(&path, BOUNDARY - 2, &reserves)
            .is_err()
    );
    assert_eq!(reopened, active);
    assert_eq!(fs::read(&path).unwrap(), unchanged);
    let result = reopened
        .advance_and_save(&path, BOUNDARY, &reserves)
        .unwrap();
    let FiscalCycleResult::Advanced {
        periods: 1,
        entries,
        ..
    } = result
    else {
        panic!("no assessment")
    };
    assert_eq!(
        entries
            .iter()
            .map(|x| (x.firm, x.amount, x.sequence))
            .collect::<Vec<_>>(),
        [(Firm::Farm, 4, 11), (Firm::Market, 9, 12)]
    );
    let committed = ScheduledFiscalCheckpoint::load_file(&path).unwrap();
    assert_eq!(
        committed
            .fiscal()
            .firms
            .iter()
            .map(|f| f.cash)
            .collect::<Vec<_>>(),
        [311, 196]
    );
    assert_eq!(
        committed.fiscal().public,
        FiscalCheckpoint {
            assessed_day: 1,
            treasury: 53,
            revenue: 13,
            ledger_seq: 12
        }
    );
    assert_eq!(committed.fiscal().last_entries, entries);
    assert_eq!(
        committed.fiscal().public.treasury
            + committed.fiscal().firms.iter().map(|f| f.cash).sum::<u64>(),
        560
    );
    let mut reopened = committed.clone();
    let repeat = reopened
        .advance_and_save(&path, BOUNDARY + 300, &reserves)
        .unwrap();
    assert!(
        matches!(repeat, FiscalCycleResult::Advanced { periods:1, entries, .. } if entries.is_empty())
    );
    assert_eq!(reopened.fiscal().public, committed.fiscal().public);
    assert_eq!(reopened.fiscal().firms, committed.fiscal().firms);
    assert_eq!(reopened.clock().last_period(), BOUNDARY + 300);
}

#[test]
fn failing_follow_up_write_and_invalid_legacy_alignment_do_not_publish() {
    let tmp = TempDir::new();
    let path = tmp.0.join("scheduled.sm");
    let blocked = tmp.0.join("not-a-file");
    fs::create_dir(&blocked).unwrap();
    let (base, reserves) = baseline();
    base.save_file(&path).unwrap();
    assert!(ScheduledFiscalCheckpoint::load_file(&path).is_err()); // Daily-only format is explicit.
    let mut state =
        ScheduledFiscalCheckpoint::from_parts(FiscalCycle::new(ANCHOR), base.clone()).unwrap();
    state.save_file(&path).unwrap();
    let initial = state.clone();
    let bytes = fs::read(&path).unwrap();
    assert!(matches!(
        state.advance_and_save(&blocked, BOUNDARY, &reserves),
        Err(FiscalFileError::Storage(_))
    ));
    assert_eq!(state, initial);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(ScheduledFiscalCheckpoint::from_parts(FiscalCycle::new(ANCHOR - 10), base).is_err());

    let mut frame = command_checkpoint::load(&path).unwrap().state;
    frame[8..16].copy_from_slice(&(ANCHOR + 1).to_le_bytes());
    command_checkpoint::save(&path, &frame, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        ScheduledFiscalCheckpoint::load_file(&path),
        Err(FiscalFileError::State(_))
    ));
    assert_eq!(state, initial);
}
