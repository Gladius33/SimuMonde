#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        FoodMarket, WholesaleSupplier,
        regional_supply::{
            EastIdleWorkObservation, PairedMarketFile, PairedMarketPhase, PairedMarketPolicy,
            PairedMarketSnapshot, RegionalSupplyFileError,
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

fn closed_east_seed(central_cash: u64) -> PairedMarketSnapshot {
    let mut snapshot = starter();
    snapshot.phase.last_period = 28_800;
    snapshot.phase.observed_through = 28_800;
    snapshot.policy.farm_open = false;
    snapshot.policy.east_open = false;
    snapshot.markets[0].cash = central_cash;
    snapshot.markets[1].cash = 0;
    snapshot.farm.stock = 0;
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Market, 0, 4).unwrap();
    claims.set(Firm::EastMarket, 0, 5).unwrap();
    claims.set(Firm::EastMarket, 1, 3).unwrap();
    let mut debtors = snapshot.payroll.accounts.clone();
    debtors[0].account.cash = central_cash;
    debtors[1].account.cash = 0;
    snapshot.payroll = PayrollCheckpoint::capture(&claims, &debtors, &[20; 2]).unwrap();
    snapshot.assignments = vec![Some(Firm::EastMarket); 2];
    snapshot
}

const fn idle(resident_id: u32) -> EastIdleWorkObservation {
    EastIdleWorkObservation {
        resident_id,
        credited_seconds: 0.0,
        debtor_remainder_seconds: 0.0,
        working: false,
    }
}

#[test]
fn actual_paired_closed_east_period_reproduces_archive_case_198_and_keeps_old_debtor() {
    let temp = Temp::new("idle-east");
    let direct_file = temp.0.join("direct");
    let split_file = temp.0.join("split");
    let mut direct = PairedMarketFile::create(&direct_file, closed_east_seed(0)).unwrap();
    let mut split = PairedMarketFile::create(&split_file, closed_east_seed(0)).unwrap();
    let both = &[idle(1), idle(2)];
    let last = &[idle(2)];
    use Firm::{EastMarket, Market};
    // Fresh archival World._economy observations (same opening flags,
    // assignments, debtors and wallets) at the exact case-198 frontiers.
    let rows = [
        (299, &both[..], None, [EastMarket, EastMarket], 0, 20),
        (300, &both[..], Some(1), [Market, EastMarket], 300, 14),
        (300, &last[..], None, [Market, EastMarket], 300, 14),
        (599, &last[..], None, [Market, EastMarket], 300, 14),
        (600, &last[..], Some(2), [Market, Market], 600, 8),
    ];
    for (offset, input, shifted, employers, last, reserve) in rows {
        let now = 28_800 + offset;
        let old = std::fs::read(&split_file).unwrap();
        for owner in [&mut direct, &mut split] {
            let period = owner.advance_idle_east_staff(now, now, input).unwrap();
            assert_eq!(period.reassigned, shifted);
            assert_eq!(period.market.is_some(), shifted.is_some());
            let snap = owner.snapshot();
            assert_eq!(snap.phase.last_period, 28_800 + last);
            assert_eq!(snap.assignments, employers.map(Some));
            assert_eq!(snap.payroll.wallets, [20, 20]);
            assert_eq!(
                snap.payroll
                    .claims
                    .iter()
                    .map(|c| (c.firm, c.due))
                    .collect::<Vec<_>>(),
                [(Market, 4), (EastMarket, 5), (EastMarket, 3)]
            );
            let east_staff = snap
                .assignments
                .iter()
                .filter(|&&firm| firm == Some(EastMarket))
                .count();
            let east_due: u64 = snap
                .payroll
                .claims
                .iter()
                .filter(|c| c.firm == EastMarket)
                .map(|c| c.due)
                .sum();
            assert_eq!(east_due + 6 * east_staff as u64, reserve);
        }
        let bytes = std::fs::read(&split_file).unwrap();
        assert_eq!(std::fs::read(&direct_file).unwrap(), bytes);
        if offset == 300 && shifted.is_none() {
            assert_eq!(old, bytes);
        }
        drop(split);
        split = PairedMarketFile::open(&split_file).unwrap();
    }
}

