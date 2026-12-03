#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::food_queue::{
    FoodMarket, MarketBranch, WholesaleSupplier,
    regional_supply::{
        RegionalSupplyCheckpoint, RegionalSupplyFile, RegionalSupplyFileError, ShipmentPeriod,
        SupplierTransfer,
    },
};
use simumonde_agents::road::RoadNetwork;
use simumonde_agents::wage::claim_index::ClaimIndex;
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
                "simumonde-regional-supply-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("temporary regional supply directory: {e}"),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn initial() -> RegionalSupplyCheckpoint {
    RegionalSupplyCheckpoint {
        branch: MarketBranch::Central,
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { stock: 50, cash: 0 },
        market: FoodMarket {
            stock: 10,
            price: 2,
            cash: 40,
            ledger_seq: 0,
            sales: 0,
        },
        blocked_periods: 0,
    }
}

#[test]
fn reopened_road_resumes_the_reference_shipment_without_duplicate_periods() {
    let dir = TempDir::new();
    let path = dir.0.join("supply.sm");
    let reserves = ClaimIndex::new(2).unwrap().reserves(&[None; 2]).unwrap();
    let blocked = {
        let mut state = RegionalSupplyFile::new(initial()).unwrap();
        state.set_closed_and_save(&path, 1, 10, true).unwrap();
        let ShipmentPeriod::Applied(result) = state
            .restock_and_save(&path, 7, true, true, &reserves)
            .unwrap()
        else {
            panic!("first isolated attempt");
        };
        assert_eq!(result.procurement.blocked_demand, 40);
        assert!(result.transfer.is_none());
        assert_eq!(state.checkpoint().blocked_periods, 1);
        state.checkpoint()
    };
    let mut resumed = RegionalSupplyFile::open_file(&path).unwrap();
    assert_eq!(resumed.checkpoint(), blocked);
    assert_eq!(resumed.last_period(), Some(7));
    assert!(resumed.supply_route().unwrap().is_empty());
    assert_eq!(
        resumed
            .restock_and_save(&path, 7, true, true, &reserves)
            .unwrap(),
        ShipmentPeriod::AlreadyCommitted
    );
    assert!(resumed.set_closed_and_save(&path, 10, 1, false).unwrap());
    resumed = RegionalSupplyFile::open_file(&path).unwrap();
    assert_eq!(resumed.supply_route().unwrap(), [10, 1, 6]);
    assert_eq!(
        resumed
            .restock_and_save(&path, 7, true, true, &reserves)
            .unwrap(),
        ShipmentPeriod::AlreadyCommitted
    );
    let ShipmentPeriod::Applied(result) = resumed
        .restock_and_save(&path, 8, true, true, &reserves)
        .unwrap()
    else {
        panic!("new period must ship");
    };
    assert_eq!(
        result.transfer,
        Some(SupplierTransfer {
            market: MarketBranch::Central,
            amount: 40,
            sequence: 1
        })
    );
    let mut fresh = RegionalSupplyFile::open_file(&path).unwrap();
    let committed = fresh.checkpoint();
    assert_eq!(
        (
            committed.market.stock,
            committed.market.cash,
            committed.market.price
        ),
        (50, 0, 3)
    );
    assert_eq!(
        (
            committed.farm.stock,
            committed.farm.cash,
            committed.blocked_periods
        ),
        (10, 40, 1)
    );
    let bytes = fs::read(&path).unwrap();
    assert_eq!(
        fresh
            .restock_and_save(&path, 8, true, true, &reserves)
            .unwrap(),
        ShipmentPeriod::AlreadyCommitted
    );
    assert!(matches!(
        fresh.restock_and_save(&path, 7, true, true, &reserves),
        Err(RegionalSupplyFileError::StalePeriod)
    ));
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(fresh.checkpoint(), committed);
}

#[test]
fn late_disk_error_and_corrupt_inner_edges_do_not_publish() {
    let dir = TempDir::new();
    let path = dir.0.join("supply.sm");
    let blocked = dir.0.join("not-a-file");
    fs::create_dir(&blocked).unwrap();
    let reserves = ClaimIndex::new(2).unwrap().reserves(&[None; 2]).unwrap();
    let original = initial();
    let mut owner = RegionalSupplyFile::new(original.clone()).unwrap();
    owner.save_file(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(matches!(
        owner.restock_and_save(&blocked, 0, true, true, &reserves),
        Err(RegionalSupplyFileError::Storage(_))
    ));
    assert_eq!(owner.checkpoint(), original);
    assert_eq!(owner.last_period(), None);
    assert_eq!(fs::read(&path).unwrap(), bytes);

    owner.set_closed_and_save(&path, 1, 10, true).unwrap();
    let mut frame = command_checkpoint::load(&path).unwrap().state;
    assert_eq!(&frame[..8], b"SMRSUP01");
    assert_eq!(frame.len(), 81);
    frame[80] = 255; // Nonexistent junction in the last closure.
    command_checkpoint::save(&path, &frame, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        RegionalSupplyFile::open_file(&path),
        Err(RegionalSupplyFileError::State(_))
    ));
    assert!(owner.supply_route().unwrap().is_empty());
    assert_eq!(owner.last_period(), None);
}
