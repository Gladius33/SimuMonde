#![cfg(feature = "navigation")]

use simumonde_agents::ROUTE_CAP;
use simumonde_agents::detour::{DetourContext, DetourError, Refusal};
use simumonde_agents::movement::{MovementInput, MovementPlan};
use simumonde_agents::road::RoadNetwork;

fn plan(goal_x: f32, road: &RoadNetwork) -> MovementPlan {
    MovementPlan::new(
        MovementInput {
            position: [1100.0, 740.0],
            goal: [goal_x, 740.0],
            route_count: 0,
            route_cursor: 0,
            nodes: [0; ROUTE_CAP],
            elapsed: 4.0,
            physical: true,
            population: 1,
            agent_id: 1,
            previous_final_leg: true,
        },
        road,
    )
    .unwrap()
}

fn context() -> DetourContext {
    DetourContext {
        slot: 0,
        tick: 0,
        lod_stride: 1,
        physical: true,
        was_moving: true,
        network_closed: false,
        refusal: Refusal::Collision,
    }
}

#[test]
fn historical_detour_trace() {
    let mut count = 0;
    for line in include_str!("../../../fixtures/detour-v0.4.126.tsv")
        .lines()
        .skip(1)
    {
        let f: Vec<_> = line.split('\t').collect();
        let n = |i: usize| f[i].parse::<u64>().unwrap();
        let mut road = RoadNetwork::default();
        if n(3) != 0 {
            road.set_closed(0, 1, true).unwrap();
        }
        let p = plan(n(4) as f32, &road);
        let mut c = context();
        c.tick = n(1);
        c.was_moving = n(2) != 0;
        c.network_closed = n(3) != 0;
        c.refusal = if n(6) == 0 {
            Refusal::Collision
        } else {
            Refusal::Budget
        };
        let mut calls = 1;
        let out = p
            .detour(c, |a| {
                calls += 1;
                (calls == n(5)).then(|| a.point.map(|v| v as f32))
            })
            .unwrap();
        let expected = [f[7].parse::<f32>().unwrap(), f[8].parse::<f32>().unwrap()];
        assert_eq!(out.endpoint.unwrap_or([1100.0, 740.0]), expected);
        assert_eq!(out.endpoint.is_some(), n(9) != 0);
        assert_eq!(out.endpoint.is_some(), n(10) != 0);
        assert_eq!(out.steep, n(11) != 0);
        assert_eq!(out.deferred, n(12) != 0);
        assert_eq!(calls, n(13));
        count += 1;
    }
    assert_eq!(count, 9);
}

#[test]
fn detours_are_bounded_by_refusal_and_lod() {
    let p = plan(1200.0, &RoadNetwork::default());
    let mut c = context();
    for (refusal, physical, expected) in [
        (Refusal::Collision, true, 4),
        (Refusal::Capacity, true, 2),
        (Refusal::Budget, true, 2),
        (Refusal::Collision, false, 2),
    ] {
        c.refusal = refusal;
        c.physical = physical;
        let mut calls = 0;
        let out = p
            .detour(c, |_| {
                calls += 1;
                None
            })
            .unwrap();
        assert_eq!(calls, expected);
        assert!(out.endpoint.is_none());
    }
    c.lod_stride = 0;
    assert_eq!(p.detour(c, |_| None), Err(DetourError::Stride));
}