#[test]
fn invalid_work_or_late_fiscal_failure_does_not_reassign_or_consume_the_east_boundary() {
    use simumonde_agents::food_queue::fiscal::FiscalLedger;
    let temp = Temp::new("idle-east-rollback");
    let file = temp.0.join("owner");
    let mut owner = PairedMarketFile::create(&file, closed_east_seed(4)).unwrap();
    let before = std::fs::read(&file).unwrap();
    for invalid in [
        vec![idle(1)],
        vec![idle(2), idle(1)],
        vec![idle(1), idle(1)],
        vec![
            idle(1),
            EastIdleWorkObservation {
                working: true,
                ..idle(2)
            },
        ],
        vec![
            EastIdleWorkObservation {
                credited_seconds: 1.0,
                ..idle(1)
            },
            idle(2),
        ],
        vec![
            EastIdleWorkObservation {
                debtor_remainder_seconds: 0.5,
                ..idle(1)
            },
            idle(2),
        ],
        vec![
            EastIdleWorkObservation {
                credited_seconds: f32::NAN,
                ..idle(1)
            },
            idle(2),
        ],
    ] {
        assert!(
            owner
                .advance_idle_east_staff(29_100, 29_100, &invalid)
                .is_err()
        );
    }
    assert!(
        owner
            .advance_idle_east_staff(29_101, 29_101, &[idle(1), idle(2)])
            .is_err()
    );
    assert!(
        owner
            .advance_idle_east_staff(29_100, 29_099, &[idle(1), idle(2)])
            .is_err()
    );
    assert_eq!(std::fs::read(&file).unwrap(), before);
    owner.attach_customers(0, 28_800.0, &[90; 2]).unwrap();
    owner
        .attach_public_food_aid(
            FiscalLedger::from_legacy_without_tax(120, 9_007_199_254_740_991, 28_800).unwrap(),
            None,
            0,
        )
        .unwrap();
    let guarded = std::fs::read(&file).unwrap();
    let snap = owner.snapshot().clone();
    assert!(
        owner
            .advance_idle_east_staff(29_100, 29_100, &[idle(1), idle(2)])
            .is_err()
    );
    assert_eq!(owner.snapshot(), &snap);
    assert_eq!(PairedMarketFile::open(&file).unwrap().snapshot(), &snap);
    assert_eq!(std::fs::read(&file).unwrap(), guarded);
}

fn paired_work_seed(east_due: u64) -> PairedMarketSnapshot {
    let mut snapshot = starter();
    snapshot.phase.last_period = 28_800;
    snapshot.phase.observed_through = 28_800;
    snapshot.markets[0].cash = 0;
    snapshot.markets[1].cash = 7;
    snapshot.markets[1].stock = 2;
    let mut claims = ClaimIndex::new(6).unwrap();
    claims.set(Firm::EastMarket, 5, east_due).unwrap();
    let mut debtors = snapshot.payroll.accounts.clone();
    debtors[0].account.cash = 0;
    debtors[1].account.cash = 7;
    snapshot.payroll =
        PayrollCheckpoint::capture(&claims, &debtors, &[20, 20, 8, 20, 20, 20]).unwrap();
    snapshot.assignments = vec![None; 6];
    snapshot.assignments[5] = Some(Firm::EastMarket);
    snapshot
}

fn transfer_test_work(
    path: &std::path::Path,
    snapshot: &PairedMarketSnapshot,
    credit: f32,
) -> simumonde_agents::wage::payroll_checkpoint::PayrollWorkCheckpoint {
    use simumonde_agents::wage::payroll_checkpoint::{PayrollWorkCheckpoint, PayrollWorkColumns};
    let mut claims = ClaimIndex::new(6).unwrap();
    let mut accounts = snapshot.payroll.accounts.clone();
    let mut wallets = vec![0; 6];
    snapshot
        .payroll
        .restore(&mut claims, &mut accounts, &mut wallets)
        .unwrap();
    let mut credited = [0.0; 6];
    credited[5] = credit;
    // The existing native payroll-work engine publishes its genuine typed
    // checkpoint; the old work controller is then retired for this fixture.
    PayrollWorkCheckpoint::close_and_save(
        path,
        &mut claims,
        &accounts,
        &wallets,
        PayrollWorkColumns {
            firm: Firm::EastMarket,
            credits: &mut credited,
            remainders: &mut [0.0; 6],
        },
        &[],
    )
    .unwrap();
    let ownership = PayrollWorkCheckpoint::load_file(path).unwrap();
    std::fs::rename(path, path.with_extension("retired")).unwrap();
    ownership
}

