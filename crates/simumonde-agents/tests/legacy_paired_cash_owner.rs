#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::regional_supply::PairedMarketFile,
    wage::{Firm, claim_index::IndexedClaim},
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const SEED: &str = "SIMUMONDE_LEGACY_PAIRED_CASH_SEED";
const POST_PATH: &str = "SIMUMONDE_LEGACY_PAIRED_CASH_POST_PATH";
const OBSERVE_AT: &str = "SIMUMONDE_LEGACY_PAIRED_CASH_OBSERVE_AT";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn archived_paired_cash_seed_survives_separate_owner_processes() {
    // Recursion is only a fresh native process opening an actual typed file.
    if let Some(path) = std::env::var_os(POST_PATH) {
        let at = std::env::var(OBSERVE_AT).unwrap().parse().unwrap();
        let mut owner = PairedMarketFile::open(&PathBuf::from(path)).unwrap();
        owner.advance(at).unwrap();
        return;
    }
    let Some(seed) = std::env::var_os(SEED).map(PathBuf::from) else {
        return; // Real private archived fixture is supplied by the Python acceptance.
    };
    let with_history =
        std::env::var("SIMUMONDE_LEGACY_PAIRED_CASH_LEDGER").as_deref() == Ok("present");
    let initial_bytes = fs::read(&seed).unwrap();
    let owner = PairedMarketFile::open(&seed).unwrap();
    let initial = owner.snapshot();
    assert_eq!(
        (initial.phase.last_period, initial.phase.observed_through),
        (28_800, 29_098)
    );
    assert_eq!(initial.closures.closed_edges, [(0, 1)]);
    assert_eq!(initial.assignments[5], Some(Firm::EastMarket));
    assert_eq!(initial.payroll.wallets[5], 65_531);
    assert_eq!(
        (
            initial.payroll.accounts[0].account.cursor,
            initial.payroll.accounts[1].account.cursor
        ),
        (2, 4)
    );
    assert_eq!(
        initial.payroll.claims,
        [
            IndexedClaim {
                firm: Firm::Market,
                slot: 5,
                due: 3
            },
            IndexedClaim {
                firm: Firm::EastMarket,
                slot: 5,
                due: 3
            },
        ]
    );
    assert_eq!(
        initial
            .markets
            .map(|market| (market.cash, market.stock, market.price)),
        if with_history {
            [(27, 5, 4), (60, 7, 4)]
        } else {
            [(30, 4, 2), (60, 7, 4)]
        }
    );
    let historical_sales = if with_history { [1, 2] } else { [0, 0] };
    let historical_wages = if with_history { [3, 6] } else { [0, 0] };
    let historical_sequences = if with_history { [3, 5] } else { [0, 0] };
    assert_eq!(initial.markets.map(|market| market.sales), historical_sales);
    assert_eq!(
        initial.markets.map(|market| market.ledger_seq),
        historical_sequences
    );
    for index in 0..2 {
        assert_eq!(
            initial.payroll.accounts[index].account.wages_paid,
            historical_wages[index]
        );
        assert_eq!(
            initial.payroll.accounts[index].account.ledger_seq,
            historical_sequences[index]
        );
    }

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "simumonde-legacy-paired-cash-{}-{nonce}",
        std::process::id()
    )));
    fs::create_dir(&scratch.0).unwrap();
    let observed = scratch.0.join("observed");
    let direct = scratch.0.join("direct");
    fs::write(&observed, &initial_bytes).unwrap();
    fs::write(&direct, &initial_bytes).unwrap();

    let run = |time: &str| {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "archived_paired_cash_seed_survives_separate_owner_processes",
            ])
            .env(POST_PATH, &observed)
            .env(OBSERVE_AT, time)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "native owner process did not complete"
        );
        // Guard against accidentally running zero tests after a rename.
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    };
    run("29099");
    let owner = PairedMarketFile::open(&observed).unwrap();
    assert_eq!(owner.snapshot().phase.observed_through, 29_099);
    assert_eq!(owner.snapshot().payroll, initial.payroll);
    run("29100");

    let posted = PairedMarketFile::open(&observed).unwrap();
    let post = posted.snapshot();
    assert_eq!(
        (post.phase.last_period, post.phase.observed_through),
        (29_100, 29_100)
    );
    assert_eq!(post.payroll.wallets[5], 65_535);
    assert_eq!(
        post.payroll.accounts[0].account.wages_paid,
        historical_wages[0] + 3
    );
    assert_eq!(
        post.payroll.accounts[1].account.wages_paid,
        historical_wages[1] + 1
    );
    assert_eq!(post.markets.map(|market| market.sales), historical_sales);
    assert_eq!(
        post.markets.map(|market| market.ledger_seq),
        [historical_sequences[0] + 2, historical_sequences[1] + 1]
    );
    for index in 0..2 {
        assert_eq!(
            post.payroll.accounts[index].account.ledger_seq,
            post.markets[index].ledger_seq
        );
    }
    assert_eq!(
        post.payroll.claims,
        [IndexedClaim {
            firm: Firm::EastMarket,
            slot: 5,
            due: 2
        }]
    );
    assert_eq!(
        post.markets.map(|market| (market.cash, market.stock)),
        if with_history {
            [(14, 15), (59, 7)]
        } else {
            [(17, 14), (59, 7)]
        }
    );
    assert_eq!(
        (post.farm.cash, post.farm.stock),
        (if with_history { 31 } else { 27 }, 0)
    );

    let mut unbroken = PairedMarketFile::open(&direct).unwrap();
    let effects = unbroken.advance(29_100).unwrap().unwrap();
    assert_eq!(effects.wages, [3, 1]);
    assert_eq!(effects.procurement.map(|market| market.quantity), [10, 0]);
    assert_eq!(fs::read(&direct).unwrap(), fs::read(&observed).unwrap());

    let published = fs::read(&observed).unwrap();
    run("29100");
    assert_eq!(fs::read(&observed).unwrap(), published);
    assert_eq!(fs::read(&seed).unwrap(), initial_bytes);
}

