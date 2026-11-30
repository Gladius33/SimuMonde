use simumonde_core::lod::Lod;

#[test]
fn legacy_world_schedule() {
    let offsets = [0.0, 259.0, 260.0, 799.0, 800.0];
    let levels: Vec<_> = offsets
        .into_iter()
        .map(|x| Lod::from_distance_squared(x * x).unwrap())
        .collect();
    for row in include_str!("../../../fixtures/lod-v0.4.126.tsv").lines() {
        let v: Vec<&str> = row.split('\t').collect();
        let tick = v[0].parse::<u64>().unwrap();
        for (i, lod) in [Lod::Near, Lod::Medium, Lod::Distant]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                levels.iter().filter(|&&level| level == lod).count(),
                v[i + 1].parse::<usize>().unwrap()
            );
        }
        let due: Vec<_> = levels
            .iter()
            .enumerate()
            .filter(|&(slot, lod)| lod.is_due(tick, slot as u64))
            .map(|(slot, _)| slot as u64)
            .collect();
        let expected: Vec<u64> = v[4].split(',').map(|s| s.parse().unwrap()).collect();
        assert_eq!(due, expected);
    }
}

#[test]
fn cadence_and_invalid_inputs() {
    assert_eq!(Lod::from_distance_squared(-1.0), None);
    assert_eq!(Lod::from_distance_squared(f64::NAN), None);
    assert_eq!(Lod::from_distance_squared(f64::INFINITY), None);
    for slot in 0..100 {
        for (lod, count) in [(Lod::Near, 50), (Lod::Medium, 10), (Lod::Distant, 1)] {
            assert_eq!((1..=50).filter(|&t| lod.is_due(t, slot)).count(), count);
        }
    }
}
