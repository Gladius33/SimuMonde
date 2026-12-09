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

#[test]
fn independent_replica_rejects_reused_cursor_and_recovers_only_from_full_new_epoch() {
    use simumonde_core::observation_history::{ObservationReplica, ReplicaError};
    let mut source = ObservationHistory::new(view(5, 3), 2).unwrap();
    let mut alternate = ObservationHistory::new(view(5, 3), 2).unwrap();
    let mut replica = ObservationReplica::default();
    let base = source.publish(1, frame(1, &[1., 2., 3.])).unwrap();
    alternate.publish(1, frame(1, &[9., 2., 3.])).unwrap();
    replica
        .apply(source.update_since(None).unwrap().unwrap())
        .unwrap();
    alternate.publish(2, frame(1, &[9., 2., 4.])).unwrap();
    assert!(matches!(
        replica.apply(alternate.update_since(Some(base)).unwrap().unwrap()),
        Err(ReplicaError::BadBase)
    ));
    assert_eq!(replica.current().unwrap(), (base, &frame(1, &[1., 2., 3.])));
    let next = source.publish(2, frame(1, &[1., 2., 4.])).unwrap();
    assert!(
        replica
            .apply(source.update_since(Some(base)).unwrap().unwrap())
            .unwrap()
    );
    assert_eq!(replica.current().unwrap(), (next, &frame(1, &[1., 2., 4.])));
    assert!(
        !replica
            .apply(source.update_since(Some(next)).unwrap().unwrap())
            .unwrap()
    );
    source.reset(view(6, 2)).unwrap();
    let reset = source.publish(1, frame(0, &[7.])).unwrap();
    assert!(
        replica
            .apply(source.update_since(Some(next)).unwrap().unwrap())
            .unwrap()
    );
    assert_eq!(replica.current().unwrap(), (reset, &frame(0, &[7.])));
    assert!(matches!(
        replica.apply(alternate.update_since(None).unwrap().unwrap()),
        Err(ReplicaError::InvalidTransition)
    ));
}

#[test]
fn archived_observer_retention_reopens_exactly_without_advancing_clock() {
    let mut h = ObservationHistory::new(view(5, 3), 2).unwrap();
    let lost = h.publish(2, frame(1, &[1., 1., 1.])).unwrap();
    let a = h.publish(3, frame(1, &[1., -0., 1.])).unwrap();
    let b = h.publish(9, frame(1, &[1., 0., 1.])).unwrap();
    let mut bytes = Vec::new();
    h.write_archive(&mut bytes).unwrap();
    let restored = ObservationHistory::read_archive(bytes.as_slice()).unwrap();
    let mut restored_bytes = Vec::new();
    restored.write_archive(&mut restored_bytes).unwrap();
    assert_eq!(restored_bytes, bytes);
    assert!(restored.retained(lost).is_none());
    assert_eq!(
        restored.retained(a).unwrap().agents[1].x.to_bits(),
        (-0.0_f32).to_bits()
    );
    assert_eq!(restored.latest().unwrap().0, b);
    for end in 0..bytes.len() {
        assert!(ObservationHistory::read_archive(&bytes[..end]).is_err());
    }
    let mut changed = bytes.clone();
    changed[21] = 3;
    assert!(ObservationHistory::read_archive(changed.as_slice()).is_err());
    let mut changed = bytes.clone();
    changed[97..105].copy_from_slice(&3_u64.to_le_bytes());
    assert!(ObservationHistory::read_archive(changed.as_slice()).is_err());
    bytes.push(0);
    assert!(ObservationHistory::read_archive(bytes.as_slice()).is_err());
}

#[test]
fn restored_replica_checks_retained_identity_even_for_dense_or_current_updates() {
    use simumonde_core::observation_history::{
        FullReason, ObservationReplica, ReplicaError, ResumeError, ResumeOutcome,
    };

    let mut trusted = ObservationHistory::new(view(5, 3), 2).unwrap();
    let mut other = ObservationHistory::new(view(5, 3), 2).unwrap();
    trusted.publish(7, frame(1, &[1., -0., 1.])).unwrap();
    other.publish(7, frame(1, &[1., 0., 1.])).unwrap();
    let mut replica = ObservationReplica::default();
    replica.resume_from(&other).unwrap();
    let mut bytes = Vec::new();
    replica.write_snapshot(&mut bytes).unwrap();
    let mut replica = ObservationReplica::read_snapshot(bytes.as_slice()).unwrap();
    for dense in [false, true] {
        if dense {
            trusted.publish(8, frame(1, &[2., 2., 2.])).unwrap();
        }
        assert!(matches!(
            replica.resume_from(&trusted),
            Err(ResumeError::Replica(ReplicaError::BadBase))
        ));
        let mut after = Vec::new();
        replica.write_snapshot(&mut after).unwrap();
        assert_eq!(after, bytes);
    }
    trusted.publish(9, frame(1, &[9., 9., 9.])).unwrap();
    assert_eq!(
        replica.resume_from(&trusted).unwrap(),
        ResumeOutcome::Full(FullReason::UnknownRevision)
    );
    assert_eq!(
        replica.resume_from(&trusted).unwrap(),
        ResumeOutcome::Unchanged
    );
    for end in 0..bytes.len() {
        assert!(ObservationReplica::read_snapshot(&bytes[..end]).is_err());
    }
    bytes.push(0);
    assert!(ObservationReplica::read_snapshot(bytes.as_slice()).is_err());
}

#[test]
fn clocked_owner_observation_keeps_its_revision_and_refuses_mixed_phase_or_generation() {
    use simumonde_core::render_frame::ClockedObservation;

    let view = View::clocked(7, 95, 4).unwrap();
    let mut observer = ObservationHistory::new(view, 2).unwrap();
    let observation = |phase_id, revision, x| ClockedObservation {
        phase_id,
        revision,
        frame: frame(2, &[1., x, 3.]),
    };
    let initial = observer.publish_clocked(7, observation(95, 0, 2.)).unwrap();
    assert_eq!(initial.revision, 1);
    for (generation, phase) in [(7, 96), (8, 95)] {
        assert!(matches!(
            observer.publish_clocked(generation, observation(phase, 1, 2.)),
            Err(HistoryError::UnrelatedClockedPhase)
        ));
    }
    assert!(matches!(
        observer.publish_clocked(7, observation(95, u64::MAX, 2.)),
        Err(HistoryError::RevisionOverflow)
    ));
    assert_eq!(observer.latest().unwrap().0, initial);
    let next = observer.publish_clocked(7, observation(95, 2, 4.)).unwrap();
    assert_eq!(next.revision, 3);
    assert_eq!(observer.latest().unwrap().1.agents[1].x, 4.);
    assert!(View::clocked(8, 1, 4).unwrap().epoch > View::clocked(7, u32::MAX, 4).unwrap().epoch);
}
