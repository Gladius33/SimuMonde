#![cfg(feature = "navigation")]

use simumonde_agents::occupancy::{Occupancy, Rectangle};

#[test]
fn sparse_admission_matches_a_dense_oracle_through_capacity_churn() {
    let places: Vec<_> = (0..24)
        .map(|i| {
            (
                Rectangle {
                    x: f64::from(i % 12) * 2.0,
                    y: f64::from(i / 12) * 3.0,
                    width: 5.0,
                    height: 4.0,
                },
                (i % 5 + 1) as u32,
            )
        })
        .collect();
    let mut limits: Vec<_> = places.iter().map(|(_, limit)| *limit).collect();
    let mut occupants = [[-3.0, -3.0]; 12];
    let mut queues = vec![Vec::<u32>::new(); places.len()];
    let mut sparse = Occupancy::new(&places).unwrap();
    let mut seed = 12_u32;
    let mut random = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize
    };
    let mut refusals = 0;
    let mut arrivals = 0;

    for tick in 1..=512 {
        let building = random() % places.len();
        let limit = (random() % 7) as u32;
        limits[building] = limit;
        if limit == 0 {
            queues[building].clear();
        }
        sparse.set_limit(building, limit).unwrap();

        let slot = random() % occupants.len();
        let id = slot as u32;
        if tick % 5 == 0 {
            sparse.cancel(id);
            for queue in &mut queues {
                queue.retain(|&queued| queued != id);
            }
        }
        let from = occupants[slot];
        let to = [(random() % 35) as f64 - 4.0, (random() % 11) as f64 - 2.0];

        let mut allowed = true;
        let mut free_capacity = true;
        for (i, (rectangle, _)) in places.iter().enumerate() {
            if rectangle.contains(from) || !rectangle.intersects(from, to) {
                continue;
            }
            let count = occupants.iter().filter(|&&p| rectangle.contains(p)).count() as u32;
            let full = count >= limits[i];
            free_capacity &= !full;
            if full || queues[i].first().is_some_and(|&head| head != id) {
                allowed = false;
                if limits[i] > 0 && !queues[i].contains(&id) {
                    queues[i].push(id);
                }
            }
        }

        assert_eq!(
            sparse.allows(from, to).unwrap(),
            free_capacity,
            "tick {tick}"
        );
        assert_eq!(
            sparse.admit(id, from, to, f64::from(tick)).unwrap(),
            allowed,
            "tick {tick}",
        );
        if allowed {
            arrivals += 1;
            sparse.admitted(id, from, to).unwrap();
            sparse.moved(from, to).unwrap();
            for ((rectangle, _), queue) in places.iter().zip(&mut queues) {
                if !rectangle.contains(from) && rectangle.intersects(from, to) {
                    queue.retain(|&queued| queued != id);
                }
            }
            occupants[slot] = to;
        } else {
            refusals += 1;
        }

        for (i, (actual, (rectangle, _))) in sparse.counts().zip(&places).enumerate() {
            assert_eq!(
                actual as usize,
                occupants.iter().filter(|&&p| rectangle.contains(p)).count(),
                "tick {tick}, building {i}",
            );
            let actual_queue: Vec<_> = sparse.queue(i).unwrap().requests().map(|r| r.id).collect();
            assert_eq!(actual_queue, queues[i], "tick {tick}, building {i}");
        }
        for id in 0..occupants.len() as u32 {
            let expected: Vec<_> = queues
                .iter()
                .enumerate()
                .filter_map(|(i, queue)| queue.contains(&id).then_some(i))
                .collect();
            assert_eq!(sparse.waiting_places(id).collect::<Vec<_>>(), expected);
        }
    }

    assert!(arrivals > 25 && refusals > 25);
}