#[test]
fn actual_paired_admin_close_converts_400_seconds_once_and_resumes_original_east_payroll() {
    use simumonde_agents::food_queue::regional_supply::PairedCustomerFrame;
    use simumonde_agents::wage::ClosedWorkAccrual;
    let temp = Temp::new("authoritative-east-work");
    let file = temp.0.join("paired");
    let continuous_file = temp.0.join("direct");
    let seed = paired_work_seed(3);
    for (number, path) in [&file, &continuous_file].into_iter().enumerate() {
        let ownership = transfer_test_work(&temp.0.join(format!("old-{number}")), &seed, 400.0);
        let mut owner =
            PairedMarketFile::create_with_east_work(path, seed.clone(), ownership).unwrap();
        owner.attach_customers(0, 28_800.0, &[90; 6]).unwrap();
    }
    let mut direct = PairedMarketFile::open(&continuous_file).unwrap();
    for restart in [false, true] {
        let mut split = PairedMarketFile::open(&file).unwrap();
        let owner = if restart { &mut split } else { &mut direct };
        let phase = owner.snapshot().phase;
        assert_eq!(owner.east_work_columns().unwrap().0[5], 400.0);
        assert!(
            owner
                .set_policy(PairedMarketPolicy {
                    east_open: false,
                    ..owner.snapshot().policy
                })
                .is_err()
        );
        let published = std::fs::read(if restart { &file } else { &continuous_file }).unwrap();
        assert!(
            owner
                .close_east_work(PairedMarketPhase {
                    observed_through: 28_799,
                    ..phase
                })
                .is_err()
        );
        assert_eq!(
            std::fs::read(if restart { &file } else { &continuous_file }).unwrap(),
            published
        );
        assert_eq!(
            owner.close_east_work(phase).unwrap(),
            [ClosedWorkAccrual {
                slot: 5,
                accrued: 1,
                remainder_seconds: 0.0
            }]
        );
        assert_eq!(
            owner.east_work_columns().unwrap(),
            (&[0.0; 6][..], &[0.0; 6][..])
        );
        assert!(!owner.snapshot().policy.east_open);
        assert_eq!(owner.snapshot().assignments[5], Some(Firm::EastMarket));
        assert_eq!(owner.snapshot().payroll.claims[0].firm, Firm::EastMarket);
        assert_eq!(owner.snapshot().payroll.claims[0].due, 4);
        assert_eq!(owner.snapshot().markets[1].cash, 7);
        assert_eq!(owner.snapshot().markets[1].stock, 2);
    }
    assert_eq!(
        std::fs::read(&file).unwrap(),
        std::fs::read(&continuous_file).unwrap()
    );
    let committed_close = std::fs::read(&file).unwrap();

    let mut split = PairedMarketFile::open(&file).unwrap();
    assert!(split.close_east_work(split.snapshot().phase).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), committed_close);
    for owner in [&mut direct, &mut split] {
        let sale = owner
            .serve_customers(PairedCustomerFrame {
                tick: 1,
                now: 28_801.0,
                central_arrivals: &[],
                east_arrivals: &[2],
            })
            .unwrap();
        assert!(sale.east_served.is_empty());
        assert_eq!(owner.snapshot().payroll.wallets[2], 8);
        let period = owner.advance(29_100).unwrap().unwrap();
        assert_eq!(period.wages, [0, 4]);
        assert_eq!(period.procurement[1].quantity, 0);
        let after = owner.snapshot();
        assert_eq!(after.payroll.wallets[5], 24);
        assert_eq!(after.markets[1].cash, 3);
        assert_eq!(after.markets[1].stock, 2);
        assert!(after.payroll.claims.is_empty());
    }
    assert_eq!(
        std::fs::read(&file).unwrap(),
        std::fs::read(&continuous_file).unwrap()
    );
}

#[test]
fn foreign_east_work_or_late_claim_overflow_preserves_the_complete_open_authority() {
    let temp = Temp::new("authoritative-east-work-rollback");
    let file = temp.0.join("actual");
    let invalid = temp.0.join("invalid");
    let seed = paired_work_seed(9_007_199_254_740_991);
    let incorrect = transfer_test_work(&temp.0.join("foreign"), &paired_work_seed(3), 400.0);
    assert!(PairedMarketFile::create_with_east_work(&invalid, seed.clone(), incorrect).is_err());
    assert!(!invalid.exists());
    let ownership = transfer_test_work(&temp.0.join("source"), &seed, 400.0);
    let mut owner =
        PairedMarketFile::create_with_east_work(&file, seed.clone(), ownership).unwrap();
    let before = std::fs::read(&file).unwrap();
    assert!(owner.close_east_work(owner.snapshot().phase).is_err());
    assert!(owner.snapshot().policy.east_open);
    assert_eq!(owner.east_work_columns().unwrap().0[5], 400.0);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    let persisted = PairedMarketFile::open(&file).unwrap();
    assert_eq!(persisted.snapshot(), &seed);
    assert_eq!(persisted.east_work_columns().unwrap().0[5], 400.0);
}

#[test]
fn residual_east_work_stays_with_its_original_debtor_after_reopen() {
    let temp = Temp::new("authoritative-east-remainder");
    let file = temp.0.join("owner");
    let seed = paired_work_seed(3);
    let transfer = transfer_test_work(&temp.0.join("old"), &seed, 450.0);
    let mut owner = PairedMarketFile::create_with_east_work(&file, seed, transfer).unwrap();
    let closed = owner.close_east_work(owner.snapshot().phase).unwrap();
    assert_eq!((closed[0].accrued, closed[0].remainder_seconds), (1, 50.0));
    drop(owner);
    let owner = PairedMarketFile::open(&file).unwrap();
    assert_eq!(owner.east_work_columns().unwrap().1[5], 50.0);
    assert_eq!(owner.snapshot().payroll.claims[0].due, 4);
}