#[test]
fn archived_paired_funding_restarts_and_preserves_boundaries() {
    use simumonde_agents::food_queue::regional_supply::PairedCustomerFrame;

    const AID_SEED: &str = "SIMUMONDE_LEGACY_PAIRED_AID_SEED";
    const AID_PATH: &str = "SIMUMONDE_LEGACY_PAIRED_AID_PATH";
    const AID_STEP: &str = "SIMUMONDE_LEGACY_PAIRED_AID_STEP";

    let households = std::env::var_os("SIMUMONDE_LEGACY_PAIRED_HOUSEHOLD_PROFILE").is_some();
    let serve = |owner: &mut PairedMarketFile, first| {
        let report = owner
            .serve_customers(PairedCustomerFrame {
                tick: if first { 13 } else { 14 },
                now: if first { 29_098.5 } else { 29_099.0 },
                central_arrivals: if first { &[0] } else { &[] },
                east_arrivals: if first { &[] } else { &[2] },
            })
            .unwrap();
        assert_eq!(report.central_served, if first { &[0][..] } else { &[] });
        assert!(report.east_served.is_empty());
    };
    if let Some(path) = std::env::var_os(AID_PATH) {
        let mut owner = PairedMarketFile::open(&PathBuf::from(path)).unwrap();
        serve(
            &mut owner,
            std::env::var(AID_STEP).as_deref() == Ok("first"),
        );
        return;
    }
    let Some(seed) = std::env::var_os(AID_SEED).map(PathBuf::from) else {
        return; // Real private archived fixture is supplied by the Python acceptance.
    };
    let original = fs::read(&seed).unwrap();
    let mut owner = PairedMarketFile::open(&seed).unwrap();
    let initial = owner.snapshot().clone();
    let customers = owner.customers().unwrap();
    assert_eq!(
        (customers.tick(), customers.observed_through()),
        (12, 29_098.0)
    );
    assert_eq!([customers.hunger()[0], customers.hunger()[2]], [90, 95]);
    assert_eq!(customers.household_trust(), Some(&[35, 70, 100][..]));
    assert_eq!(customers.household_transferred(), Some(0));
    if households {
        assert!(customers.public_food_aid().is_none());
    } else {
        let public = customers.public_food_aid().unwrap();
        assert_eq!((public.fiscal.treasury, public.fiscal.ledger_seq), (125, 8));
        assert_eq!(
            (
                public.fiscal.assessed_day,
                public.fiscal.revenue,
                public.budget_day,
                public.spent
            ),
            (0, 0, 0, 0)
        );
    }
    assert_eq!(initial.markets.map(|market| market.ledger_seq), [3, 5]);
    assert_eq!(
        &initial.payroll.wallets[..4],
        &[1, if households { 3 } else { 0 }, 0, 0]
    );

    let scratch = Scratch(std::env::temp_dir().join(format!(
        "simumonde-legacy-paired-aid-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    )));
    fs::create_dir(&scratch.0).unwrap();
    let resumed = scratch.0.join("resumed");
    let direct = scratch.0.join("direct");
    fs::write(&resumed, &original).unwrap();
    fs::write(&direct, &original).unwrap();

    let run = |step: &str| {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "archived_paired_funding_restarts_and_preserves_boundaries",
            ])
            .env(AID_PATH, &resumed)
            .env(AID_STEP, step)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "native aid owner did not complete: {:?}",
            output
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    };
    run("first");
    owner = PairedMarketFile::open(&resumed).unwrap();
    let first = owner.snapshot().clone();
    let customers = owner.customers().unwrap();
    let public = customers.public_food_aid();
    if households {
        assert!(public.is_none());
        assert_eq!(customers.household_trust(), Some(&[37, 70, 100][..]));
    } else {
        let public = public.unwrap();
        assert_eq!(
            (
                public.fiscal.treasury,
                public.spent,
                public.fiscal.ledger_seq
            ),
            (122, 3, 10)
        );
    }
    assert_eq!(first.markets.map(|market| market.ledger_seq), [5, 5]);
    assert_eq!(first.markets[0].cash, initial.markets[0].cash + 4);
    assert_eq!(first.markets[0].stock, initial.markets[0].stock - 1);
    assert_eq!(first.markets[0].sales, initial.markets[0].sales + 1);
    assert_eq!(first.markets[1], initial.markets[1]);
    assert_eq!(&first.payroll.wallets[..4], &[0, 0, 0, 0]);
    assert_eq!(
        customers.household_transferred(),
        Some(if households { 3 } else { 0 })
    );

    run("second");
    owner = PairedMarketFile::open(&resumed).unwrap();
    assert_eq!(owner.snapshot(), &first);
    assert_eq!(owner.customers().unwrap().public_food_aid(), public);
    assert!(owner.customers().unwrap().waiting().is_empty());

    let published = fs::read(&resumed).unwrap();
    assert!(
        owner
            .serve_customers(PairedCustomerFrame {
                tick: 14,
                now: 29_099.0,
                central_arrivals: &[],
                east_arrivals: &[2],
            })
            .is_err()
    );
    assert_eq!(fs::read(&resumed).unwrap(), published);
    let mut continuous = PairedMarketFile::open(&direct).unwrap();
    serve(&mut continuous, true);
    serve(&mut continuous, false);
    assert_eq!(fs::read(&direct).unwrap(), published);
    assert_eq!(fs::read(&seed).unwrap(), original);
}

#[test]
fn archived_paired_administrative_east_closure_and_reopen() {
    use simumonde_agents::food_queue::regional_supply::PairedCustomerFrame;

    const SEED: &str = "SIMUMONDE_LEGACY_PAIRED_CLOSED_SEED";
    const CHILD: &str = "SIMUMONDE_LEGACY_PAIRED_CLOSED_CHILD";
    const STEP: &str = "SIMUMONDE_LEGACY_PAIRED_CLOSED_STEP";
    const TEST: &str = "archived_paired_administrative_east_closure_and_reopen";

    let closed_sale = || PairedCustomerFrame {
        tick: 13,
        now: 29_098.5,
        central_arrivals: &[],
        east_arrivals: &[2],
    };
    let reopened_sale = || PairedCustomerFrame {
        tick: 14,
        now: 29_100.5,
        central_arrivals: &[],
        east_arrivals: &[2],
    };
    let perform = |owner: &mut PairedMarketFile, step: &str| match step {
        "closed-sale" => {
            assert!(
                owner
                    .serve_customers(closed_sale())
                    .unwrap()
                    .east_served
                    .is_empty()
            );
            assert!(owner.customers().unwrap().waiting().is_empty());
        }
        "due" => {
            let result = owner.advance(29_100).unwrap().unwrap();
            assert_eq!(result.procurement[1].quantity, 0);
            assert_eq!(result.wages, [3, 1]);
        }
        "reopen" => {
            let mut policy = owner.snapshot().policy;
            assert!(policy.central_open);
            assert!(!policy.east_open);
            policy.east_open = true;
            assert!(owner.set_policy(policy).unwrap());
        }
        "sale" => {
            assert_eq!(
                owner.serve_customers(reopened_sale()).unwrap().east_served,
                [2]
            );
        }
        _ => panic!("unexpected operation"),
    };
    if let Some(path) = std::env::var_os(CHILD) {
        let mut owner = PairedMarketFile::open(&PathBuf::from(path)).unwrap();
        perform(&mut owner, &std::env::var(STEP).unwrap());
        return;
    }
    let Some(seed) = std::env::var_os(SEED).map(PathBuf::from) else {
        return;
    };
    let original = fs::read(&seed).unwrap();
    let owner = PairedMarketFile::open(&seed).unwrap();
    let initial = owner.snapshot().clone();
    assert!(initial.policy.central_open);
    assert!(!initial.policy.east_open);
    assert_eq!(initial.assignments[5], Some(Firm::EastMarket));
    assert_eq!(
        initial.payroll.claims,
        [
            IndexedClaim {
                firm: Firm::Market,
                slot: 5,
                due: 3
            },
            IndexedClaim {
                firm: Firm::EastMarket,
                slot: 5,
                due: 4
            },
        ]
    );
    assert!(!initial.payroll.accounts[1].liquidating);
    assert_eq!(initial.payroll.wallets[2], 8);
    assert_eq!((initial.markets[1].cash, initial.markets[1].stock), (60, 7));

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "simumonde-legacy-paired-closed-{}-{nonce}",
        std::process::id()
    )));
    fs::create_dir(&scratch.0).unwrap();
    let restarted = scratch.0.join("restarted");
    let direct = scratch.0.join("direct");
    fs::write(&restarted, &original).unwrap();
    fs::write(&direct, &original).unwrap();
    let run = |step: &str| {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST])
            .env(CHILD, &restarted)
            .env(STEP, step)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "native closure step failed: {output:?}"
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    };
    run("closed-sale");
    assert_eq!(
        PairedMarketFile::open(&restarted).unwrap().snapshot(),
        &initial
    );
    run("due");
    let due = PairedMarketFile::open(&restarted)
        .unwrap()
        .snapshot()
        .clone();
    assert!(!due.policy.east_open);
    assert_eq!(
        due.payroll.claims,
        [IndexedClaim {
            firm: Firm::EastMarket,
            slot: 5,
            due: 3
        }]
    );
    assert_eq!(due.payroll.wallets[5], 65_535);
    assert_eq!(
        (
            due.markets[1].cash,
            due.markets[1].stock,
            due.markets[1].sales
        ),
        (59, initial.markets[1].stock, initial.markets[1].sales)
    );
    run("reopen");
    let reopened = PairedMarketFile::open(&restarted)
        .unwrap()
        .snapshot()
        .clone();
    assert!(reopened.policy.east_open);
    assert_eq!(reopened.markets, due.markets);
    assert_eq!(reopened.payroll, due.payroll);
    run("sale");
    let posted = PairedMarketFile::open(&restarted)
        .unwrap()
        .snapshot()
        .clone();
    assert_eq!(posted.payroll.wallets[2], 4);
    assert_eq!(posted.payroll.claims, due.payroll.claims);
    assert_eq!(posted.markets[0], due.markets[0]);
    assert_eq!(
        (
            posted.markets[1].cash,
            posted.markets[1].stock,
            posted.markets[1].sales
        ),
        (63, 6, initial.markets[1].sales + 1)
    );
    let mut continuous = PairedMarketFile::open(&direct).unwrap();
    for step in ["closed-sale", "due", "reopen", "sale"] {
        perform(&mut continuous, step);
    }
    assert_eq!(fs::read(&direct).unwrap(), fs::read(&restarted).unwrap());
    assert_eq!(fs::read(&seed).unwrap(), original);
}

