#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        FoodMarket, WholesaleSupplier,
        regional_supply::{
            PairedMarketFile, PairedMarketPhase, PairedMarketPolicy, PairedMarketSnapshot,
            RegionalSupplyFileError,
        },
    },
    road::RoadNetwork,
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
        payroll_checkpoint::PayrollCheckpoint,
    },
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::PathBuf;

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "simumonde-400-paired-{}-{name}",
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

fn starter() -> PairedMarketSnapshot {
    let markets = [16, 14].map(|cash| FoodMarket {
        cash,
        stock: 0,
        price: 4,
        ledger_seq: 0,
        sales: 0,
    });
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Market, 0, 4).unwrap();
    claims.set(Firm::EastMarket, 0, 5).unwrap();
    let debtors = std::array::from_fn::<_, 2, _>(|i| PayrollSettlement {
        firm: [Firm::Market, Firm::EastMarket][i],
        liquidating: false,
        account: ArrearsAccount {
            cash: markets[i].cash,
            cursor: 0,
            wages_paid: 0,
            ledger_seq: 0,
        },
    });
    PairedMarketSnapshot {
        phase: PairedMarketPhase {
            last_period: 0,
            observed_through: 0,
            blocked_periods: 0,
        },
        policy: PairedMarketPolicy {
            farm_open: true,
            central_open: true,
            east_open: true,
        },
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { cash: 0, stock: 8 },
        markets,
        payroll: PayrollCheckpoint::capture(&claims, &debtors, &[100, 100]).unwrap(),
        assignments: vec![Some(Firm::Market), Some(Firm::EastMarket)],
    }
}

#[test]
fn actual_restarts_rejoin_paired_cash_orphan_free_and_byte_identical() {
    let temp = Temp::new("restart");
    let path_a = temp.0.join("continuous");
    let path_b = temp.0.join("split");
    let mut continuous = PairedMarketFile::create(&path_a, starter()).unwrap();
    let mut split = PairedMarketFile::create(&path_b, starter()).unwrap();
    for state in [&mut continuous, &mut split] {
        assert!(state.set_route_closed(1, 10, true).unwrap());
        assert_eq!(state.advance(299).unwrap(), None);
    }
    drop(split);
    let mut split = PairedMarketFile::open(&path_b).unwrap();
    assert_eq!(split.snapshot().phase.observed_through, 299);
    assert_eq!(split.snapshot().closures.closed_edges, [(1, 10)]);

    for state in [&mut continuous, &mut split] {
        let first = state.advance(300).unwrap().unwrap();
        assert_eq!(first.wages, [4, 5]);
        assert!(first.freight_route.is_empty());
        assert_eq!(first.procurement.map(|r| r.quantity), [0, 0]);
        assert_eq!(state.snapshot().phase.blocked_periods, 2);
        assert!(state.snapshot().payroll.claims.is_empty());
    }
    let bytes = std::fs::read(&path_b).unwrap();
    drop(split);
    let mut split = PairedMarketFile::open(&path_b).unwrap();
    assert_eq!(split.advance(300).unwrap(), None);
    assert_eq!(std::fs::read(&path_b).unwrap(), bytes);

    for state in [&mut continuous, &mut split] {
        assert!(state.set_route_closed(1, 10, false).unwrap());
        let next = state.advance(600).unwrap().unwrap();
        assert_eq!(next.wages, [0; 2]);
        assert_eq!(next.procurement.map(|r| r.quantity), [6, 2]);
        assert_eq!(
            state.snapshot().farm,
            WholesaleSupplier { cash: 8, stock: 0 }
        );
        assert_eq!(state.snapshot().payroll.wallets, [109, 100]);
        assert_eq!(
            state.snapshot().markets.map(|m| (m.cash, m.stock)),
            [(6, 6), (7, 2)]
        );
        for (market, owner) in state
            .snapshot()
            .markets
            .iter()
            .zip(&state.snapshot().payroll.accounts)
        {
            assert_eq!(market.cash, owner.account.cash);
            assert_eq!(market.ledger_seq, owner.account.ledger_seq);
        }
    }
    assert_eq!(continuous.snapshot(), split.snapshot());
    assert_eq!(
        std::fs::read(&path_a).unwrap(),
        std::fs::read(&path_b).unwrap()
    );
}

