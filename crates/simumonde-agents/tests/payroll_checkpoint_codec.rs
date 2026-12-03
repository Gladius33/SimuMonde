#![cfg(feature = "economy")]

use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
    payroll_checkpoint::PayrollCheckpoint,
};

fn state() -> PayrollCheckpoint {
    let account = |firm| PayrollSettlement {
        firm,
        account: ArrearsAccount {
            cash: 10,
            wages_paid: 2,
            ledger_seq: 5,
            cursor: 0,
        },
        liquidating: false,
    };
    let mut claims = ClaimIndex::new(1).unwrap();
    claims.set(Firm::Market, 0, 4).unwrap();
    claims.set(Firm::Farm, 0, 7).unwrap();
    PayrollCheckpoint::capture(
        &claims,
        &[account(Firm::Market), account(Firm::Farm)],
        &[u16::MAX - 5],
    )
    .unwrap()
}

#[test]
fn v1_roundtrips_and_restored_settlement_preserves_debtor_order() {
    let snapshot = state();
    let mut serialized = snapshot.encode_v1().unwrap();
    assert_eq!(&serialized[..17], b"SMPAYR01\x02\x02\0\0\0\x01\0\0\0");
    assert_eq!(&serialized[17..19], &[4, 0]);
    assert_eq!(&serialized[47..49], &[1, 0]);
    assert_eq!(
        &serialized[serialized.len() - 2..],
        &(u16::MAX - 5).to_le_bytes()
    );
    let decoded = PayrollCheckpoint::decode_v1(&serialized).unwrap();
    assert_eq!(decoded, snapshot);
    assert_eq!(decoded.encode_v1().unwrap(), serialized);

    let mut claims = ClaimIndex::new(1).unwrap();
    let mut accounts = [decoded.accounts[1], decoded.accounts[0]];
    let mut wallets = [0];
    decoded
        .restore(&mut claims, &mut accounts, &mut wallets)
        .unwrap();
    assert_eq!(
        claims.settle_batch(&mut accounts, &mut wallets).unwrap(),
        [4, 1]
    );
    assert_eq!(wallets, [u16::MAX]);
    assert_eq!(claims.total(Firm::Farm), 6);
    assert_eq!(claims.total(Firm::Market), 0);
    serialized[7] = b'9';
    assert!(PayrollCheckpoint::decode_v1(&serialized).is_err());
}

#[test]
fn length_and_row_corruption_cannot_publish_into_existing_payroll() {
    let snapshot = state();
    let serialized = snapshot.encode_v1().unwrap();
    for length in 0..serialized.len() {
        assert!(PayrollCheckpoint::decode_v1(&serialized[..length]).is_err());
    }
    for (offset, replacement) in [
        (8, 5),
        (9, 255),
        (13, 0),
        (17, 7),
        (18, 2),
        (43, 1),
        (77, 2),
        (78, 1),
        (90, 1),
        (102, 255),
    ] {
        let mut candidate = serialized.clone();
        candidate[offset] = replacement;
        assert!(
            PayrollCheckpoint::decode_v1(&candidate).is_err(),
            "offset {offset}"
        );
    }
    let mut trailing = serialized.clone();
    trailing.push(0);
    assert!(PayrollCheckpoint::decode_v1(&trailing).is_err());
    let mut malformed_typed = snapshot.clone();
    malformed_typed.claims[1] = malformed_typed.claims[0];
    assert!(malformed_typed.encode_v1().is_err());

    let decoded = PayrollCheckpoint::decode_v1(&serialized).unwrap();
    let mut claims = ClaimIndex::new(1).unwrap();
    claims.set(Firm::Farm, 0, 8).unwrap();
    let mut accounts = [snapshot.accounts[1]];
    let mut wallets = [0];
    let before = PayrollCheckpoint::capture(&claims, &accounts, &wallets).unwrap();
    assert!(
        decoded
            .restore(&mut claims, &mut accounts, &mut wallets)
            .is_err()
    );
    assert_eq!(
        PayrollCheckpoint::capture(&claims, &accounts, &wallets).unwrap(),
        before
    );
}
