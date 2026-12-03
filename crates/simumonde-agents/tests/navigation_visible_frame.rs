#![cfg(feature = "navigation")]

use simumonde_agents::{
    mobility::geography::HistoricalLayout, mobility_observation::observe_visible_mobility,
};

const POINTS: [[f32; 2]; 8] = [
    [1900.0, 700.0],    // axis boundary
    [1900.125, 700.0],  // outside by one observed fraction
    [1720.0, 1240.0],   // diagonal boundary
    [1720.125, 1240.0], // just outside the disc but inside the axis-aligned box
    [1000.0, 700.0],    // closest, but comes after the two boundaries
    [100.0, 700.0],
    [1900.0, 700.125],
    [1000.0, 1600.0],
];

#[test]
fn archived_visibility_disc_slot_order_and_caps_match_without_mutation() {
    let mut world = HistoricalLayout::Base.create_world(8, 7341).unwrap();
    let mut checkpoint = world.navigation_checkpoint();
    for (row, point) in checkpoint.agents.iter_mut().zip(POINTS) {
        row.position = point;
        row.goal = point;
    }
    for line in include_str!("../../../fixtures/renderer-visibility-v0.4.126.tsv")
        .lines()
        .skip(1)
    {
        let fields: Vec<_> = line.split('\t').collect();
        let limit = fields[2].parse().unwrap();
        let expected = if fields[3] == "-" {
            Vec::new()
        } else {
            fields[3].split(',').map(|id| id.parse().unwrap()).collect()
        };
        checkpoint.observer = [fields[0].parse().unwrap(), fields[1].parse().unwrap()];
        world.restore_navigation_checkpoint(&checkpoint).unwrap();
        let before = format!("{:?}", world.navigation_checkpoint());
        let observed = observe_visible_mobility(&world, limit).unwrap();
        assert_eq!(
            (observed.tick, observed.time_seconds),
            (world.tick(), world.time())
        );
        assert_eq!(
            observed.agents.iter().map(|row| row.id).collect::<Vec<_>>(),
            expected
        );
        for agent in observed.agents {
            assert_eq!([agent.x, agent.y], POINTS[(agent.id - 1) as usize]);
            assert!(agent.at_goal);
        }
        assert_eq!(format!("{:?}", world.navigation_checkpoint()), before);
    }
    for invalid in [0, 501, usize::MAX] {
        assert!(observe_visible_mobility(&world, invalid).is_none());
    }
}