#[test]
fn archived_paired_waits_survive_separate_owner_processes() {
    use simumonde_agents::food_queue::regional_supply::PairedCustomerFrame;

    const SEED: &str = "SIMUMONDE_LEGACY_PAIRED_WAITING_SEED";
    const CHILD: &str = "SIMUMONDE_LEGACY_PAIRED_WAITING_CHILD";
    const TEST: &str = "archived_paired_waits_survive_separate_owner_processes";

    let serve = |owner: &mut PairedMarketFile| {
        let report = owner
            .serve_customers(PairedCustomerFrame {
                tick: 13,
                now: 29_098.15,
                central_arrivals: &[0, 1],
                east_arrivals: &[2],
            })
            .unwrap();
        assert_eq!(report.central_served, [1]);
        assert_eq!(report.east_served, [2]);
        assert!((report.central_wait_seconds - 0.65).abs() < 1e-8);
        assert!((report.east_wait_seconds - 0.65).abs() < 1e-8);
    };
    if let Some(path) = std::env::var_os(CHILD) {
        serve(&mut PairedMarketFile::open(&PathBuf::from(path)).unwrap());
        return;
    }
    let Some(seed) = std::env::var_os(SEED).map(PathBuf::from) else {
        return;
    };
    let original = fs::read(&seed).unwrap();
    let owner = PairedMarketFile::open(&seed).unwrap();
    let before = owner.snapshot();
    let customers = owner.customers().unwrap();
    assert_eq!(customers.tick(), 12);
    assert_eq!(
        customers
            .waiting()
            .iter()
            .map(|(&slot, &time)| (slot, time))
            .collect::<Vec<_>>(),
        [(0, 29_097.75), (1, 29_097.5), (2, 29_097.5)]
    );
    assert_eq!(&before.payroll.wallets[..3], &[20; 3]);
    assert!(customers.public_food_aid().is_none());

    let scratch = Scratch(std::env::temp_dir().join(format!(
        "simumonde-legacy-paired-waiting-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    )));
    fs::create_dir(&scratch.0).unwrap();
    let restarted = scratch.0.join("restarted");
    let direct = scratch.0.join("direct");
    fs::write(&restarted, &original).unwrap();
    fs::write(&direct, &original).unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST])
        .env(CHILD, &restarted)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "native archived queue step failed: {output:?}"
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    let resumed = PairedMarketFile::open(&restarted).unwrap();
    assert_eq!(&resumed.snapshot().payroll.wallets[..3], &[20, 16, 16]);
    assert_eq!(
        resumed.customers().unwrap().waiting().get(&0),
        Some(&29_097.75)
    );
    assert_eq!(resumed.customers().unwrap().waiting().len(), 1);
    let mut continuous = PairedMarketFile::open(&direct).unwrap();
    serve(&mut continuous);
    assert_eq!(fs::read(&direct).unwrap(), fs::read(&restarted).unwrap());
    assert_eq!(fs::read(&seed).unwrap(), original);
}

#[test]
fn archived_paired_spent_aid_is_not_reapplied() {
    use simumonde_agents::food_queue::regional_supply::PairedCustomerFrame;

    const SEED: &str = "SIMUMONDE_LEGACY_PAIRED_SPENT_AID_SEED";
    const CHILD: &str = "SIMUMONDE_LEGACY_PAIRED_SPENT_AID_CHILD";
    const TEST: &str = "archived_paired_spent_aid_is_not_reapplied";
    let frame = |tick, now| PairedCustomerFrame {
        tick,
        now,
        central_arrivals: &[],
        east_arrivals: &[2],
    };
    if let Some(path) = std::env::var_os(CHILD) {
        let path = PathBuf::from(path);
        let mut owner = PairedMarketFile::open(&path).unwrap();
        let start = fs::read(&path).unwrap();
        assert!(owner.serve_customers(frame(12, 29_098.0)).is_err());
        assert_eq!(fs::read(&path).unwrap(), start);
        assert!(
            owner
                .serve_customers(frame(13, 29_098.5))
                .unwrap()
                .east_served
                .is_empty()
        );
        return;
    }
    let Some(seed) = std::env::var_os(SEED).map(PathBuf::from) else {
        return;
    };
    let original = fs::read(&seed).unwrap();
    let owner = PairedMarketFile::open(&seed).unwrap();
    let start = owner.snapshot();
    let customers = owner.customers().unwrap();
    let aid = customers.public_food_aid().unwrap();
    assert_eq!(
        (customers.tick(), customers.observed_through()),
        (12, 29_098.0)
    );
    assert_eq!(
        (aid.fiscal.treasury, aid.spent, aid.budget_day),
        (122, 3, 0)
    );
    assert_eq!(aid.fiscal.ledger_seq, 10);
    assert_eq!(start.markets.map(|market| market.ledger_seq), [5, 5]);
    assert_eq!(start.markets.map(|market| market.sales), [2, 2]);
    assert_eq!(start.markets.map(|market| market.cash), [31, 60]);
    assert_eq!(&start.payroll.wallets[..4], &[0, 0, 0, 20]);

    let scratch = Scratch(std::env::temp_dir().join(format!(
        "simumonde-legacy-paired-spent-aid-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    )));
    fs::create_dir(&scratch.0).unwrap();
    let restarted = scratch.0.join("restarted");
    let direct = scratch.0.join("direct");
    fs::write(&restarted, &original).unwrap();
    fs::write(&direct, &original).unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST])
        .env(CHILD, &restarted)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "native archived spent-aid replay failed: {output:?}"
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    let resumed = PairedMarketFile::open(&restarted).unwrap();
    assert_eq!(resumed.snapshot(), start);
    assert_eq!(resumed.customers().unwrap().public_food_aid(), Some(aid));
    let mut continuous = PairedMarketFile::open(&direct).unwrap();
    continuous.serve_customers(frame(13, 29_098.5)).unwrap();
    assert_eq!(fs::read(&direct).unwrap(), fs::read(&restarted).unwrap());
    assert_eq!(fs::read(&seed).unwrap(), original);
}

#[test]
fn archived_paired_farm_production_is_not_reapplied() {
    use simumonde_agents::food_queue::regional_supply::PairedFarmProduction;

    const SEED: &str = "SIMUMONDE_LEGACY_PAIRED_CROP_SEED";
    const CHILD: &str = "SIMUMONDE_LEGACY_PAIRED_CROP_CHILD";
    const STEP: &str = "SIMUMONDE_LEGACY_PAIRED_CROP_STEP";
    const TEST: &str = "archived_paired_farm_production_is_not_reapplied";
    let spell = |owner: &mut PairedMarketFile, now| {
        let result = owner.advance(now).unwrap();
        if now == 29_400 {
            assert_eq!(result.unwrap().procurement.map(|r| r.quantity), [3, 0]);
        } else {
            assert!(result.is_none());
        }
    };
    if let Some(path) = std::env::var_os(CHILD) {
        let path = PathBuf::from(path);
        let mut owner = PairedMarketFile::open(&path).unwrap();
        let now = std::env::var(STEP).unwrap().parse().unwrap();
        spell(&mut owner, now);
        return;
    }
    let Some(seed) = std::env::var_os(SEED).map(PathBuf::from) else {
        return;
    };
    let original = fs::read(&seed).unwrap();
    let owner = PairedMarketFile::open(&seed).unwrap();
    let snap = owner.snapshot();
    let production = owner.farm_production().unwrap();
    assert_eq!(
        production,
        PairedFarmProduction {
            total_produced: 3,
            yield_multiplier: 2.0
        }
    );
    assert_eq!(
        (snap.phase.last_period, snap.phase.observed_through),
        (29_100, 29_101)
    );
    assert_eq!((snap.farm.cash, snap.farm.stock), (2, 1));
    assert_eq!(
        snap.markets.map(|m| (m.cash, m.stock, m.ledger_seq)),
        [(8, 2, 1), (10, 0, 0)]
    );

    let scratch = Scratch(std::env::temp_dir().join(format!(
        "simumonde-legacy-paired-crop-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    )));
    fs::create_dir(&scratch.0).unwrap();
    let restarted = scratch.0.join("restarted");
    let direct = scratch.0.join("direct");
    fs::write(&restarted, &original).unwrap();
    fs::write(&direct, &original).unwrap();
    let run = |time: &str| {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST])
            .env(CHILD, &restarted)
            .env(STEP, time)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "native archived crop step failed: {output:?}"
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    };
    run("29399");
    let early = PairedMarketFile::open(&restarted).unwrap();
    assert_eq!(early.farm_production(), Some(production));
    assert_eq!(
        (early.snapshot().farm.cash, early.snapshot().farm.stock),
        (2, 1)
    );
    run("29400");
    let mut resumed = PairedMarketFile::open(&restarted).unwrap();
    assert_eq!(resumed.farm_production().unwrap().total_produced, 5);
    assert_eq!(
        (resumed.snapshot().farm.cash, resumed.snapshot().farm.stock),
        (5, 0)
    );
    assert_eq!(
        resumed
            .snapshot()
            .markets
            .map(|m| (m.cash, m.stock, m.ledger_seq)),
        [(5, 5, 2), (10, 0, 0)]
    );
    let published = fs::read(&restarted).unwrap();
    assert!(resumed.advance(29_400).unwrap().is_none());
    assert_eq!(fs::read(&restarted).unwrap(), published);
    let mut continuous = PairedMarketFile::open(&direct).unwrap();
    spell(&mut continuous, 29_400);
    assert_eq!(fs::read(&direct).unwrap(), published);
    assert_eq!(fs::read(&seed).unwrap(), original);
}
