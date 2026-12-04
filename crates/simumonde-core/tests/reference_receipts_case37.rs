//! Neutral projection of archive case 37: FIFO retention and restore checks.
//! Fixture digests are distinct test identifiers, not historical JSON hashes.

use simumonde_core::command_receipts::{
    CommandDigest, CommandReceipts, RECEIPT_LIMIT, ReceiptSnapshotError,
};
use std::fmt::Write as _;

fn key(index: u64) -> String {
    format!("transaction-{index:08}")
}

fn digest(index: u64) -> CommandDigest {
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(&index.to_le_bytes());
    digest
}

#[test]
fn archive_case_37_retention_projection() {
    let limit = u64::try_from(RECEIPT_LIMIT).unwrap();
    let mut live = CommandReceipts::<Vec<u8>>::default();
    for index in 0..=limit {
        assert!(
            live.record_success(&key(index), digest(index), index.to_le_bytes().to_vec())
                .unwrap()
        );
    }

    assert_eq!(RECEIPT_LIMIT, 1024);
    assert_eq!(live.len(), RECEIPT_LIMIT);
    let oldest_replays = live.lookup(&key(0), digest(0)).unwrap().is_some();
    assert!(!oldest_replays);
    let initial = live.snapshot();
    let encoded = live.encode_v1().unwrap();
    let mut restored = CommandReceipts::default();
    restored.restore_v1(&encoded).unwrap();
    let retained = restored.snapshot();
    let roundtrip_equal = retained == initial;
    assert!(roundtrip_equal);
    assert_eq!(restored.encode_v1().unwrap(), encoded);

    // Every V1 row here has the same width. Replace the last key only,
    // creating a duplicate at the end of an otherwise valid record.
    let mut duplicate = encoded.clone();
    let key_len = retained[0].key.len();
    let row_len = 1 + key_len + 32 + 4 + 8;
    let key_offset = 8 + 2 + (RECEIPT_LIMIT - 1) * row_len + 1;
    assert_eq!(
        &duplicate[key_offset..key_offset + key_len],
        key(limit).as_bytes()
    );
    duplicate[key_offset..key_offset + key_len].copy_from_slice(retained[0].key.as_bytes());
    let duplicate_rejected =
        restored.restore_v1(&duplicate) == Err(ReceiptSnapshotError::Malformed);
    assert!(duplicate_rejected);
    assert_eq!(restored.snapshot(), retained);
    assert_eq!(restored.encode_v1().unwrap(), encoded);

    let mut proof = String::new();
    writeln!(
        proof,
        "reference-case37-start\nschema=simumonde-receipt-case37-v1\nlimit\t{RECEIPT_LIMIT}\nretained\t{}\noldest-replays\t{oldest_replays}\nroundtrip-equal\t{roundtrip_equal}\nduplicate-rejected\t{duplicate_rejected}",
        retained.len()
    )
    .unwrap();
    for (index, row) in (1..=limit).zip(&retained) {
        let response = u64::from_le_bytes(row.response.as_slice().try_into().unwrap());
        assert_eq!(row.key, key(index));
        assert_eq!(response, index);
        assert_eq!(row.digest, digest(index));
        writeln!(proof, "row\t{}\t{response}", row.key).unwrap();
    }
    writeln!(proof, "reference-case37-end").unwrap();
    print!("{proof}");
}