#[test]
fn foreign_owner_corrupt_frame_and_stale_handle_never_replace_posted_state() {
    let temp = Temp::new("reject");
    let path = temp.0.join("owner");
    let mut active = PairedMarketFile::create(&path, starter()).unwrap();
    let mut stale = PairedMarketFile::open(&path).unwrap();
    assert!(
        active
            .set_policy(PairedMarketPolicy {
                east_open: false,
                ..starter().policy
            })
            .unwrap()
    );
    let committed = std::fs::read(&path).unwrap();
    assert!(matches!(
        stale.advance(300),
        Err(RegionalSupplyFileError::StalePeriod)
    ));
    assert!(matches!(
        stale.set_route_closed(1, 10, true),
        Err(RegionalSupplyFileError::StalePeriod)
    ));
    assert_eq!(stale.snapshot(), &starter());
    assert_eq!(std::fs::read(&path).unwrap(), committed);
    assert!(PairedMarketFile::create(&path, starter()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), committed);
    let step = active.advance(300).unwrap().unwrap();
    assert_eq!(step.procurement.map(|r| r.quantity), [6, 0]);
    assert_eq!(step.wages, [4, 5]);

    let wrong = temp.0.join("foreign");
    let mut candidate = starter();
    candidate.payroll.accounts.swap(0, 1);
    assert!(PairedMarketFile::create(&wrong, candidate).is_err());
    let mut candidate = starter();
    candidate.markets[1].cash += 1;
    assert!(PairedMarketFile::create(&wrong, candidate).is_err());
    assert!(!wrong.exists());
    command_checkpoint::save(&wrong, b"unrelated calendar", &CommandReceipts::default()).unwrap();
    let other = std::fs::read(&wrong).unwrap();
    assert!(PairedMarketFile::open(&wrong).is_err());
    assert!(PairedMarketFile::create(&wrong, starter()).is_err());
    assert_eq!(std::fs::read(&wrong).unwrap(), other);

    let body = command_checkpoint::load(&path).unwrap().state;
    let stage = temp.0.join(".SimuMonde-stage-abandoned");
    command_checkpoint::save(&stage, &body, &CommandReceipts::default()).unwrap();
    assert!(PairedMarketFile::open(&stage).is_err());
    let corrupt = temp.0.join("malformed");
    for (offset, val) in [
        (16, 128),             // unsupported policy bits
        (17, u8::MAX),         // malformed Central length
        (19, u8::MAX),         // malformed payroll length
        (31, 1),               // East price not representable for this owner
        (49, 2),               // Central record falsely declared East
        (body.len() - 1, 255), // unknown assignment
    ] {
        let mut bad = body.clone();
        bad[offset] = val;
        command_checkpoint::save(&corrupt, &bad, &CommandReceipts::default()).unwrap();
        assert!(PairedMarketFile::open(&corrupt).is_err(), "offset {offset}");
    }
}

#[test]
fn missing_or_replaced_authority_during_live_use_cannot_publish_half_a_period() {
    let dir = Temp::new("io");
    let path = dir.0.join("owner");
    let held = dir.0.join("original");
    let mut state = PairedMarketFile::create(&path, starter()).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::rename(&path, &held).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(state.advance(300).is_err());
    assert_eq!(state.snapshot(), &starter());
    assert_eq!(std::fs::read(&held).unwrap(), bytes);
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(&held, &path).unwrap();
    let step = state.advance(300).unwrap().unwrap();
    assert_eq!(step.wages, [4, 5]);
    assert_eq!(step.procurement.map(|r| r.quantity), [6, 2]);
}
