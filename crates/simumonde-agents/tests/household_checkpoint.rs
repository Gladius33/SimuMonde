#![cfg(feature = "social")]

use simumonde_agents::LegacyPopulation;
use simumonde_agents::household::HouseholdRestoreError;

#[test]
fn historical_relation_column_roundtrip_defaults_and_rejection_match_observations() {
    let source = include_str!("../../../fixtures/household-restore-v0.4.126.tsv");
    let mut cases = 0;
    for line in source.lines().skip(1) {
        let row: Vec<_> = line.split('\t').collect();
        let size = row[1].parse().unwrap();
        let mut world = LegacyPopulation::new(size, 1).unwrap();
        // Non-default live state makes malformed rollback and explicit
        // old-save migration observable.
        world.adjust_household_bond(1, -22);
        let before = world.household_checkpoint();
        let values = (row[2] != "-").then(|| {
            row[2]
                .split(',')
                .map(|value| value.parse::<f64>().unwrap())
                .collect::<Vec<_>>()
        });
        let result = world.restore_historical_household_bonds(values.as_deref());
        if row[3] == "reject" {
            assert!(result.is_err(), "{}", row[0]);
            assert_eq!(world.household_checkpoint(), before, "{}", row[0]);
        } else {
            result.unwrap();
            let expected: Vec<u8> = row[3]
                .split(',')
                .map(|value| value.parse().unwrap())
                .collect();
            assert_eq!(world.household_trust(), expected, "{}", row[0]);
            let state = world.household_checkpoint();
            let mut receiver = LegacyPopulation::new(size, 2).unwrap();
            receiver.restore_household_checkpoint(&state).unwrap();
            assert_eq!(receiver.household_checkpoint(), state, "{}", row[0]);
            for (slot, &expected) in row[4..7].iter().enumerate() {
                assert_eq!(
                    receiver.household_bond(slot),
                    (expected != "-").then(|| expected.parse::<u8>().unwrap()),
                    "{} slot {slot}",
                    row[0],
                );
            }
        }
        cases += 1;
    }
    assert_eq!(cases, 8);
}

#[test]
fn wrong_size_or_malformed_native_bytes_never_replace_live_bonds() {
    let mut world = LegacyPopulation::new(4, 1).unwrap();
    world.adjust_household_bond(0, -40);
    let bytes = world.household_checkpoint();
    assert_eq!(bytes, b"SMHOLD01\x04\x00\x00\x00\x14\x3c");
    let mut target = LegacyPopulation::new(3, 2).unwrap();
    let before = target.household_checkpoint();
    assert_eq!(
        target.restore_household_checkpoint(&bytes),
        Err(HouseholdRestoreError::Population)
    );
    assert_eq!(target.household_checkpoint(), before);

    let mut bad = bytes.clone();
    bad[13] = 101;
    assert_eq!(
        world.restore_household_checkpoint(&bad),
        Err(HouseholdRestoreError::Bond)
    );
    assert_eq!(
        world.restore_household_checkpoint(&bytes[..13]),
        Err(HouseholdRestoreError::Format)
    );
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(
        world.restore_household_checkpoint(&trailing),
        Err(HouseholdRestoreError::Format)
    );
    assert_eq!(world.household_checkpoint(), bytes);
}
