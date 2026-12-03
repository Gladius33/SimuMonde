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
