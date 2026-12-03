//! Synthetic native market restart, not a legacy World save.
#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    EastMarketStaffCycle, FoodError, FoodMarket, MarketAvailability, MarketBranch, MarketCashCycle,
    MarketOperatingState, MarketPeriodCheckpoint, MarketPeriodPolicy, MarketPeriodRuntime,
    MarketPeriodState, WholesaleSupplier,
};
use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{IndexedClaim, PayrollSettlement},
};

const POLICY: MarketPeriodPolicy = MarketPeriodPolicy {
    cash: MarketCashCycle {
        branch: MarketBranch::Central,
        open: true,
        connected: true,
    },
    staffing: MarketOperatingState {
        east: MarketAvailability::Closed,
        central: MarketAvailability::Open,
    },
};

fn initial() -> MarketPeriodCheckpoint {
    MarketPeriodCheckpoint {
        state: MarketPeriodState {
            branch: MarketBranch::Central,
            clock: EastMarketStaffCycle::new(0),
            market: FoodMarket {
                cash: 30,
                stock: 10,
                price: 4,
                ledger_seq: 0,
                sales: 0,
            },
            supplier: WholesaleSupplier {
                stock: 100,
                cash: 0,
            },
            debtor: PayrollSettlement {
                firm: Firm::Market,
                account: ArrearsAccount {
                    cash: 30,
                    wages_paid: 0,
                    ledger_seq: 0,
                    cursor: 0,
                },
                liquidating: false,
            },
            wallets: vec![0; 3],
            assignments: vec![
                Some(Firm::EastMarket),
                Some(Firm::EastMarket),
                Some(Firm::Market),
            ],
            east_work_seconds: vec![0.0; 3],
            east_working: vec![false; 3],
            credits: vec![0.0, 400.0, 799.0],
            remainders: vec![0.0, 0.0, 2.0],
        },
        claims: vec![IndexedClaim {
            firm: Firm::EastMarket,
            slot: 0,
            due: 7,
        }],
    }
}

#[test]
fn fresh_owner_commits_the_same_next_real_period_as_continuous_runtime() {
    let mut continuous = MarketPeriodRuntime::from_checkpoint(initial()).unwrap();
    let first = continuous.advance(300, POLICY, &[2]).unwrap().unwrap();
    assert_eq!(first.released, [0]);
    assert_eq!(first.market.cash.wages, 2);
    assert_eq!(first.market.cash.procurement.quantity, 16);
    assert!(continuous.advance(450, POLICY, &[]).unwrap().is_none());

    let saved = continuous.checkpoint();
    let mut reloaded = MarketPeriodRuntime::from_checkpoint(saved.clone()).unwrap();
    assert_eq!(reloaded.checkpoint(), saved);
    assert_eq!(reloaded.advance(449, POLICY, &[]), Err(FoodError));
    assert!(reloaded.advance(450, POLICY, &[]).unwrap().is_none());
    let expected = continuous.advance(600, POLICY, &[1]).unwrap().unwrap();
    assert_eq!(expected.released, [1]);
    assert_eq!(
        (
            expected.market.cash.wages,
            expected.market.cash.procurement.quantity
        ),
        (1, 0)
    );
    assert_eq!(reloaded.advance(600, POLICY, &[1]).unwrap(), Some(expected));
    let end = reloaded.checkpoint();
    assert_eq!(end, continuous.checkpoint());
    assert_eq!(end.state.market.cash, 11);
    assert_eq!(end.state.supplier.cash, 16);
    assert_eq!(end.state.wallets, [0, 1, 2]);
    assert_eq!(end.state.remainders[2], 1.0);
    assert_eq!(end.claims, saved.claims);
}

