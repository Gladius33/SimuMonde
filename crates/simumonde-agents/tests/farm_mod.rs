#![cfg(feature = "economy")]

use simumonde_agents::farm_mod::{
    FarmModError, FarmModState, FieldValue as V, ManifestField, normalize,
};
use simumonde_agents::work::FarmProduction;

fn manifest<'a>(version: &'a str, economy: &'a [ManifestField<'a>]) -> [ManifestField<'a>; 5] {
    [
        ("api", V::Number(1.0)),
        ("id", V::Text("sample.farm")),
        ("version", V::Text(version)),
        ("name", V::Text("Beekeeping")),
        ("economy", V::Fields(economy)),
    ]
}

#[test]
fn actual_manifest_normalization_rejects_unknown_executable_and_malformed_fields() {
    let economy = [("farm_yield_multiplier", V::Number(1.5))];
    let valid = manifest("1.0.0", &economy);
    let mut extra = valid.to_vec();
    extra.push(("script", V::Text("unsupported")));
    assert_eq!(normalize(&extra), Err(FarmModError::UnknownField));
    extra[5] = ("name", V::Text("duplicate"));
    assert_eq!(normalize(&extra), Err(FarmModError::DuplicateField));
    assert_eq!(
        normalize(&manifest("01.0.0", &economy)),
        Err(FarmModError::Identity)
    );
    let extra_economy = [economy[0], ("extra", V::Number(1.0))];
    assert_eq!(
        normalize(&manifest("1.0.0", &extra_economy)),
        Err(FarmModError::UnknownField)
    );
    let mut missing_id = valid.to_vec();
    missing_id.remove(1);
    assert_eq!(normalize(&missing_id), Err(FarmModError::Identity));
    for multiplier in [0.49, 2.01, f64::NAN, f64::INFINITY] {
        assert_eq!(
            normalize(&manifest(
                "1.0.0",
                &[("farm_yield_multiplier", V::Number(multiplier))]
            )),
            Err(FarmModError::Yield),
        );
    }

    let legacy = [valid[0], ("name", V::Text("old")), valid[4]];
    let legacy = normalize(&legacy).unwrap();
    assert_eq!(
        (
            legacy.id.as_str(),
            legacy.version.as_str(),
            legacy.description.as_str()
        ),
        ("legacy.inline", "0.0.0", "")
    );
}

#[test]
fn exact_reactivation_is_idempotent_conflict_is_atomic_and_snapshot_is_defensive() {
    let mut state = FarmModState::default();
    let economy = [("farm_yield_multiplier", V::Number(1.5))];
    let mut original = manifest("1.0.0", &economy).to_vec();
    assert_eq!(state.activate(&original), Ok(true));
    let saved = state.active().unwrap();
    original.reverse();
    assert_eq!(state.activate(&original), Ok(false));
    assert_eq!(
        state.activate(&manifest("2.0.0", &economy)),
        Err(FarmModError::ActiveConflict)
    );
    let mut copy = state.active().unwrap();
    copy.yield_multiplier = 2.0;
    assert_eq!(state.active(), Some(saved));
}

#[test]
fn actual_farm_production_after_activation_matches_reference_observations() {
    let fixture = include_str!("../../../fixtures/mod-farm-yield-v0.4.126.tsv");
    let mut matches = 0;
    for line in fixture.lines().skip(1) {
        let row: Vec<_> = line.split('\t').collect();
        let population = row[0].parse().unwrap();
        let multiplier: f64 = row[1].parse().unwrap();
        let expected = row[3].parse().unwrap();
        let mut state = FarmModState::default();
        if multiplier != 1.0 {
            let economy = [("farm_yield_multiplier", V::Number(multiplier))];
            state.activate(&manifest("1.0.0", &economy)).unwrap();
        }
        let mut farm = FarmProduction {
            stock: 5,
            produced: 20,
        };
        assert_eq!(
            state.produce_period(&mut farm, population, row[2] == "1"),
            Ok(expected)
        );
        assert_eq!((farm.stock, farm.produced), (5 + expected, 20 + expected));
        matches += 1;
    }
    assert_eq!(matches, 7);
}
