use simumonde_legacy_needs::{LegacyNeeds, LegacyNeedsError, MAX_ELAPSED_SECONDS};

#[test]
fn standalone_checkpoint_continues_the_archived_l0_trace_bit_for_bit() {
    // Measured archive World(1, 731): clock 28800, hunger 4, energy 74.
    let mut live = LegacyNeeds::new(28_800.0, 4, 74).unwrap();
    let mut restarted = None;
    let trace = include_str!("../../../fixtures/needs-v0.4.126.tsv");
    for (index, row) in trace.lines().enumerate() {
        let v: Vec<_> = row.split('\t').collect();
        let now = v[0].parse().unwrap();
        let resting = (v[1], v[2]) == ("3", "1");
        let delta = live.step(now, resting).unwrap();
        let saved = live.checkpoint();
        assert_eq!(saved.last_update, now);
        assert_eq!(delta.elapsed, v[3].parse::<f64>().unwrap());
        assert_eq!(saved.meters.hunger, v[4].parse::<u8>().unwrap());
        assert_eq!(saved.meters.energy, v[5].parse::<u8>().unwrap());
        assert_eq!(
            saved.meters.hunger_remainder.to_bits(),
            v[7].parse::<u32>().unwrap()
        );
        assert_eq!(
            saved.meters.energy_remainder.to_bits(),
            v[8].parse::<u32>().unwrap()
        );
        assert_eq!(delta.delta.hunger, v[10].parse::<i32>().unwrap());
        assert_eq!(delta.delta.energy, v[11].parse::<i32>().unwrap());
        if let Some(ref mut other) = restarted {
            assert_eq!(LegacyNeeds::step(other, now, resting), Ok(delta));
            assert_eq!(LegacyNeeds::checkpoint(other), saved);
        }
        if index == 4 {
            assert_ne!(saved.meters.hunger_remainder, 0.0);
            assert_ne!(saved.meters.energy_remainder, 0.0);
            restarted = Some(LegacyNeeds::from_checkpoint(saved).unwrap());
        }
    }
    assert_eq!(trace.lines().count(), 13);
}

#[test]
fn invalid_clock_or_checkpoint_do_not_advance_the_gameplay_values() {
    let mut needs = LegacyNeeds::new(100.0, 45, 70).unwrap();
    let before = needs.checkpoint();
    for time in [f64::NAN, f64::INFINITY, 99.0] {
        assert_eq!(needs.step(time, true), Err(LegacyNeedsError::Time));
        assert_eq!(needs.checkpoint(), before);
    }
    let mut bad = before;
    bad.meters.hunger_remainder = f32::NAN;
    assert_eq!(
        LegacyNeeds::from_checkpoint(bad),
        Err(LegacyNeedsError::Meters)
    );
    assert_eq!(
        LegacyNeeds::new(0.0, 101, 80),
        Err(LegacyNeedsError::Meters)
    );
    assert_eq!(
        needs.step(100_000.0, false).unwrap().elapsed,
        MAX_ELAPSED_SECONDS
    );
    assert_eq!(needs.checkpoint().last_update, 100_000.0);
}
