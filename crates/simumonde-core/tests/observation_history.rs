use simumonde_core::{
    observation_history::{HistoryError, ObservationHistory, View},
    render_frame::{ObservationFrame, ObservedAgent},
};

fn view(epoch: u64, agent_limit: usize) -> View {
    View { epoch, agent_limit }
}

fn frame(tick: u64, xs: &[f32]) -> ObservationFrame {
    ObservationFrame {
        tick,
        time_seconds: tick as f64,
        agents: xs
            .iter()
            .enumerate()
            .map(|(i, x)| ObservedAgent {
                id: (i + 1) as u32,
                x: *x,
                y: 1.0,
                moving: false,
                at_goal: false,
            })
            .collect(),
    }
}

#[test]
fn retained_observations_are_evicted_by_revision_and_cannot_cross_an_epoch() {
    let mut history = ObservationHistory::new(view(5, 2), 2).unwrap();
    let a = history.publish(1, frame(1, &[1.0])).unwrap();
    let b = history.publish(2, frame(1, &[2.0])).unwrap();
    assert!(matches!(
        history.publish(3, frame(0, &[3.0])),
        Err(HistoryError::ClockRewind)
    ));
    assert!(matches!(
        history.publish(3, frame(1, &[3.0; 3])),
        Err(HistoryError::Frame(_))
    ));
    assert_eq!(history.retained(a).unwrap(), &frame(1, &[1.0]));
    let c = history.publish(4, frame(2, &[3.0])).unwrap();
    assert!(history.retained(a).is_none());
    assert_eq!(history.retained(b).unwrap(), &frame(1, &[2.0]));
    assert!(matches!(
        history.reset(view(5, 1)),
        Err(HistoryError::EpochNotNew)
    ));
    assert_eq!(history.latest().unwrap().0, c);
    history.reset(view(6, 1)).unwrap();
    assert!(history.latest().is_none());
    assert!(history.retained(b).is_none());
    assert_eq!(
        history.publish(1, frame(0, &[4.0])).unwrap().view,
        view(6, 1)
    );
}

#[test]
fn same_tick_sparse_changes_rebuild_and_dense_or_missing_history_restarts() {
    use simumonde_core::observation_history::{FullReason, ObservationCursor, ObservationUpdate};
    let mut history = ObservationHistory::new(view(5, 3), 2).unwrap();
    let a = history.publish(1, frame(1, &[1., 2., 3.])).unwrap();
    let b = history.publish(2, frame(1, &[1., 2., 4.])).unwrap();
    let Some(ObservationUpdate::Sparse { base, next, change }) =
        history.update_since(Some(a)).unwrap()
    else {
        panic!("sparse expected");
    };
    assert_eq!((base, next), (a, b));
    assert_eq!(change.rebuild().unwrap(), frame(1, &[1., 2., 4.]));
    assert!(matches!(
        history.update_since(Some(b)),
        Ok(Some(ObservationUpdate::Unchanged(_)))
    ));
    assert!(matches!(
        history.update_since(Some(ObservationCursor { revision: 3, ..b })),
        Err(HistoryError::FutureRevision)
    ));
    history.publish(3, frame(2, &[5., 6., 7.])).unwrap();
    assert!(matches!(
        history.update_since(Some(a)),
        Ok(Some(ObservationUpdate::Full {
            reason: FullReason::UnknownRevision,
            ..
        }))
    ));
    assert!(matches!(
        history.update_since(Some(b)),
        Ok(Some(ObservationUpdate::Full {
            reason: FullReason::DenseChange,
            ..
        }))
    ));
    history.reset(view(6, 2)).unwrap();
    history.publish(1, frame(0, &[1.])).unwrap();
    assert!(matches!(
        history.update_since(Some(b)),
        Ok(Some(ObservationUpdate::Full {
            reason: FullReason::ChangedView,
            ..
        }))
    ));
}
