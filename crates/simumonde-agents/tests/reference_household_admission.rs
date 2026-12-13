#![cfg(all(
    feature = "navigation",
    feature = "behavior",
    feature = "social",
    not(feature = "physiology"),
    not(feature = "economy")
))]

use simumonde_agents::{
    admission::Request,
    decision::Place,
    mobility::{IndependentRestMeter, REST_ENERGY_VERSION, geography::HistoricalLayout},
};

#[test]
fn archived_renewed_home_wait_and_social_clock_share_one_owner() {
    let layout = HistoricalLayout::Base;
    let homes = layout.admission_index("homes").unwrap();
    let mut world = layout.create_world(2, 1).unwrap();
    let mut initial = world.household_visit_checkpoint();
    initial.version = REST_ENERGY_VERSION;
    initial.captured_tick = 2;
    initial.captured_time = 82_896.0;
    initial.decision_rng = 3_130_972_203;
    initial.household_bonds[0] = 60;
    initial.navigation.tick = initial.captured_tick;
    initial.navigation.time = initial.captured_time;
    initial.navigation.observer = [1650.0, 280.0];
    initial.navigation.infrastructure.1.capacity_overrides = vec![(homes, 1)];
    initial.navigation.infrastructure.1.queues = vec![(
        homes,
        vec![Request {
            id: 0,
            first: 82_848.0,
            last: 82_896.0,
        }],
    )];
    initial.rest_energy = Some(vec![
        IndependentRestMeter {
            energy: 90,
            remainder: f32::from_bits(0x3f6e_eeef),
        },
        IndependentRestMeter {
            energy: 90,
            remainder: f32::from_bits(0x3f08_8889),
        },
    ]);
    for (i, row) in initial.navigation.agents.iter_mut().enumerate() {
        row.position = [[1648.0, 291.0], [1653.0, 299.0]][i];
        row.goal = [[1655.0, 291.0], [1644.0, 299.0]][i];
        row.last_update = initial.captured_time;
        row.moving = i == 1;
    }
    for (i, row) in initial.visits.iter_mut().enumerate() {
        row.home = initial.navigation.agents[i].goal;
        row.next_decision = [83_283.0, 83_268.0][i];
        row.activity = 3;
        row.social = [53, 55][i];
        row.social_remainder = f32::from_bits(0xbd83_126f);
    }
    let park = Place {
        x: 950.0,
        y: 265.0,
        width: 205.0,
        height: 160.0,
    };
    world.restore_household_visit_checkpoint(&initial).unwrap();
    for (i, (xs, wait_last)) in [
        ([1648.0, 1645.0], Some(82_944.0)),
        ([1655.0, 1644.0], None),
        ([1655.0, 1644.0], None),
    ]
    .into_iter()
    .enumerate()
    {
        let checkpoint = world.household_visit_checkpoint();
        world = layout.create_world(2, 1).unwrap();
        world
            .restore_household_visit_checkpoint(&checkpoint)
            .unwrap();
        world
            .step_with_ordinary_social_routines(&[0, 1], park, 0.5, 8.0)
            .unwrap();
        let state = world.household_visit_checkpoint();
        assert_eq!(state.captured_tick, 3 + i as u64);
        assert_eq!(state.captured_time, 82_944.0 + 48.0 * i as f64);
        assert_eq!(state.decision_rng, initial.decision_rng);
        assert_eq!(
            state
                .navigation
                .agents
                .iter()
                .map(|r| r.position[0])
                .collect::<Vec<_>>(),
            xs
        );
        let expected = wait_last
            .map(|last| {
                vec![(
                    homes,
                    vec![Request {
                        id: 0,
                        first: 82_848.0,
                        last,
                    }],
                )]
            })
            .unwrap_or_default();
        assert_eq!(state.navigation.infrastructure.1.queues, expected);
        let expected_rest = [
            [(91, 0x3e4c_ccd0), (90, 0x3f4c_cccd)],
            [(91, 0x3eee_eef1), (91, 0x3d88_8890)],
            [(91, 0x3f3b_bbbd), (91, 0x3eaa_aaad)],
        ];
        assert_eq!(
            state
                .rest_energy
                .unwrap()
                .iter()
                .map(|r| (r.energy, r.remainder.to_bits()))
                .collect::<Vec<_>>(),
            expected_rest[i],
        );
        assert_eq!(
            state
                .visits
                .iter()
                .map(|r| r.next_decision)
                .collect::<Vec<_>>(),
            [
                [83_344.0, 83_268.0],
                [83_392.0, 83_392.0],
                [83_440.0, 83_440.0]
            ][i],
        );
    }
}
