#![cfg(feature = "navigation")]

use simumonde_agents::occupancy::{Occupancy, OccupancyError, Rectangle, capacity_for};
use simumonde_agents::spatial::SpatialGrid;

#[test]
fn historical_rebuild_and_incidental_queues() {
    let a = Rectangle {
        x: 10.0,
        y: 10.0,
        width: 10.0,
        height: 10.0,
    };
    let b = Rectangle { x: 18.0, ..a };
    let mut o = Occupancy::new(&[(a, 1), (b, 1)]).unwrap();
    let mut x = [15.0, 19.0, 80.0];
    let mut y = [15.0, 15.0, 80.0];
    let mut g = SpatialGrid::new(100.0, 100.0, 3, 4.0).unwrap();
    g.rebuild(&x, &y).unwrap();
    for line in include_str!("../../../fixtures/occupancy-rebuild-v0.4.126.tsv")
        .lines()
        .skip(1)
    {
        let f: Vec<_> = line.split('\t').collect();
        let id = f[1].parse::<u32>().unwrap();
        let n = |i: usize| f[i].parse::<f64>().unwrap();
        let from = [n(2), n(3)];
        let to = [n(4), n(5)];
        match f[0] {
            "rebuild" => o.rebuild(&g, &x, &y).unwrap(),
            "admit" | "admit2" => {
                let now = if f[0] == "admit" { 1.0 } else { 2.0 };
                assert!(!o.admit(id, from, to, now).unwrap());
            }
            "distant" => o.cancel_distant(id, from, to, 40.0).unwrap(),
            "move" => {
                o.moved(from, to).unwrap();
                x[id as usize] = to[0] as f32;
                y[id as usize] = to[1] as f32;
                g.update(id as usize, to[0], to[1]).unwrap();
            }
            _ => panic!("unknown operation"),
        }
        let counts = o.counts().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(counts.join(","), f[6]);
        let queues = ["a", "b"]
            .iter()
            .enumerate()
            .filter_map(|(j, name)| {
                let q = o.queue(j).unwrap();
                let rows = q
                    .requests()
                    .map(|r| format!("{}:{}:{}", r.id, r.first, r.last))
                    .collect::<Vec<_>>();
                (!rows.is_empty()).then(|| format!("{name}={}", rows.join(",")))
            })
            .collect::<Vec<_>>()
            .join(";");
        assert_eq!(if queues.is_empty() { "-" } else { &queues }, f[7]);
        assert_eq!(o.has_waiting(2), f[7] != "-");
    }
    let counts = o.counts().collect::<Vec<_>>();
    assert_eq!(o.rebuild(&g, &[], &[]), Err(OccupancyError::Geometry));
    assert_eq!(o.counts().collect::<Vec<_>>(), counts);
}

#[test]
fn historical_capacity_density_and_read_only_gate() {
    for (kind, expected) in [
        ("farm", 50),
        ("clinic", 60),
        ("market", 150),
        ("homes", 30),
        ("depot", 40),
        ("unknown", 150),
    ] {
        assert_eq!(capacity_for(kind, 20.0, 30.0, None), Ok(expected));
    }
    assert_eq!(capacity_for("homes", 20.0, 30.0, Some(7)), Ok(7));
    assert_eq!(capacity_for("homes", 0.0, 0.0, Some(0)), Ok(0));
    assert_eq!(
        capacity_for("farm", f64::NAN, 1.0, None),
        Err(OccupancyError::Geometry)
    );
    let r = Rectangle {
        x: 10.0,
        y: 10.0,
        width: 10.0,
        height: 10.0,
    };
    let mut o = Occupancy::new(&[(r, 1)]).unwrap();
    o.moved([0.0, 0.0], [15.0, 15.0]).unwrap();
    assert!(!o.allows([0.0, 15.0], [30.0, 15.0]).unwrap());
    assert!(o.allows([15.0, 15.0], [30.0, 15.0]).unwrap());
    assert!(o.allows([0.0, 9.0], [30.0, 9.0]).unwrap());
    assert!(o.queue(0).unwrap().is_empty());
}

#[test]
fn archived_case_158_saturated_building_allows_egress_then_entry() {
    let r = Rectangle {
        x: 10.0,
        y: 10.0,
        width: 10.0,
        height: 10.0,
    };
    let mut occupancy = Occupancy::new(&[(r, 1)]).unwrap();
    let mut grid = SpatialGrid::new(100.0, 100.0, 2, 4.0).unwrap();
    let inside = [15.0, 15.0];
    let outside = [5.0, 15.0];
    let goal = [11.0, 15.0];
    let x = [15.0, 5.0];
    let y = [15.0, 15.0];
    grid.rebuild(&x, &y).unwrap();
    occupancy.rebuild(&grid, &x, &y).unwrap();
    assert_eq!(occupancy.counts().collect::<Vec<_>>(), vec![1]);
    assert!(!occupancy.allows(outside, goal).unwrap());
    assert!(occupancy.allows(inside, [16.0, 15.0]).unwrap());
    assert!(occupancy.allows(inside, outside).unwrap());
    occupancy.moved(inside, outside).unwrap();
    assert_eq!(occupancy.counts().collect::<Vec<_>>(), vec![0]);
    assert!(occupancy.allows(outside, goal).unwrap());
    occupancy.moved(outside, goal).unwrap();
    assert_eq!(occupancy.counts().collect::<Vec<_>>(), vec![1]);
    assert!(occupancy.queue(0).unwrap().is_empty());
}