#[cfg(all(feature = "behavior", feature = "social"))]
#[test]
fn actual_open_east_recruitment_reserves_new_salary_before_same_period_freight() {
    use simumonde_agents::{
        decision::Activity,
        food_queue::{fiscal::FiscalLedger, regional_supply::PairedFarmProduction},
        mobility::geography::HistoricalLayout,
        wage::payroll_checkpoint::{PayrollWorkCheckpoint, PayrollWorkColumns},
    };
    let temp = Temp::new("east-recruitment");
    let file = temp.0.join("owner");
    let backup = temp.0.join("late-failure");
    let direct = temp.0.join("direct");
    let work_file = temp.0.join("centre-observation");
    let mut snapshot = starter();
    snapshot.phase.last_period = 28_800;
    snapshot.phase.observed_through = 28_800;
    snapshot.markets[0].cash = 0;
    snapshot.markets[0].stock = 10;
    snapshot.markets[1].cash = 13;
    snapshot.markets[1].stock = 2;
    let mut claims = ClaimIndex::new(4).unwrap();
    claims.set(Firm::Market, 3, 4).unwrap();
    claims.set(Firm::EastMarket, 0, 1).unwrap();
    let mut accounts = snapshot.payroll.accounts.clone();
    accounts[0].account.cash = 0;
    accounts[1].account.cash = 13;
    snapshot.payroll = PayrollCheckpoint::capture(&claims, &accounts, &[20; 4]).unwrap();
    snapshot.assignments = vec![Some(Firm::Market); 4];
    let mut owner = PairedMarketFile::create(&file, snapshot.clone()).unwrap();
    let mut uninterrupted = PairedMarketFile::create(&direct, snapshot.clone()).unwrap();
    let mut overflow = PairedMarketFile::create(&backup, snapshot).unwrap();
    for state in [&mut owner, &mut uninterrupted, &mut overflow] {
        state
            .attach_farm_production(PairedFarmProduction {
                total_produced: 0,
                yield_multiplier: 1.0,
            })
            .unwrap();
    }
    overflow.attach_customers(0, 28_800.0, &[90; 4]).unwrap();
    overflow
        .attach_public_food_aid(
            FiscalLedger::from_legacy_without_tax(120, 9_007_199_254_740_991, 28_800).unwrap(),
            None,
            0,
        )
        .unwrap();
    let invalid_before = std::fs::read(&backup).unwrap();

    let layout = HistoricalLayout::EastMarket;
    let mut world = layout.create_world(4, 1).unwrap();
    let mut observed = world.household_visit_checkpoint();
    for (slot, row) in observed.visits.iter_mut().enumerate() {
        row.home = if slot == 2 {
            [900.0, 900.0]
        } else {
            [1900.0, 800.0]
        };
        row.activity = if slot == 0 { Activity::Work as u8 } else { 0 };
    }
    let capture = |current: &PairedMarketFile| {
        let payroll = &current.snapshot().payroll;
        let mut claims = ClaimIndex::new(4).unwrap();
        let mut wallets = vec![0; 4];
        let mut accounts = payroll.accounts.clone();
        payroll
            .restore(&mut claims, &mut accounts, &mut wallets)
            .unwrap();
        PayrollWorkCheckpoint::close_and_save(
            &work_file,
            &mut claims,
            &accounts,
            &wallets,
            PayrollWorkColumns {
                firm: Firm::Market,
                credits: &mut [0.0, 1.0, 0.0, 0.0],
                remainders: &mut [0.0; 4],
            },
            &[],
        )
        .unwrap();
        PayrollWorkCheckpoint::load_file(&work_file).unwrap()
    };
    let initial_observation = capture(&owner);
    // Exact fresh World._economy measurements. Slot 0 active; slot 1 has
    // credit; slot 2 lives nearer Centre; only slot 3 may transfer.
    for (index, (due, hired, east_cash, east_stock, farm_stock, wage)) in [
        (299, None, 13, 2, 8, 0),
        (300, Some(4), 6, 8, 3, 1),
        (300, None, 6, 8, 3, 0),
        (600, None, 6, 8, 4, 0),
    ]
    .into_iter()
    .enumerate()
    {
        observed.captured_time = 28_800.0 + f64::from(due);
        observed.navigation.time = observed.captured_time;
        observed.captured_tick = (index + 1) as u64;
        observed.navigation.tick = observed.captured_tick;
        world.restore_household_visit_checkpoint(&observed).unwrap();
        let work = capture(&owner);
        let before = std::fs::read(&file).unwrap();
        assert!(
            owner
                .advance_open_east_recruitment(&world, world.tick() + 1, &work)
                .is_err()
        );
        assert_eq!(std::fs::read(&file).unwrap(), before);
        if index == 1 {
            assert!(
                overflow
                    .advance_open_east_recruitment(&world, world.tick(), &initial_observation)
                    .is_err()
            );
            assert_eq!(std::fs::read(&backup).unwrap(), invalid_before);
            assert_eq!(overflow.snapshot().assignments, [Some(Firm::Market); 4]);
        }
        if index == 2 {
            assert!(
                owner
                    .advance_open_east_recruitment(&world, world.tick(), &initial_observation)
                    .is_err()
            );
            assert_eq!(std::fs::read(&file).unwrap(), before);
        }
        uninterrupted
            .advance_open_east_recruitment(&world, world.tick(), &work)
            .unwrap();
        let posted = owner
            .advance_open_east_recruitment(&world, world.tick(), &work)
            .unwrap();
        assert_eq!(posted.recruited, hired);
        assert_eq!(posted.market.as_ref().map_or(0, |step| step.wages[1]), wage);
        if index == 1 {
            assert_eq!(posted.market.unwrap().procurement[1].quantity, 6);
        }
        let expected = if index == 0 {
            Some(Firm::Market)
        } else {
            Some(Firm::EastMarket)
        };
        let persisted = owner.snapshot();
        assert_eq!(persisted.assignments[3], expected);
        assert_eq!(persisted.markets[1].cash, east_cash);
        assert_eq!(persisted.markets[1].stock, east_stock);
        assert_eq!(persisted.farm.stock, farm_stock);
        assert_eq!(
            persisted.payroll.wallets,
            if index == 0 {
                [20; 4]
            } else {
                [21, 20, 20, 20]
            }
        );
        assert!(
            persisted
                .payroll
                .claims
                .iter()
                .any(|c| c.firm == Firm::Market && c.due == 4)
        );
        if index == 2 {
            assert_eq!(std::fs::read(&file).unwrap(), before);
        }
        assert_eq!(
            std::fs::read(&file).unwrap(),
            std::fs::read(&direct).unwrap()
        );
        drop(owner);
        owner = PairedMarketFile::open(&file).unwrap();
    }
}

