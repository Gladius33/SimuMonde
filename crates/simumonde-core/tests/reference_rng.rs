use simumonde_core::rng::LegacyRng;

#[test]
fn legacy_vectors() {
    for line in include_str!("../../../fixtures/rng-v0.4.126.tsv").lines() {
        let mut values = line.split('\t').map(|s| s.parse::<u32>().unwrap());
        let seed = values.next().unwrap();
        let mut rng = LegacyRng::new(seed);
        let mut fractions = rng;
        for expected in values {
            assert_eq!(rng.next_u32(), expected);
            assert_eq!(rng.state(), expected);
            assert_eq!(fractions.next_f64(), f64::from(expected) / 4_294_967_296.0);
            assert_eq!(fractions.state(), expected);
        }
    }
}

#[test]
fn exact_state_roundtrip() {
    let mut original = LegacyRng::new(731);
    for _ in 0..123 {
        original.next_u32();
    }
    let mut restored = LegacyRng::from_state(original.state());
    for _ in 0..1024 {
        assert_eq!(original.next_u32(), restored.next_u32());
    }
    assert_eq!(original, restored);
}

#[test]
fn zero_seed_and_zero_state_are_distinct() {
    assert_eq!(LegacyRng::new(0), LegacyRng::new(1));
    let mut restored = LegacyRng::from_state(0);
    assert_eq!(restored.next_u32(), 0);
    assert_eq!(restored.next_f64(), 0.0);
}
