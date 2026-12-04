use simumonde_core::causal_trace::{
    Capability, CausalTrace, EventInput, TraceTime, TraceWindowOverlap, TraceWindowResumeError,
};

const ODD: Capability = Capability {
    producer: 3,
    kind: 1,
};
const EVEN: Capability = Capability {
    producer: 3,
    kind: 2,
};
const CAPS: [Capability; 2] = [ODD, EVEN];

fn window(
    stream: u64,
    ticks: &[u64],
    edit: impl Fn(u64, &mut TraceTime, &mut u64, &mut Option<u64>, &mut Vec<u8>),
) -> CausalTrace {
    let mut trace = CausalTrace::new(stream, CAPS.to_vec()).unwrap();
    let mut producer = trace.producer(3).unwrap();
    for (index, &tick) in ticks.iter().enumerate() {
        let mut at = TraceTime {
            tick,
            simulation_ns: tick.saturating_mul(1000),
        };
        let mut subject = 9;
        let mut parent = (index > 0).then_some(index as u64);
        let mut payload = tick.to_le_bytes().to_vec();
        edit(tick, &mut at, &mut subject, &mut parent, &mut payload);
        producer
            .append(
                at,
                &[EventInput {
                    kind: if tick % 2 == 1 { ODD.kind } else { EVEN.kind },
                    subject,
                    caused_by: parent,
                    payload: &payload,
                }],
            )
            .unwrap();
    }
    trace
}

fn ordinary(stream: u64, ticks: &[u64]) -> CausalTrace {
    window(stream, ticks, |_, _, _, _, _| {})
}

#[test]
fn rollover_proves_shared_absolute_ticks_and_returns_only_unconsumed_events() {
    let previous = ordinary(19, &[3, 4, 5, 6, 7]);
    let current = ordinary(19, &[5, 6, 7, 8, 9]);
    let (overlap, replay) = current.replay_verified_window(&previous, 7, &CAPS).unwrap();
    assert_eq!(
        overlap,
        TraceWindowOverlap {
            first_tick: 5,
            through_tick: 7
        }
    );
    assert_eq!(
        replay
            .map(|event| (event.at.tick, event.id, event.caused_by))
            .collect::<Vec<_>>(),
        [(8, 4, Some(3)), (9, 5, Some(4))]
    );
    let (_, mut only_even) = current
        .replay_verified_window(&previous, 7, &[EVEN])
        .unwrap();
    assert_eq!(only_even.next().unwrap().at.tick, 8);
    assert!(only_even.next().is_none());
    assert!(
        current
            .replay_verified(&previous, previous.tail(), &CAPS)
            .is_err()
    );

    let (_, mut empty) = current.replay_verified_window(&current, 9, &CAPS).unwrap();
    assert!(empty.next().is_none());
    let future = window(19, &[5, 6, 7, 8, 9], |tick, _, _, _, bytes| {
        if tick == 8 {
            bytes.clear();
        }
    });
    let (_, mut replay) = future.replay_verified_window(&previous, 7, &CAPS).unwrap();
    assert!(replay.next().unwrap().payload.is_empty());
}

#[test]
fn entire_segment_shape_and_unfiltered_overlap_are_required() {
    use TraceWindowResumeError as Failure;
    let previous = ordinary(19, &[3, 4, 5, 6, 7]);
    let current = ordinary(19, &[5, 6, 7, 8, 9]);
    for filters in [
        &[][..],
        &[EVEN, ODD],
        &[EVEN, EVEN],
        &[Capability { kind: 99, ..ODD }],
    ] {
        assert_eq!(
            current.replay_verified_window(&previous, 7, filters).err(),
            Some(Failure::InvalidSubscriptions)
        );
    }
    for cursor in [0, 4, 8] {
        assert_eq!(
            current
                .replay_verified_window(&previous, cursor, &CAPS)
                .err(),
            Some(Failure::CursorOutsideOverlap)
        );
    }
    assert_eq!(
        current
            .replay_verified_window(&ordinary(20, &[5, 6, 7]), 7, &CAPS)
            .err(),
        Some(Failure::DifferentStreamOrContract)
    );
    let changed = window(19, &[5, 6, 7, 8, 9], |tick, at, subject, _, bytes| {
        if tick == 5 {
            at.simulation_ns += 1;
            *subject = 11;
            bytes.clear();
        }
    });
    assert_eq!(
        changed.replay_verified_window(&previous, 7, &[EVEN]).err(),
        Some(Failure::OverlapChanged)
    );
    for malformed in [
        ordinary(19, &[]),
        ordinary(19, &[0, 1]),
        ordinary(19, &[5, 6, 7, 9]),
        ordinary(19, &[5, 6, 7, 7]),
        window(19, &[5, 6, 7, 8], |tick, at, _, _, _| {
            if tick == 8 {
                at.simulation_ns = 7000;
            }
        }),
        window(19, &[5, 6, 7, 8], |tick, _, _, parent, _| {
            if tick == 8 {
                *parent = Some(1);
            }
        }),
    ] {
        assert_eq!(
            malformed.replay_verified_window(&previous, 7, &CAPS).err(),
            Some(Failure::InvalidCurrentSegment)
        );
    }
    assert_eq!(
        current
            .replay_verified_window(&ordinary(19, &[3, 5, 6, 7]), 7, &CAPS)
            .err(),
        Some(Failure::InvalidPreviousSegment)
    );
}

#[test]
fn absolute_tick_ceiling_does_not_wrap_the_cursor_or_overlap() {
    let edge = |ticks| {
        window(19, ticks, |tick, at, _, _, _| {
            at.simulation_ns = tick - (u64::MAX - 2);
        })
    };
    let old = edge(&[u64::MAX - 2, u64::MAX - 1, u64::MAX]);
    let new = edge(&[u64::MAX - 1, u64::MAX]);
    let (overlap, mut replay) = new.replay_verified_window(&old, u64::MAX, &CAPS).unwrap();
    assert_eq!(overlap.through_tick, u64::MAX);
    assert_eq!(overlap.first_tick, u64::MAX - 1);
    assert!(replay.next().is_none());

    let same_stream_other_contract = CausalTrace::new(19, vec![ODD]).unwrap();
    assert_eq!(
        new.replay_verified_window(&same_stream_other_contract, u64::MAX, &CAPS)
            .err(),
        Some(TraceWindowResumeError::DifferentStreamOrContract),
    );
}