#[cfg(all(feature = "behavior", feature = "social"))]
#[test]
fn single_staffed_physical_east_handoff_closes_queues_and_reopens_retail_with_old_debtor() {
    use simumonde_agents::{
        decision::Activity,
        food_queue::regional_supply::{HistoricalFoodWait, HistoricalFoodWaits},
        mobility::geography::HistoricalLayout,
    };
    let temp = Temp::new("joined-staffed-close");
    let source = temp.0.join("source");
    let closed_file = temp.0.join("closed-step");
    let reopened_file = temp.0.join("open-step");
    let settled_file = temp.0.join("settled-step");
    let direct_file = temp.0.join("direct-step");
    let midway_file = temp.0.join("midway-step");
    let mut snapshot = paired_work_seed(3);
    snapshot.markets[0].stock = 1;
    snapshot.markets[0].price = 2;
    snapshot.markets[1].stock = 1;
    snapshot.policy.farm_open = false;
    snapshot.farm.stock = 0;
    let mut claims = ClaimIndex::new(6).unwrap();
    claims.set(Firm::EastMarket, 5, 3).unwrap();
    snapshot.payroll =
        PayrollCheckpoint::capture(&claims, &snapshot.payroll.accounts, &[20; 6]).unwrap();
    let transfer = transfer_test_work(&temp.0.join("old-work"), &snapshot, 400.0);
    let mut owner = PairedMarketFile::create_with_east_work(&source, snapshot, transfer).unwrap();
    let layout = HistoricalLayout::EastMarket;
    let east = layout.admission_index("market-east").unwrap();
    let mut world = layout.create_world(6, 1).unwrap();
    let mut frame = world.household_visit_checkpoint();
    frame.captured_tick = 3;
    frame.navigation.tick = 3;
    frame.captured_time = 28_802.0;
    frame.navigation.time = 28_802.0;
    for (slot, at) in [
        [840.0, 860.0],
        [842.0, 860.0],
        [1810.0, 790.0],
        [1812.0, 790.0],
        [700.0, 680.0],
        [1895.0, 840.0],
    ]
    .into_iter()
    .enumerate()
    {
        let row = &mut frame.navigation.agents[slot];
        row.position = at;
        row.goal = at;
        row.last_update = frame.captured_time;
        row.moving = false;
        row.route_count = 0;
        row.route_cursor = 0;
        row.route_nodes.fill(0);
        frame.visits[slot].activity = if slot == 5 {
            Activity::Work
        } else {
            Activity::Food
        } as u8;
    }
    world.restore_household_visit_checkpoint(&frame).unwrap();
    let row = |resident_id, since| HistoricalFoodWait { resident_id, since };
    owner
        .attach_historical_waiting(
            &world,
            &[90; 6],
            HistoricalFoodWaits {
                tick: 3,
                time: 28_802.0,
                central: &[row(1, 28_802.0), row(2, 28_801.0)],
                east: &[row(3, 28_802.0), row(4, 28_801.0)],
            },
        )
        .unwrap();
    let preclose = std::fs::read(&source).unwrap();
    let phase = owner.snapshot().phase;
    let mut bad = frame.clone();
    bad.visits[5].activity = Activity::Food as u8;
    world.restore_household_visit_checkpoint(&bad).unwrap();
    assert!(
        owner
            .close_east_work_with_joined_navigation(&world, phase)
            .is_err()
    );
    assert_eq!(std::fs::read(&source).unwrap(), preclose);
    world.restore_household_visit_checkpoint(&frame).unwrap();
    assert_eq!(
        owner
            .close_east_work_with_joined_navigation(&world, phase)
            .unwrap()[0]
            .accrued,
        1
    );
    // The source is not quietly mutated: it must now be retired. Only the
    // joined native owner contains the physical closure and idle projection.
    assert_eq!(
        world.mobility().population().activity()[5],
        Activity::Work as u8
    );
    drop(world);
    drop(owner);

    let owner = PairedMarketFile::open(&source).unwrap();
    let closed = owner.resume_historical_travel(layout).unwrap();
    assert_eq!(
        closed
            .mobility()
            .occupancy()
            .building_load(east)
            .unwrap()
            .capacity,
        0
    );
    assert_eq!(closed.mobility().population().activity()[5], 0);
    assert_eq!(owner.east_work_columns().unwrap().0[5], 0.0);
    assert_eq!(owner.snapshot().payroll.claims[0].due, 4);
    assert_eq!(owner.customers().unwrap().waiting().len(), 4);
    let frontier = owner.historical_travel_frontier().unwrap();
    owner
        .fork_historical_travel(frontier.tick, frontier.revision, 1, false, &closed_file)
        .unwrap();
    let mut closed_owner = PairedMarketFile::open(&closed_file).unwrap();
    assert_eq!(
        closed_owner.snapshot().payroll.wallets,
        [20, 18, 20, 20, 20, 20]
    );
    assert_eq!(closed_owner.snapshot().markets.map(|m| m.sales), [1, 0]);
    assert_eq!(
        closed_owner
            .customers()
            .unwrap()
            .waiting()
            .clone()
            .into_iter()
            .collect::<Vec<_>>(),
        [(0, 28_802.0)]
    );
    let closed_frontier = closed_owner.historical_travel_frontier().unwrap();
    assert!(closed_owner.reopen_staffed_east_retail(frontier).is_err());
    closed_owner
        .reopen_staffed_east_retail(closed_frontier)
        .unwrap();
    let open = closed_owner.resume_historical_travel(layout).unwrap();
    assert!(
        open.mobility()
            .occupancy()
            .building_load(east)
            .unwrap()
            .capacity
            > 0
    );
    assert_eq!(open.mobility().population().activity()[5], 0);

    let reopened = closed_owner.historical_travel_frontier().unwrap();
    drop(closed_owner);
    let owner = PairedMarketFile::open(&closed_file).unwrap();
    assert!(owner.snapshot().policy.east_open);
    owner
        .fork_historical_travel(reopened.tick, reopened.revision, 1, false, &reopened_file)
        .unwrap();
    let owner = PairedMarketFile::open(&reopened_file).unwrap();
    assert_eq!(owner.snapshot().payroll.wallets, [20, 18, 16, 20, 20, 20]);
    assert_eq!(owner.snapshot().markets.map(|m| m.sales), [1, 1]);
    assert_eq!(owner.snapshot().payroll.claims[0].firm, Firm::EastMarket);
    assert_eq!(
        owner
            .customers()
            .unwrap()
            .waiting()
            .clone()
            .into_iter()
            .collect::<Vec<_>>(),
        [(0, 28_802.0), (3, 28_898.0)]
    );
    let step = owner.historical_travel_frontier().unwrap();
    owner
        .fork_historical_travel(step.tick, step.revision, 5, false, &settled_file)
        .unwrap();
    owner
        .fork_historical_travel(step.tick, step.revision, 2, false, &midway_file)
        .unwrap();
    let midway = PairedMarketFile::open(&midway_file).unwrap();
    let next = midway.historical_travel_frontier().unwrap();
    midway
        .fork_historical_travel(next.tick, next.revision, 3, false, &direct_file)
        .unwrap();
    assert_eq!(
        std::fs::read(&settled_file).unwrap(),
        std::fs::read(&direct_file).unwrap()
    );
    assert!(
        owner
            .fork_historical_travel(step.tick, step.revision, 5, false, &direct_file)
            .is_err()
    );
    let paid = PairedMarketFile::open(&settled_file).unwrap();
    assert_eq!(paid.snapshot().payroll.wallets, [20, 18, 16, 20, 20, 24]);
    assert_eq!(paid.snapshot().markets[1].cash, 7);
    assert_eq!(paid.snapshot().markets.map(|m| m.sales), [1, 1]);
    assert!(paid.snapshot().payroll.claims.is_empty());
    assert_eq!(
        paid.resume_historical_travel(layout)
            .unwrap()
            .mobility()
            .population()
            .activity()[5],
        0
    );
}

