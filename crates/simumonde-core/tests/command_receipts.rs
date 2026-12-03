use simumonde_core::command_receipts::{CommandReceipts, RECEIPT_LIMIT, Receipt, ReceiptError};

const KEY: &str = "command-00000001";

#[test]
fn restored_receipts_return_the_original_result_and_reject_conflicts() {
    let mut store = CommandReceipts::default();
    assert!(store.record_success(KEY, [7; 32], 41).unwrap());
    assert!(!store.record_success(KEY, [7; 32], 42).unwrap());
    let saved = store.snapshot();

    let mut restarted = CommandReceipts::default();
    restarted.restore(saved).unwrap();
    assert_eq!(restarted.lookup(KEY, [7; 32]), Ok(Some(&41)));
    assert_eq!(
        restarted.lookup(KEY, [8; 32]),
        Err(ReceiptError::ConflictingPayload)
    );
    assert_eq!(
        restarted.record_success(KEY, [8; 32], 42),
        Err(ReceiptError::ConflictingPayload)
    );
    assert_eq!(
        restarted.lookup("invalid", [7; 32]),
        Err(ReceiptError::InvalidKey)
    );
    assert_eq!(restarted.lookup(KEY, [7; 32]), Ok(Some(&41)));
}

#[test]
fn retention_is_fifo_and_invalid_snapshots_do_not_replace_live_entries() {
    let key = |n: usize| format!("transaction-{n:08}");
    let mut store = CommandReceipts::default();
    for i in 0..RECEIPT_LIMIT {
        assert!(store.record_success(&key(i), [3; 32], i).unwrap());
    }
    assert!(store.lookup(&key(0), [3; 32]).unwrap().is_some());
    assert!(!store.record_success(&key(0), [3; 32], 42).unwrap());
    assert!(
        store
            .record_success(&key(RECEIPT_LIMIT), [3; 32], RECEIPT_LIMIT)
            .unwrap()
    );
    assert_eq!(store.len(), RECEIPT_LIMIT);
    assert_eq!(store.lookup(&key(0), [3; 32]), Ok(None));
    let good = store.snapshot();
    assert_eq!(good[0].key, key(1));
    let mut restored = CommandReceipts::default();
    restored.restore(good.clone()).unwrap();
    assert_eq!(restored.snapshot(), good);
    assert_eq!(
        restored.restore(vec![good[0].clone(), good[0].clone()]),
        Err(ReceiptError::InvalidSnapshot)
    );
    assert_eq!(
        restored.restore(vec![Receipt {
            key: "invalid".into(),
            digest: [0; 32],
            response: 3
        }]),
        Err(ReceiptError::InvalidSnapshot)
    );
    let mut excess = good.clone();
    excess.push(good[0].clone());
    assert_eq!(restored.restore(excess), Err(ReceiptError::InvalidSnapshot));
    assert_eq!(restored.snapshot(), good);
}
