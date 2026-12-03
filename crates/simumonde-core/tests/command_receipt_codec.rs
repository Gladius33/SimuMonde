use simumonde_core::command_receipts::{
    CommandReceipts, RECEIPT_RESPONSE_LIMIT, RECEIPT_SNAPSHOT_LIMIT, ReceiptError,
    ReceiptSnapshotError,
};

const FIRST: &str = "first-command-01";
const SECOND: &str = "other-command-02";

fn receipts() -> CommandReceipts<Vec<u8>> {
    let mut store = CommandReceipts::default();
    store.record_success(FIRST, [3; 32], vec![0, 255]).unwrap();
    store.record_success(SECOND, [4; 32], vec![]).unwrap();
    store
}

#[test]
fn v1_representation_round_trips_fifo_and_original_responses() {
    let store = receipts();
    let mut expected = b"SMRCPT01\x02\x00".to_vec();
    expected.push(16);
    expected.extend_from_slice(FIRST.as_bytes());
    expected.extend_from_slice(&[3; 32]);
    expected.extend_from_slice(&[2, 0, 0, 0, 0, 255, 16]);
    expected.extend_from_slice(SECOND.as_bytes());
    expected.extend_from_slice(&[4; 32]);
    expected.extend_from_slice(&[0; 4]);
    assert_eq!(store.encode_v1().unwrap(), expected);

    let mut restored = CommandReceipts::default();
    restored.restore_v1(&expected).unwrap();
    assert_eq!(restored.snapshot(), store.snapshot());
    assert_eq!(restored.lookup(FIRST, [3; 32]), Ok(Some(&vec![0, 255])));
    assert_eq!(
        restored.lookup(FIRST, [2; 32]),
        Err(ReceiptError::ConflictingPayload)
    );
}

#[test]
fn rejects_truncation_duplicate_keys_trailing_data_and_unknown_version_atomically() {
    let store = receipts();
    let encoded = store.encode_v1().unwrap();
    let mut target = CommandReceipts::default();
    target
        .record_success("existing-command", [7; 32], vec![8])
        .unwrap();
    let before = target.snapshot();
    for length in 0..encoded.len() {
        assert!(target.restore_v1(&encoded[..length]).is_err());
        assert_eq!(target.snapshot(), before);
    }

    let pos = encoded.len() - (SECOND.len() + 32 + 4);
    let mut duplicate = encoded.clone();
    duplicate[pos..pos + SECOND.len()].copy_from_slice(FIRST.as_bytes());
    let mut invalid_key = encoded.clone();
    invalid_key[pos] = b' ';
    let mut trailing = encoded.clone();
    trailing.push(0);
    for malformed in [duplicate, invalid_key, trailing] {
        assert_eq!(
            target.restore_v1(&malformed),
            Err(ReceiptSnapshotError::Malformed)
        );
        assert_eq!(target.snapshot(), before);
    }
    let mut unknown = encoded;
    unknown[7] = b'2';
    assert_eq!(
        target.restore_v1(&unknown),
        Err(ReceiptSnapshotError::UnsupportedFormat)
    );
    assert_eq!(target.snapshot(), before);
}

#[test]
fn caps_encoded_and_decoded_sizes() {
    let mut store = CommandReceipts::default();
    store
        .record_success(FIRST, [0; 32], vec![0; RECEIPT_RESPONSE_LIMIT])
        .unwrap();
    let valid = store.encode_v1().unwrap();
    assert_eq!(store.restore_v1(&valid), Ok(()));
    let before = store.snapshot();

    let mut oversized_response = valid.clone();
    let start = 10 + 1 + FIRST.len() + 32;
    oversized_response[start..start + 4]
        .copy_from_slice(&((RECEIPT_RESPONSE_LIMIT + 1) as u32).to_le_bytes());
    let mut oversized_count = valid;
    oversized_count[8..10].copy_from_slice(&1025u16.to_le_bytes());
    for bytes in [
        oversized_response,
        oversized_count,
        vec![0; RECEIPT_SNAPSHOT_LIMIT + 1],
    ] {
        assert_eq!(
            store.restore_v1(&bytes),
            Err(ReceiptSnapshotError::TooLarge)
        );
        assert_eq!(store.snapshot(), before);
    }

    for i in 0..64 {
        store
            .record_success(
                &format!("command-{i:08}"),
                [1; 32],
                vec![0; RECEIPT_RESPONSE_LIMIT],
            )
            .unwrap();
    }
    assert_eq!(store.encode_v1(), Err(ReceiptSnapshotError::TooLarge));

    let mut oversized = CommandReceipts::default();
    oversized
        .record_success(FIRST, [0; 32], vec![0; RECEIPT_RESPONSE_LIMIT + 1])
        .unwrap();
    assert_eq!(oversized.encode_v1(), Err(ReceiptSnapshotError::TooLarge));
}