#[cfg(all(feature = "behavior", feature = "social"))]
#[test]
fn archived_autonomous_east_choice_and_closed_restart_redirect_use_one_real_paired_wallet() {
    use simumonde_agents::{
        decision::Activity,
        food_queue::{
            MarketBranch,
            regional_supply::{HistoricalFoodWait, HistoricalFoodWaits},
        },
        mobility::geography::HistoricalLayout,
    };
    let temp = Temp::new("joined-auto-food");
    let file = temp.0.join("same-original");
    let east_file = temp.0.join("east-sale");
    let closed_file = temp.0.join("east-closed");
    let centre_file = temp.0.join("centre-sale");
    let waiting_file = temp.0.join("dual-wait");
    let mut snapshot = starter();
    snapshot.phase.last_period = 28_800;
    snapshot.phase.observed_through = 28_800;
    snapshot.policy.farm_open = false;
    snapshot.markets = [(120, 2), (50, 3)].map(|(stock, price)| FoodMarket {
        cash: 0,
        stock,
        price,
        ledger_seq: 0,
        sales: 0,
    });
    let claims = ClaimIndex::new(2).unwrap();
    let mut accounts = snapshot.payroll.accounts.clone();
    for account in &mut accounts {
        account.account.cash = 0;
    }
    snapshot.payroll = PayrollCheckpoint::capture(&claims, &accounts, &[100, 100]).unwrap();
    snapshot.assignments = vec![None; 2];
    snapshot.farm = WholesaleSupplier {
        cash: 50,
        stock: 50,
    };

    let layout = HistoricalLayout::EastMarket;
    let east = layout.admission_index("market-east").unwrap();
    let mut world = layout.create_world(2, 1).unwrap();
    let mut scene = world.household_visit_checkpoint();
    for (slot, at) in [[1900.0, 820.0], [715.0, 700.0]].into_iter().enumerate() {
        let row = &mut scene.navigation.agents[slot];
        row.position = at;
        row.goal = at;
        row.route_count = 0;
        row.route_cursor = 0;
        row.route_nodes.fill(0);
        row.moving = false;
        scene.visits[slot].activity = Activity::Food as u8;
    }
    world.restore_household_visit_checkpoint(&scene).unwrap();
    let mut owner = PairedMarketFile::create(&file, snapshot.clone()).unwrap();
    owner.attach_customers(0, 28_800.0, &[90, 0]).unwrap();
    owner.attach_historical_travel(&world, layout).unwrap();
    drop(world);

    let initial = owner.historical_travel_frontier().unwrap();
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(owner.dispatch_joined_food_choice(2, initial).unwrap(), None);
    assert!(owner.dispatch_joined_food_choice(3, initial).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    assert_eq!(
        owner.dispatch_joined_food_choice(1, initial).unwrap(),
        Some(MarketBranch::East)
    );
    assert!(owner.dispatch_joined_food_choice(1, initial).is_err());
    let after_choice = owner.historical_travel_frontier().unwrap();
    let chosen = owner.resume_historical_travel(layout).unwrap();
    assert_eq!(chosen.mobility().population().goal_x()[0], 1895.0);
    assert_eq!(chosen.mobility().population().x()[0], 1900.0);
    assert_eq!(owner.snapshot().payroll.wallets, [100, 100]);
    std::fs::copy(&file, &closed_file).unwrap();

    owner
        .fork_historical_travel(
            after_choice.tick,
            after_choice.revision,
            60,
            false,
            &east_file,
        )
        .unwrap();
    let paid_east = PairedMarketFile::open(&east_file).unwrap();
    let east_arrival = paid_east.resume_historical_travel(layout).unwrap();
    assert_eq!(east_arrival.mobility().population().x()[0], 1895.0);
    assert_eq!(east_arrival.mobility().population().y()[0], 840.0);
    assert_eq!(
        paid_east
            .snapshot()
            .markets
            .map(|m| (m.cash, m.stock, m.sales)),
        [(0, 120, 0), (3, 49, 1)]
    );
    assert_eq!(paid_east.snapshot().payroll.wallets, [97, 100]);
    assert_eq!(paid_east.customers().unwrap().hunger(), &[48, 0]);

    let mut closed_owner = PairedMarketFile::open(&closed_file).unwrap();
    closed_owner
        .set_unstaffed_joined_east_open(after_choice, false)
        .unwrap();
    drop(closed_owner);
    let mut closed_owner = PairedMarketFile::open(&closed_file).unwrap();
    let closed = closed_owner.resume_historical_travel(layout).unwrap();
    assert_eq!(
        closed
            .mobility()
            .occupancy()
            .building_load(east)
            .unwrap()
            .capacity,
        0
    );
    assert_eq!(closed.mobility().population().goal_x()[0], 1895.0);
    let reloaded = closed_owner.historical_travel_frontier().unwrap();
    assert_eq!(
        closed_owner
            .dispatch_joined_food_choice(1, reloaded)
            .unwrap(),
        Some(MarketBranch::Central)
    );
    let redirect = closed_owner.resume_historical_travel(layout).unwrap();
    assert_eq!(redirect.mobility().population().goal_x()[0], 925.0);
    assert_eq!(redirect.mobility().population().x()[0], 1900.0);
    assert!(redirect.mobility().population().route_count()[0] > 0);
    let frontier = closed_owner.historical_travel_frontier().unwrap();
    closed_owner
        .fork_historical_travel(frontier.tick, frontier.revision, 100, false, &centre_file)
        .unwrap();
    let paid_centre = PairedMarketFile::open(&centre_file).unwrap();
    let centre_arrival = paid_centre.resume_historical_travel(layout).unwrap();
    assert_eq!(centre_arrival.mobility().population().x()[0], 925.0);
    assert_eq!(centre_arrival.mobility().population().y()[0], 910.0);
    assert_eq!(
        paid_centre
            .snapshot()
            .markets
            .map(|m| (m.cash, m.stock, m.sales)),
        [(2, 119, 1), (0, 50, 0)]
    );
    assert_eq!(paid_centre.snapshot().payroll.wallets, [98, 100]);
    assert_eq!(paid_centre.customers().unwrap().hunger(), &[48, 0]);
    for owner in [&paid_centre, &paid_east] {
        let snapshot = owner.snapshot();
        let checked = snapshot
            .payroll
            .wallets
            .iter()
            .map(|&v| u64::from(v))
            .sum::<u64>()
            + snapshot.markets.iter().map(|m| m.cash).sum::<u64>()
            + snapshot.farm.cash;
        assert_eq!(checked, 250);
    }
    let mut scene_world = layout.create_world(2, 1).unwrap();
    scene.captured_tick = 3;
    scene.navigation.tick = 3;
    scene.captured_time = 28_802.0;
    scene.navigation.time = 28_802.0;
    scene.navigation.agents[1].position = [925.0, 910.0];
    scene.navigation.agents[1].goal = [925.0, 910.0];
    scene_world
        .restore_household_visit_checkpoint(&scene)
        .unwrap();
    let mut waiting = PairedMarketFile::create(&waiting_file, snapshot).unwrap();
    waiting
        .attach_historical_waiting(
            &scene_world,
            &[90, 90],
            HistoricalFoodWaits {
                tick: 3,
                time: 28_802.0,
                east: &[HistoricalFoodWait {
                    resident_id: 1,
                    since: 28_800.0,
                }],
                central: &[HistoricalFoodWait {
                    resident_id: 2,
                    since: 28_801.0,
                }],
            },
        )
        .unwrap();
    waiting
        .attach_historical_travel(&scene_world, layout)
        .unwrap();
    let frontier = waiting.historical_travel_frontier().unwrap();
    assert_eq!(
        waiting.dispatch_joined_food_choice(1, frontier).unwrap(),
        Some(MarketBranch::East)
    );
    assert_eq!(waiting.historical_travel_frontier().unwrap(), frontier); // didn't lose original age or route
    waiting
        .set_unstaffed_joined_east_open(frontier, false)
        .unwrap();
    drop(waiting);
    let mut waiting = PairedMarketFile::open(&waiting_file).unwrap();
    let fixture = waiting.historical_travel_frontier().unwrap();
    assert_eq!(
        waiting.dispatch_joined_food_choice(1, fixture).unwrap(),
        Some(MarketBranch::Central)
    );
    assert_eq!(
        waiting
            .customers()
            .unwrap()
            .waiting()
            .clone()
            .into_iter()
            .collect::<Vec<_>>(),
        [(1, 28_801.0)]
    );
    assert_eq!(waiting.snapshot().payroll.wallets, [100, 100]);
}
