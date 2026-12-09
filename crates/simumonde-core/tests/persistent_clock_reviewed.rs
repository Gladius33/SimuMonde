use simumonde_core::{
    command_checkpoint::CheckpointError,
    command_transaction::{CommandError, CommandOutcome},
    scheduler::Config,
    scheduler_checkpoint::{
        ClockError, ClockReceiptCheck, LeasedPersistentClock, PersistentClock,
        ReviewedPersistentClock,
    },
};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn reviewed_clock_refuses_a_receipt_only_publication_change_under_the_writer_lease() {
    let dir = std::env::temp_dir().join(format!(
        "simumonde-clock-reviewed-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let test = std::panic::catch_unwind(|| {
        let live = dir.join("live");
        let check = dir.join("reviewed");
        PersistentClock::create(&live, Config::default()).unwrap();
        PersistentClock::backup(&live, &check).unwrap();
        let initial = fs::read(&check).unwrap();
        let mut clock = ReviewedPersistentClock::open(&live, &check).unwrap();
        assert_eq!(
            clock.submit("clock-reviewed-accepted", 0.0, true).unwrap(),
            CommandOutcome::Applied(0)
        );
        assert_eq!(
            clock
                .check_receipt("clock-reviewed-accepted", 0.0, true)
                .unwrap(),
            ClockReceiptCheck::Matched { ticks: 0 }
        );
        assert_eq!(
            clock
                .check_receipt("clock-reviewed-accepted", 0.0, false)
                .unwrap(),
            ClockReceiptCheck::Conflict
        );
        assert_eq!(
            clock
                .check_receipt("clock-reviewed-unknown", 0.0, false)
                .unwrap(),
            ClockReceiptCheck::UnknownOrEvicted
        );
        let admitted = fs::read(&live).unwrap();
        assert_eq!(
            clock.submit("clock-reviewed-accepted", 0.0, true).unwrap(),
            CommandOutcome::Replayed(0)
        );
        assert_eq!(fs::read(&live).unwrap(), admitted);
        assert!(matches!(
            ReviewedPersistentClock::open(&live, &check),
            Err(ClockError::Storage(CheckpointError::StalePublication))
        ));
        let mut external = LeasedPersistentClock::open(&live).unwrap();
        external
            .advance_paused("clock-reviewed-external", 0.0)
            .unwrap();
        assert!(matches!(
            clock.submit("clock-reviewed-accepted", 0.0, true),
            Err(CommandError::Persist(CheckpointError::WriterBusy))
        ));
        drop(external);
        let changed = fs::read(&live).unwrap();
        assert_ne!(changed, admitted);
        assert_eq!(
            PersistentClock::open(&live)
                .unwrap()
                .counters()
                .unwrap()
                .ticks,
            0
        );
        assert!(
            clock
                .check_receipt("clock-reviewed-accepted", 0.0, true)
                .is_err()
        );
        assert!(clock.status().is_err());
        assert!(matches!(
            clock.submit("clock-reviewed-accepted", 0.0, true),
            Err(CommandError::Persist(CheckpointError::StalePublication))
        ));
        assert_eq!(fs::read(&live).unwrap(), changed);
        assert_eq!(fs::read(&check).unwrap(), initial);
    });
    let _ = fs::remove_dir_all(&dir);
    if let Err(failure) = test {
        std::panic::resume_unwind(failure);
    }
}
