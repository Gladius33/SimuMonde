#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    FoodAid, FoodBuyer, FoodContinuityPolicy, FoodContinuityState, FoodHousehold, FoodRescue,
    FoodRescueCheckpoint, FoodRescueFileError, WholesaleSupplier,
};
use simumonde_agents::wage::claim_index::ClaimIndex;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const POLICY: FoodContinuityPolicy = FoodContinuityPolicy {
    central_suspended: true,
    central_administratively_open: true,
    east_administratively_open: true,
    farm_open: true,
    connected: true,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-food-rescue-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("temporary food rescue directory: {e}"),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn initial() -> FoodRescueCheckpoint {
    FoodRescueCheckpoint {
        continuity: FoodContinuityState {
            treasury: 300,
            rescue_spent: 0,
            public_ledger_seq: 10,
            east: None,
            east_suspended: false,
        },
        supplier: WholesaleSupplier {
            stock: 100,
            cash: 0,
        },
        buyer: FoodBuyer {
            wallet: 0,
            hunger: 99,
        },
        household: Some(FoodHousehold {
            partner_wallet: 1,
            trust: 30,
        }),
        aid: FoodAid {
            treasury: 300,
            spent: 5,
            household_transfers: 7,
        },
    }
}

#[test]
fn disk_restart_remembers_both_budgets_and_never_grants_a_second_rescue() {
    let tmp = TempDir::new();
    let path = tmp.0.join("rescue.sm");
    let reserves = ClaimIndex::new(1).unwrap().reserves(&[None]).unwrap();
    let saved = {
        let before = initial();
        before.save_file(&path).unwrap();
        let mut active = FoodRescueCheckpoint::load_file(&path).unwrap();
        assert_eq!(active, before);
        let receipt = active
            .commit_rescue(&path, POLICY, &reserves)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.rescue, FoodRescue::Opened { capital: 120 });
        assert_eq!(receipt.procurement.quantity, 100);
        assert_eq!(receipt.price, 2);
        active
    };
    let mut restarted = FoodRescueCheckpoint::load_file(&path).unwrap();
    assert_eq!(restarted, saved);
    assert_eq!(
        (
            saved.continuity.treasury,
            saved.continuity.rescue_spent,
            saved.continuity.public_ledger_seq
        ),
        (179, 120, 11)
    );
    assert_eq!(
        (
            saved.aid.treasury,
            saved.aid.spent,
            saved.aid.household_transfers
        ),
        (179, 6, 8)
    );
    let market = saved.continuity.east.unwrap();
    assert_eq!(
        (market.cash, market.stock, market.sales, market.ledger_seq),
        (22, 99, 1, 4)
    );
    assert_eq!((saved.supplier.cash, saved.supplier.stock), (100, 0));
    assert_eq!(
        saved.household,
        Some(FoodHousehold {
            partner_wallet: 0,
            trust: 32
        })
    );
    assert_eq!(
        saved.continuity.treasury
            + market.cash
            + saved.supplier.cash
            + u64::from(saved.buyer.wallet)
            + u64::from(saved.household.unwrap().partner_wallet),
        301
    );
    let bytes = fs::read(&path).unwrap();
    assert!(
        restarted
            .commit_rescue(&path, POLICY, &reserves)
            .unwrap()
            .is_none()
    );
    assert_eq!(restarted, saved);
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn write_failure_and_reframed_invalid_buyer_never_publish() {
    let tmp = TempDir::new();
    let blocked = tmp.0.join("not-a-file");
    fs::create_dir(&blocked).unwrap();
    let reserves = ClaimIndex::new(1).unwrap().reserves(&[None]).unwrap();
    let mut state = initial();
    assert!(matches!(
        state.commit_rescue(&blocked, POLICY, &reserves),
        Err(FoodRescueFileError::Storage(_))
    ));
    assert_eq!(state, initial());
    assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 1);
    let path = tmp.0.join("rescue.sm");
    state.save_file(&path).unwrap();
    let valid = fs::read(&path).unwrap();
    let mut invalid_state = state;
    invalid_state.aid.treasury -= 1;
    assert!(invalid_state.save_file(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), valid);

    let mut framed = command_checkpoint::load(&path).unwrap().state;
    assert_eq!(&framed[..8], b"SMRSCU01");
    assert_eq!(framed.len(), 73);
    *framed.last_mut().unwrap() = 101; // Household trust; outer checksum regenerated.
    command_checkpoint::save(&path, &framed, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        FoodRescueCheckpoint::load_file(&path),
        Err(FoodRescueFileError::State(_))
    ));
    assert_eq!(state, initial());
}
