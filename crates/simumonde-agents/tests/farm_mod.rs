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

#[test]
fn disk_recovery_preserves_active_identity_and_continues_actual_farm_output() {
    let scratch = scratch();
    let path = scratch.0.join("farm.sm");
    let mut source = FarmModState::default();
    let economy = [("farm_yield_multiplier", V::Number(1.5))];
    let mut farm = FarmProduction {
        stock: 7,
        produced: 11,
    };
    source.save_farm_continuation(&farm, &path).unwrap();
    let unmodified = std::fs::read(&path).unwrap();
    source.activate(&manifest("1.0.0", &economy)).unwrap();
    assert_eq!(source.produce_period(&mut farm, 280, true), Ok(3));
    source.save_farm_continuation(&farm, &path).unwrap();
    assert_ne!(std::fs::read(&path).unwrap(), unmodified);
    assert_eq!(std::fs::read_dir(&scratch.0).unwrap().count(), 1);
    let framed = simumonde_core::command_checkpoint::load(&path).unwrap();
    assert_eq!(&framed.state[..8], b"SMFARM01");

    let mut recovered = FarmModState::default();
    let mut receiver = FarmProduction {
        stock: 0,
        produced: 0,
    };
    recovered
        .recover_farm_continuation(&mut receiver, &path)
        .unwrap();
    assert_eq!(recovered.active(), source.active());
    assert_eq!(receiver, farm);
    for (count, open) in [(280, true), (10, true), (280, false), (500, true)] {
        assert_eq!(
            recovered.produce_period(&mut receiver, count, open),
            source.produce_period(&mut farm, count, open)
        );
        assert_eq!(receiver, farm);
    }
    assert_eq!(recovered.activate(&manifest("1.0.0", &economy)), Ok(false));
}

#[test]
fn invalid_effect_identity_swap_or_invalid_save_cannot_replace_live_farm() {
    use simumonde_agents::farm_mod::FarmModFileError;
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
    let scratch = scratch();
    let path = scratch.0.join("farm.sm");
    let economy = [("farm_yield_multiplier", V::Number(1.5))];
    let mut writer = FarmModState::default();
    writer.activate(&manifest("1.0.0", &economy)).unwrap();
    let written_farm = FarmProduction {
        stock: 7,
        produced: 11,
    };
    writer.save_farm_continuation(&written_farm, &path).unwrap();
    let good = std::fs::read(&path).unwrap();
    let frame = command_checkpoint::load(&path).unwrap();

    let mut live = FarmModState::default();
    live.activate(&manifest("2.0.0", &economy)).unwrap();
    let mut farm = FarmProduction {
        stock: 8,
        produced: 25,
    };
    let before = (live.active(), farm);
    assert!(matches!(
        live.recover_farm_continuation(&mut farm, &path),
        Err(FarmModFileError::ActiveConflict)
    ));
    assert_eq!((live.active(), farm), before);

    let invalid_farm = FarmProduction {
        stock: u64::MAX,
        produced: 0,
    };
    assert!(matches!(
        writer.save_farm_continuation(&invalid_farm, &path),
        Err(FarmModFileError::Production(_))
    ));
    assert_eq!(std::fs::read(&path).unwrap(), good);

    let mut wrong_effect = frame.state.clone();
    wrong_effect[24..32].copy_from_slice(&2.0_f64.to_le_bytes());
    command_checkpoint::save(&path, &wrong_effect, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        live.recover_farm_continuation(&mut farm, &path),
        Err(FarmModFileError::Effect)
    ));
    assert_eq!((live.active(), farm), before);

    let mut truncated = frame.state;
    truncated.pop();
    command_checkpoint::save(&path, &truncated, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        live.recover_farm_continuation(&mut farm, &path),
        Err(FarmModFileError::Format)
    ));
    assert_eq!((live.active(), farm), before);
}

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch() -> Scratch {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("simumonde-farm-mod-{}-{id}", std::process::id()));
        match std::fs::create_dir(&path) {
            Ok(()) => return Scratch(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => panic!("cannot create farm test directory: {error}"),
        }
    }
}
