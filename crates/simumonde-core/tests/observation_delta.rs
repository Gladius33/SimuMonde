use simumonde_core::observation_delta::SparseObservation;
use simumonde_core::render_frame::{FrameError, ObservationFrame, ObservedAgent};

fn row(id: u32, x: f32) -> ObservedAgent {
    ObservedAgent {
        id,
        x,
        y: 0.0,
        moving: false,
        at_goal: false,
    }
}

fn frame(tick: u64, seconds: f64, agents: Vec<ObservedAgent>) -> ObservationFrame {
    ObservationFrame {
        tick,
        time_seconds: seconds,
        agents,
    }
}

fn bytes(frame: &ObservationFrame) -> Vec<u8> {
    let mut result = Vec::new();
    frame.write_to(&mut result).unwrap();
    result
}

#[test]
fn same_tick_observation_rebuild_matches_exact_bytes_and_retains_source() {
    let first = frame(
        17,
        200.0,
        vec![
            row(1, 0.0),
            row(2, 1.0),
            row(4, 4.0),
            row(7, 7.0),
            row(8, 8.0),
        ],
    );
    let second = frame(
        17,
        200.0,
        vec![row(1, -0.0), row(3, 0.0), row(4, 4.0), row(7, 7.5)],
    );
    let saved = bytes(&first);
    let delta = SparseObservation::between(&first, &second).unwrap();
    assert_eq!(delta.removed(), [2, 8]);
    assert_eq!(
        delta
            .upserted()
            .iter()
            .map(|row| row.id)
            .collect::<Vec<_>>(),
        [1, 3, 7]
    );
    assert_eq!(delta.frontier(), (17, 200.0));
    assert_eq!(bytes(&delta.rebuild().unwrap()), bytes(&second));
    assert_eq!(bytes(delta.source()), saved);
    assert_eq!(bytes(&first), saved);
    let empty = frame(18, 201.0, vec![]);
    let dropped = SparseObservation::between(&second, &empty).unwrap();
    assert_eq!(bytes(&dropped.rebuild().unwrap()), bytes(&empty));
    let added = SparseObservation::between(&empty, &frame(19, 201.5, vec![row(9, 0.0)])).unwrap();
    assert_eq!(added.rebuild().unwrap().agents, [row(9, 0.0)]);
}

#[test]
fn observation_delta_refuses_regression_or_noncanonical_frames() {
    let first = frame(5, 6.0, vec![row(1, 0.0)]);
    for invalid in [
        frame(4, 6.0, vec![]),
        frame(6, 5.0, vec![]),
        frame(6, f64::NAN, vec![]),
        frame(6, 7.0, vec![row(1, 0.0), row(1, 4.0)]),
        frame(6, 7.0, vec![row(4, 0.0), row(2, 4.0)]),
        frame(6, 7.0, vec![row(2, f32::INFINITY)]),
    ] {
        assert!(matches!(
            SparseObservation::between(&first, &invalid),
            Err(FrameError::InvalidFrame)
        ));
    }
}
