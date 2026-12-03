use super::{POLICY, before_boundary, same};
use simumonde_agents::food_queue::MarketCashCycle;
use simumonde_agents::navigation_market::{
    MarketAdvance, NavigationMarket, NavigationMarketReceipt, NavigationMarketSession,
    NavigationMarketSessionError,
};
use simumonde_core::command_receipts::ReceiptError;
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-joined-receipts-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const FIRST: MarketAdvance<'static> = MarketAdvance {
    now_seconds: 29_100,
    policy: POLICY,
    closing_slots: &[],
};

#[test]
fn old_receipt_returns_the_original_paid_boundary_after_further_motion_and_reopen() {
    const KEY: &str = "joined-command-01";
    let tmp = Scratch::new();
    let path = tmp.0.join("joint");
    let (setup, initial) = before_boundary();
    let original_x = initial.navigation.agents[0].position[0];
    let world = NavigationMarket::from_checkpoint(setup.clone(), initial).unwrap();
    let first_result;
    let committed;
    {
        let mut session = NavigationMarketSession::create(&path, &world).unwrap();
        assert!(NavigationMarket::open_file(&path, setup.clone()).is_err());
        let CommandOutcome::Applied(receipt) = session.submit(KEY, FIRST).unwrap() else {
            panic!("first command")
        };
        assert_eq!(
            receipt,
            NavigationMarketReceipt {
                advanced: true,
                simulation_second: 29_100,
                navigation_tick: 1,
                payroll_wages: Some(7),
                procurement_quantity: Some(17),
            }
        );
        first_result = receipt;
        let boundary = session.checkpoint().unwrap();
        assert!(boundary.navigation.agents[0].position[0] > original_x);
        assert_eq!(boundary.market.state.wallets, [0, 7, 0]);
        session
            .submit(
                "joined-command-02",
                MarketAdvance {
                    now_seconds: 29_101,
                    ..FIRST
                },
            )
            .unwrap();
        committed = session.checkpoint().unwrap();
        assert!(
            committed.navigation.agents[0].position[0] > boundary.navigation.agents[0].position[0]
        );
    }
    let bytes = fs::read(&path).unwrap();
    let mut restarted = NavigationMarketSession::open(&path, setup).unwrap();
    assert_eq!(
        restarted.submit(KEY, FIRST).unwrap(),
        CommandOutcome::Replayed(first_result)
    );
    let changed = [
        MarketAdvance {
            now_seconds: 29_101,
            ..FIRST
        },
        MarketAdvance {
            closing_slots: &[0],
            ..FIRST
        },
        MarketAdvance {
            policy: simumonde_agents::food_queue::MarketPeriodPolicy {
                cash: MarketCashCycle {
                    connected: false,
                    ..POLICY.cash
                },
                ..POLICY
            },
            ..FIRST
        },
    ];
    for command in changed {
        assert!(matches!(
            restarted.submit(KEY, command),
            Err(CommandError::Receipt(ReceiptError::ConflictingPayload))
        ));
    }
    same(&restarted.checkpoint().unwrap(), &committed);
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn failed_late_market_action_leaves_key_and_checkpoint_available() {
    const KEY: &str = "joined-command-01";
    let tmp = Scratch::new();
    let path = tmp.0.join("joint");
    let (setup, initial) = before_boundary();
    let world = NavigationMarket::from_checkpoint(setup, initial.clone()).unwrap();
    let mut session = NavigationMarketSession::create(&path, &world).unwrap();
    let bytes = fs::read(&path).unwrap();
    for bad in [
        MarketAdvance {
            closing_slots: &[0; 9],
            ..FIRST
        },
        MarketAdvance {
            closing_slots: &[99],
            ..FIRST
        },
    ] {
        assert!(matches!(
            session.submit(KEY, bad),
            Err(CommandError::Apply(
                NavigationMarketSessionError::InvalidInput
                    | NavigationMarketSessionError::Advance(_)
            ))
        ));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        same(&session.checkpoint().unwrap(), &initial);
    }
    assert!(matches!(
        session.submit(KEY, FIRST),
        Ok(CommandOutcome::Applied(_))
    ));
}

#[test]
fn legacy_checkpoint_is_unpaused_and_retained_receipts_survive_the_first_pause_write() {
    use simumonde_core::command_checkpoint;
    const ADVANCE: &str = "joined-command-01";
    const PAUSE: &str = "joined-command-02";
    const NEXT: &str = "joined-command-03";
    let tmp = Scratch::new();
    let path = tmp.0.join("joint");
    let (setup, initial) = before_boundary();
    let active = NavigationMarket::from_checkpoint(setup.clone(), initial).unwrap();
    let mut session = NavigationMarketSession::create(&path, &active).unwrap();
    let applied = match session.submit(ADVANCE, FIRST).unwrap() {
        CommandOutcome::Applied(result) => result,
        _ => panic!("first command"),
    };
    drop(session);

    // Rebuild a genuine legacy envelope using the unmodified V1 command
    // fingerprint/receipt and nested world record, without a pause flag.
    let latest = command_checkpoint::load(&path).unwrap();
    assert_eq!(&latest.state[..9], b"SMNMRC02\x00");
    let legacy = [b"SMNMRC01".as_slice(), &latest.state[9..]].concat();
    command_checkpoint::save(&path, &legacy, &latest.receipts).unwrap();
    let legacy_file = fs::read(&path).unwrap();
    let mut reopened = NavigationMarketSession::open(&path, setup.clone()).unwrap();
    assert!(!reopened.is_paused().unwrap());
    assert_eq!(
        reopened.submit(ADVANCE, FIRST).unwrap(),
        CommandOutcome::Replayed(applied)
    );
    assert_eq!(fs::read(&path).unwrap(), legacy_file);

    let boundary = reopened.checkpoint().unwrap();
    let applied_pause = match reopened.set_paused(PAUSE, true).unwrap() {
        CommandOutcome::Applied(result) => result,
        _ => panic!("first pause"),
    };
    assert!(applied_pause.paused && applied_pause.changed);
    assert_eq!(applied_pause.simulation_second, 29_100);
    let paused_file = fs::read(&path).unwrap();
    assert_eq!(
        &command_checkpoint::load(&path).unwrap().state[..9],
        b"SMNMRC02\x01"
    );
    drop(reopened);
    let mut reopened = NavigationMarketSession::open(&path, setup).unwrap();
    assert!(reopened.is_paused().unwrap());
    let next = MarketAdvance {
        now_seconds: 29_101,
        ..FIRST
    };
    assert!(matches!(
        reopened.submit(NEXT, next),
        Err(CommandError::Apply(NavigationMarketSessionError::Paused))
    ));
    assert!(matches!(
        reopened.set_paused(PAUSE, false),
        Err(CommandError::Receipt(ReceiptError::ConflictingPayload))
    ));
    assert!(matches!(
        reopened.set_paused(ADVANCE, true),
        Err(CommandError::Receipt(ReceiptError::ConflictingPayload))
    ));
    assert_eq!(fs::read(&path).unwrap(), paused_file);
    same(&reopened.checkpoint().unwrap(), &boundary);
    assert!(matches!(
        reopened.set_paused("joined-command-04", false),
        Ok(CommandOutcome::Applied(_))
    ));
    assert!(matches!(
        reopened.submit(NEXT, next),
        Ok(CommandOutcome::Applied(_))
    ));
    let resumed = fs::read(&path).unwrap();
    assert_eq!(
        reopened.set_paused(PAUSE, true).unwrap(),
        CommandOutcome::Replayed(applied_pause)
    );
    assert!(!reopened.is_paused().unwrap());
    assert_eq!(fs::read(&path).unwrap(), resumed);
    assert_eq!(
        reopened.checkpoint().unwrap().market.state.wallets,
        [0, 7, 0]
    );
}
