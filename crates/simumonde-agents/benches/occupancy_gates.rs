//! Run with cargo bench -p simumonde-agents --features navigation --bench occupancy_gates.
use simumonde_agents::occupancy::{Occupancy, Rectangle};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    const BUILDINGS: usize = 4096;
    const QUERIES: usize = 20_000;
    for closed in [0, 4, BUILDINGS] {
        let places = (0..BUILDINGS)
            .map(|i| {
                let rectangle = Rectangle {
                    x: 4.0 * i as f64,
                    y: 1.0,
                    width: 1.0,
                    height: 1.0,
                };
                (rectangle, u32::from(i < BUILDINGS - closed))
            })
            .collect::<Vec<_>>();
        let occupancy = Occupancy::new(&places).unwrap();
        let endpoints = (0..BUILDINGS)
            .map(|i| {
                let x = 4.0 * i as f64 + 0.5;
                ([x, 0.0], [x, 3.0])
            })
            .collect::<Vec<_>>();
        let started = Instant::now();
        let mut refused = 0;
        for i in 0..QUERIES {
            let (from, to) = black_box(endpoints[i % BUILDINGS]);
            refused += usize::from(!black_box(&occupancy).allows(from, to).unwrap());
        }
        let elapsed = started.elapsed();
        // These vertical journeys each cross exactly one building.
        let expected = (0..QUERIES)
            .filter(|i| places[i % BUILDINGS].1 == 0)
            .count();
        assert_eq!(refused, expected);
        println!(
            "buildings={BUILDINGS} closed={closed} queries={QUERIES} refused={refused} elapsed_ns={}",
            elapsed.as_nanos()
        );
    }
}
