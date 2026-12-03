#![cfg(feature = "economy")]

use simumonde_agents::food_queue::fiscal::{
    DailyLevy, FiscalCheckpoint, FiscalFileError, FiscalLedger, FiscalWorldCheckpoint, TaxableFirm,
};
use simumonde_agents::wage::{
    Firm,
    claim_index::{ClaimIndex, PayrollReserves},
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const DAY: u64 = 86_400;
const FIRMS: [Firm; 4] = [Firm::Farm, Firm::Clinic, Firm::Market, Firm::EastMarket];

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-fiscal-{}-{}",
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

fn base() -> (FiscalWorldCheckpoint, PayrollReserves) {
    let mut claims = ClaimIndex::new(4).unwrap();
    claims.set(Firm::Farm, 0, 4).unwrap();
    claims.set(Firm::Market, 2, 3).unwrap();
    claims.set(Firm::EastMarket, 3, 14).unwrap();
    let payroll = claims.reserves(&FIRMS.map(Some)).unwrap();
    let firms = FIRMS
        .into_iter()
        .zip([350, 400, 169, 220])
        .map(|(firm, cash)| TaxableFirm {
            firm,
            cash,
            operating: firm != Firm::Clinic,
        })
        .collect();
    (
        FiscalWorldCheckpoint {
            world_seconds: DAY - 1,
            public: FiscalCheckpoint {
                assessed_day: 0,
                treasury: 5988,
                revenue: 0,
                ledger_seq: 1,
            },
            firms,
            last_entries: Vec::new(),
        },
        payroll,
    )
}

#[test]
fn full_fiscal_file_resumes_at_day_boundaries_without_retroactive_or_duplicate_levy() {
    // Measured via v0.4.126 World.deserialize between calls on the
    // four-firm setup of reference_public_levy. Rust saves only fiscal state.
    let rows = [
        (86399, 0, 5988, 0, 0, 1, [350, 400, 169, 220]),
        (86400, 17, 6005, 17, 1, 4, [339, 400, 167, 216]),
        (86700, 0, 6005, 17, 1, 4, [339, 400, 167, 216]),
        (172800, 14, 6019, 31, 2, 7, [329, 400, 166, 213]),
    ];
    let tmp = TempDir::new();
    let path = tmp.0.join("fiscal.sm");
    let (initial, payroll) = base();
    initial.save_file(&path).unwrap();
    let mut state = FiscalWorldCheckpoint::load_file(&path).unwrap();
    for (time, tax, treasury, revenue, day, seq, cash) in rows {
        let result = state.assess_and_save(&path, time, &payroll).unwrap();
        let saved = FiscalWorldCheckpoint::load_file(&path).unwrap();
        assert_eq!(saved, state);
        assert_eq!(
            saved.public,
            FiscalCheckpoint {
                assessed_day: day,
                treasury,
                revenue,
                ledger_seq: seq
            }
        );
        assert_eq!(
            saved.firms.iter().map(|firm| firm.cash).collect::<Vec<_>>(),
            cash
        );
        match result {
            DailyLevy::NotDue => assert_eq!(tax, 0),
            DailyLevy::Collected { total, entries } => {
                assert_eq!(total, tax);
                assert_eq!(entries, saved.last_entries);
                assert_eq!(entries.last().unwrap().sequence, seq);
            }
            DailyLevy::Deferred => panic!("valid balances should not defer the levy"),
        }
        assert_eq!(
            saved.public.treasury + saved.firms.iter().map(|firm| firm.cash).sum::<u64>(),
            7127
        );
    }

    let legacy = FiscalLedger::from_legacy_without_tax(5988, 1, DAY).unwrap();
    state = FiscalWorldCheckpoint {
        world_seconds: DAY,
        public: legacy.checkpoint(),
        ..initial
    };
    state.save_file(&path).unwrap();
    state = FiscalWorldCheckpoint::load_file(&path).unwrap();
    assert_eq!(
        state.assess_and_save(&path, DAY, &payroll).unwrap(),
        DailyLevy::NotDue
    );
    assert_eq!(state.public.revenue, 0);
    assert_eq!(state.public.treasury, 5988);
}

#[test]
fn late_disk_error_defer_and_reframed_receipt_corruption_never_publish() {
    let tmp = TempDir::new();
    let blocked = tmp.0.join("not-a-file");
    let path = tmp.0.join("fiscal.sm");
    fs::create_dir(&blocked).unwrap();
    let (initial, payroll) = base();
    let mut state = initial.clone();
    assert!(matches!(
        state.assess_and_save(&blocked, DAY, &payroll),
        Err(FiscalFileError::Storage(_))
    ));
    assert_eq!(state, initial);
    assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 1);
    state.public.ledger_seq = 9_007_199_254_740_991;
    state.save_file(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert_eq!(
        state.assess_and_save(&path, DAY, &payroll).unwrap(),
        DailyLevy::Deferred
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(state.public.assessed_day, 0);

    state = initial;
    state.assess_and_save(&path, DAY, &payroll).unwrap();
    let good = state.clone();
    let mut frame = command_checkpoint::load(&path).unwrap().state;
    *frame.last_mut().unwrap() = 1; // Last levy sequence, with valid outer CRC.
    command_checkpoint::save(&path, &frame, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        FiscalWorldCheckpoint::load_file(&path),
        Err(FiscalFileError::State(_))
    ));
    assert_eq!(state, good);
}