#[test]
fn invalid_checkpoint_never_partly_replaces_the_running_market() {
    let mut runtime = MarketPeriodRuntime::from_checkpoint(initial()).unwrap();
    runtime.advance(300, POLICY, &[2]).unwrap();
    let original = runtime.checkpoint();
    let mut mismatched_cash = original.clone();
    mismatched_cash.state.debtor.account.cash += 1;
    let mut orphan_wallet = original.clone();
    orphan_wallet.state.wallets.push(0);
    let mut invalid_credit = original.clone();
    invalid_credit.state.credits[2] = f32::NAN;
    let mut duplicate_claim = original.clone();
    duplicate_claim.claims.push(duplicate_claim.claims[0]);
    let mut foreign_market = original.clone();
    foreign_market.state.branch = MarketBranch::East;
    for malformed in [
        mismatched_cash,
        orphan_wallet,
        invalid_credit,
        duplicate_claim,
        foreign_market,
    ] {
        assert_eq!(runtime.restore(malformed), Err(FoodError));
        assert_eq!(runtime.checkpoint(), original);
    }
    let mut reset = MarketPeriodRuntime::from_checkpoint(initial()).unwrap();
    reset.restore(original.clone()).unwrap();
    assert_eq!(reset.checkpoint(), original);
}

struct MarketTempDir(std::path::PathBuf);

impl MarketTempDir {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-market-period-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("market period temp directory: {e}"),
            }
        }
    }
}

impl Drop for MarketTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn disk_restart_preserves_market_timing_and_the_following_real_wage() {
    let dir = MarketTempDir::new();
    let path = dir.0.join("market.sm");
    let baseline = {
        let mut original = MarketPeriodRuntime::from_checkpoint(initial()).unwrap();
        original.advance(300, POLICY, &[2]).unwrap();
        original.advance(450, POLICY, &[]).unwrap();
        original.save_file(&path).unwrap();
        original.checkpoint()
    };
    let mut resumed = MarketPeriodRuntime::open_file(&path).unwrap();
    assert_eq!(resumed.checkpoint(), baseline);
    assert_eq!(resumed.advance(449, POLICY, &[]), Err(FoodError));
    assert!(resumed.advance(599, POLICY, &[1]).unwrap().is_none());
    let committed = resumed.advance(600, POLICY, &[1]).unwrap().unwrap();
    assert_eq!(
        (committed.released, committed.market.cash.wages),
        (vec![1], 1)
    );

    let mut direct = MarketPeriodRuntime::from_checkpoint(initial()).unwrap();
    direct.advance(300, POLICY, &[2]).unwrap();
    direct.advance(600, POLICY, &[1]).unwrap();
    assert_eq!(resumed.checkpoint(), direct.checkpoint());
    resumed.save_file(&path).unwrap();
    assert_eq!(
        MarketPeriodRuntime::open_file(&path).unwrap().checkpoint(),
        direct.checkpoint()
    );
}

#[test]
fn file_scope_and_late_record_corruption_never_mutate_live_market() {
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
    let dir = MarketTempDir::new();
    let path = dir.0.join("market.sm");
    let mut active = MarketPeriodRuntime::from_checkpoint(initial()).unwrap();
    active.advance(300, POLICY, &[2]).unwrap();
    active.save_file(&path).unwrap();
    let prior = active.checkpoint();
    let frame = command_checkpoint::load(&path).unwrap().state;
    assert_eq!(&frame[..8], b"SMMKTP01");
    assert_eq!(frame.len(), 96 + 3 * 20 + 13);

    let mut wrong_version = frame.clone();
    wrong_version[7] = b'2';
    let mut oversized = frame.clone();
    oversized[9..13].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut invalid_late_claim = frame.clone();
    let tail = invalid_late_claim.len() - 8;
    invalid_late_claim[tail..].copy_from_slice(&u64::MAX.to_le_bytes());
    let mut invalid_phase = frame.clone();
    invalid_phase[25..33].copy_from_slice(&100u64.to_le_bytes());
    let truncated = frame[..frame.len() - 1].to_vec();
    let mut trailing = frame.clone();
    trailing.push(0);
    let mut foreign_branch = frame;
    foreign_branch[8] = 2;
    for invalid in [
        wrong_version,
        oversized,
        invalid_late_claim,
        invalid_phase,
        truncated,
        trailing,
        foreign_branch,
    ] {
        // Recompute the outer checksum to exercise the strict inner codec.
        command_checkpoint::save(&path, &invalid, &CommandReceipts::default()).unwrap();
        let file_before = std::fs::read(&path).unwrap();
        assert!(active.restore_file(&path).is_err());
        assert_eq!(active.checkpoint(), prior);
        assert_eq!(std::fs::read(&path).unwrap(), file_before);
    }
}
