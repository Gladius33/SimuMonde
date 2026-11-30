#![cfg(any(feature = "physiology", feature = "social"))]

use simumonde_agents::needs::ActivityContext;
use simumonde_agents::world::{AgentFrame, NeedsWorld, StepError};
use simumonde_core::lod::Lod;

const IDLE: ActivityContext = ActivityContext {
    resting_at_destination: false,
    socialising_at_destination: false,
};

#[test]
fn distant_population_is_phased_and_catches_up() {
    let count = 100_000;
    let mut world = NeedsWorld::new(count, 731).unwrap();
    let frames = vec![
        AgentFrame {
            lod: Lod::Distant,
            activity: IDLE,
        };
        count
    ];
    for tick in 1..=50 {
        let s = world.step(0.5, 8.0, &frames).unwrap();
        assert_eq!(s.tick, tick);
        assert_eq!(s.distant, count);
        assert_eq!(s.simulated, 2000);
    }
    for (slot, &last) in world.population().last_update().iter().enumerate() {
        let phase = if slot % 50 == 0 { 50 } else { slot % 50 };
        assert_eq!(last, 28_800.0 + phase as f64 * 48.0);
    }
    assert_eq!(world.time(), 31_200.0);
}

#[test]
fn invalid_inputs_are_atomic_and_pause_does_not_advance() {
    let mut world = NeedsWorld::new(1, 1).unwrap();
    let frames = [AgentFrame {
        lod: Lod::Near,
        activity: IDLE,
    }];
    assert_eq!(world.step(0.1, 1.0, &[]), Err(StepError::InvalidFrameCount));
    assert_eq!(
        world.step(f64::NAN, 1.0, &frames),
        Err(StepError::InvalidTime)
    );
    assert_eq!(world.step(0.1, 9.0, &frames), Err(StepError::InvalidSpeed));
    assert_eq!(world.tick(), 0);
    assert_eq!(world.population().last_update(), &[28_800.0]);
    world.set_paused(true);
    assert_eq!(world.step(0.5, 8.0, &frames).unwrap().simulated, 0);
    assert_eq!(world.time(), 28_800.0);
    world.set_paused(false);
    assert_eq!(world.step(-1.0, 8.0, &frames).unwrap().tick, 1);
    assert_eq!(world.time(), 28_800.0);
    assert_eq!(world.step(1.0, 8.0, &frames).unwrap().elapsed, 48.0);
    assert_eq!(world.population().last_update(), &[28_848.0]);
}

#[cfg(all(feature = "physiology", feature = "social", feature = "navigation"))]
#[test]
fn reference_world_trace() {
    let mut world = NeedsWorld::new(6, 731).unwrap();
    let contexts: Vec<_> = (0..6)
        .map(|i| ActivityContext {
            resting_at_destination: i % 3 == 0,
            socialising_at_destination: i % 3 == 1,
        })
        .collect();
    let rows: Vec<Vec<u64>> = include_str!("../../../fixtures/world-needs-v0.4.126.tsv")
        .lines()
        .map(|line| line.split('\t').map(|s| s.parse().unwrap()).collect())
        .collect();
    let mut checkpoint = 0;
    for i in 1..=60 {
        world.set_paused(i == 7);
        let observer = if i <= 30 {
            [1100.0, 740.0]
        } else {
            [0.0, 0.0]
        };
        let real = match i {
            3 => 0.75,
            4 => -0.5,
            5 => 0.125,
            _ => 0.5,
        };
        let s = world.step_observed(real, 8.0, observer, &contexts).unwrap();
        if checkpoint >= rows.len() || rows[checkpoint][0] != i {
            continue;
        }
        let p = world.population();
        let mut hash = 2_166_136_261_u32;
        for slot in 0..p.count() {
            for n in [
                u32::from(p.hunger()[slot]),
                u32::from(p.energy()[slot]),
                u32::from(p.social()[slot]),
                p.hunger_acc()[slot].to_bits(),
                p.energy_acc()[slot].to_bits(),
                p.social_acc()[slot].to_bits(),
                p.last_update()[slot] as u32,
            ] {
                hash = (hash ^ n).wrapping_mul(16_777_619);
            }
        }
        let actual = [
            i,
            s.tick,
            s.time as u64,
            s.near as u64,
            s.medium as u64,
            s.distant as u64,
            s.simulated as u64,
            u64::from(hash),
        ];
        assert_eq!(actual.as_slice(), rows[checkpoint].as_slice(), "call {i}");
        checkpoint += 1;
    }
    assert_eq!(checkpoint, rows.len());
}
