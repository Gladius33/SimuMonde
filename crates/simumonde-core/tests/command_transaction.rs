use simumonde_core::command_receipts::{CommandReceipts, ReceiptError};
use simumonde_core::command_transaction::{CommandError, CommandOutcome, execute};

const KEY: &str = "increment-000001";
const DIGEST: [u8; 32] = [3; 32];

#[test]
fn application_failure_does_not_persist_or_consume_the_key() {
    let mut state = vec![1];
    let mut receipts = CommandReceipts::<usize>::default();
    let result = execute(
        &mut state,
        &mut receipts,
        KEY,
        DIGEST,
        |candidate| {
            candidate.push(5);
            Err("invalid world action")
        },
        |_, _| -> Result<(), ()> { panic!("failed action must not persist") },
    );
    assert_eq!(result, Err(CommandError::Apply("invalid world action")));
    assert_eq!(state, [1]);
    assert!(receipts.is_empty());
}

#[test]
fn persistence_failure_rolls_back_both_and_can_retry() {
    let mut state = vec![1];
    let mut receipts = CommandReceipts::default();
    let change = |candidate: &mut Vec<i32>| {
        candidate.push(7);
        Ok::<_, ()>(candidate.len())
    };
    let failed = execute(
        &mut state,
        &mut receipts,
        KEY,
        DIGEST,
        change,
        |staged, staged_receipts| {
            assert_eq!(staged, &[1, 7]);
            assert_eq!(staged_receipts.lookup(KEY, DIGEST), Ok(Some(&2)));
            Err("storage error")
        },
    );
    assert_eq!(failed, Err(CommandError::Persist("storage error")));
    assert_eq!(state, [1]);
    assert!(receipts.is_empty());

    let mut durable_image = None;
    let applied = execute(
        &mut state,
        &mut receipts,
        KEY,
        DIGEST,
        change,
        |staged, staged_receipts| {
            durable_image = Some((staged.clone(), staged_receipts.snapshot()));
            Ok::<_, &str>(())
        },
    );
    assert_eq!(applied, Ok(CommandOutcome::Applied(2)));
    assert_eq!(state, [1, 7]);
    let (mut restarted, snapshot) = durable_image.unwrap();
    let mut restored_receipts = CommandReceipts::default();
    restored_receipts.restore(snapshot).unwrap();

    let replayed = execute(
        &mut restarted,
        &mut restored_receipts,
        KEY,
        DIGEST,
        |_| -> Result<_, ()> { panic!("replay must not change the world") },
        |_, _| -> Result<(), ()> { panic!("replay must not write again") },
    );
    assert_eq!(replayed, Ok(CommandOutcome::Replayed(2)));
    let conflicting = execute(
        &mut restarted,
        &mut restored_receipts,
        KEY,
        [2; 32],
        |_| -> Result<_, ()> { panic!("conflict must not change the world") },
        |_, _| -> Result<(), ()> { panic!("conflict must not persist") },
    );
    assert_eq!(
        conflicting,
        Err(CommandError::Receipt(ReceiptError::ConflictingPayload))
    );
    assert_eq!(restarted, [1, 7]);
    assert_eq!(restored_receipts.len(), 1);
}
