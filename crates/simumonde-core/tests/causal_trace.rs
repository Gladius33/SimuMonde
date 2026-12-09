use simumonde_core::{
    causal_trace::{
        Capability, CausalTrace, EventInput, PAYLOAD_LIMIT, TraceCursor, TraceError, TraceTime,
    },
    command_checkpoint,
    command_receipts::CommandReceipts,
};
use std::path::PathBuf;

const ADD: Capability = Capability {
    producer: 11,
    kind: 1,
};
const SCALE: Capability = Capability {
    producer: 22,
    kind: 2,
};
const AT: TraceTime = TraceTime {
    tick: 1,
    simulation_ns: 125_000_000,
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("simumonde-trace-358-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

mod input_module {
    use super::*;
    pub fn add(trace: &mut CausalTrace, at: TraceTime, value: u8, parent: Option<u64>) -> u64 {
        trace
            .producer(ADD.producer)
            .unwrap()
            .append(
                at,
                &[EventInput {
                    kind: ADD.kind,
                    subject: 71,
                    caused_by: parent,
                    payload: &[value],
                }],
            )
            .unwrap()
            .through
    }
}

mod transform_module {
    use super::*;
    pub fn scale(trace: &mut CausalTrace, at: TraceTime, by: u8, cause: u64) {
        let subscription = [ADD];
        let last = trace
            .replay(trace.start(), &subscription)
            .unwrap()
            .last()
            .unwrap();
        assert_eq!(last.id, cause);
        trace
            .producer(SCALE.producer)
            .unwrap()
            .append(
                at,
                &[EventInput {
                    kind: SCALE.kind,
                    subject: 71,
                    caused_by: Some(cause),
                    payload: &[by],
                }],
            )
            .unwrap();
    }
}

fn total(trace: &CausalTrace, after: TraceCursor, seed: u64) -> u64 {
    trace
        .replay(after, &[SCALE, ADD])
        .unwrap()
        .fold(seed, |current, e| {
            assert_eq!(e.subject, 71);
            let x = u64::from(e.payload[0]);
            match e.capability {
                ADD => current + x,
                SCALE => current * x,
                _ => panic!("unsubscribed operation"),
            }
        })
}

fn audit_additions(trace: &CausalTrace, after: TraceCursor) -> Vec<(u64, u8)> {
    trace
        .replay(after, &[ADD])
        .unwrap()
        .map(|e| (e.id, e.payload[0]))
        .collect()
}

#[test]
fn actual_independent_producers_and_consumers_replay_across_checkpoint() {
    let dir = Temp::new();
    let path = dir.0.join("trace");
    let mut trace = CausalTrace::new(700, vec![SCALE, ADD]).unwrap();
    let id = input_module::add(&mut trace, AT, 3, None);
    transform_module::scale(&mut trace, AT, 2, id);
    let at_checkpoint = trace.tail();
    assert_eq!(total(&trace, trace.start(), 0), 6);
    assert_eq!(audit_additions(&trace, trace.start()), [(1, 3)]);
    trace.save_file(&path).unwrap();

    let mut reopened = CausalTrace::open_file(&path).unwrap();
    assert_eq!(reopened, trace);
    let later = TraceTime {
        tick: 2,
        simulation_ns: 250_000_000,
    };
    let id = input_module::add(&mut reopened, later, 4, Some(2));
    transform_module::scale(&mut reopened, later, 3, id);
    assert_eq!(total(&reopened, reopened.start(), 0), 30);
    assert_eq!(total(&reopened, at_checkpoint, 6), 30);
    assert_eq!(audit_additions(&reopened, at_checkpoint), [(3, 4)]);
    assert!(audit_additions(&reopened, reopened.tail()).is_empty());
    let events: Vec<_> = reopened
        .replay(reopened.start(), &[ADD, SCALE])
        .unwrap()
        .map(|e| (e.id, e.at.tick, e.caused_by))
        .collect();
    assert_eq!(
        events,
        [
            (1, 1, None),
            (2, 1, Some(1)),
            (3, 2, Some(2)),
            (4, 2, Some(3))
        ]
    );

    let other_path = dir.0.join("malformed");
    let mut data = reopened.encode_v1();
    // Alter the last event's own ID while leaving its causal reference
    // and all previous rows readable; the outer CRC is regenerated.
    let last = data.len() - (8 * 5 + 4 + 2 + 2 + 1);
    data[last] = 9;
    command_checkpoint::save(&other_path, &data, &CommandReceipts::default()).unwrap();
    let expected = reopened.clone();
    assert!(matches!(
        reopened.restore_file(&other_path),
        Err(TraceError::Frame)
    ));
    assert_eq!(reopened, expected);
    let mut unrelated = CausalTrace::new(701, vec![ADD, SCALE]).unwrap();
    assert!(matches!(
        unrelated.restore_file(&path),
        Err(TraceError::Capability)
    ));
    assert_eq!(unrelated.tail().through, 0);
}

#[test]
fn rejects_future_causes_spoofed_kind_clock_regression_and_invalid_wire() {
    let mut trace = CausalTrace::new(1, vec![ADD, SCALE]).unwrap();
    assert!(trace.producer(999).is_err());
    let valid = EventInput {
        kind: ADD.kind,
        subject: 1,
        caused_by: None,
        payload: b"one",
    };
    for bad in [
        EventInput {
            kind: SCALE.kind,
            ..valid
        },
        EventInput {
            caused_by: Some(3),
            ..valid
        },
        EventInput {
            subject: 0,
            ..valid
        },
        EventInput {
            payload: &[0; PAYLOAD_LIMIT + 1],
            ..valid
        },
    ] {
        assert!(
            trace
                .producer(ADD.producer)
                .unwrap()
                .append(AT, &[valid, bad])
                .is_err()
        );
        assert_eq!(trace.tail().through, 0);
    }
    trace
        .producer(ADD.producer)
        .unwrap()
        .append(
            AT,
            &[
                valid,
                EventInput {
                    caused_by: Some(1),
                    ..valid
                },
            ],
        )
        .unwrap();
    assert!(matches!(
        trace.producer(ADD.producer).unwrap().append(
            TraceTime {
                simulation_ns: AT.simulation_ns + 1,
                ..AT
            },
            &[valid],
        ),
        Err(TraceError::TimeOrder)
    ));
    assert!(
        trace
            .replay(
                TraceCursor {
                    stream: 2,
                    through: 0
                },
                &[ADD]
            )
            .is_err()
    );
    assert!(
        trace
            .replay(
                TraceCursor {
                    stream: 1,
                    through: 99
                },
                &[ADD]
            )
            .is_err()
    );
    assert!(trace.replay(trace.start(), &[ADD, ADD]).is_err());

    let encoded = trace.encode_v1();
    assert_eq!(CausalTrace::decode_v1(&encoded).unwrap(), trace);
    for n in 0..encoded.len() {
        assert!(CausalTrace::decode_v1(&encoded[..n]).is_err());
    }
    for (offset, value) in [
        (0, b'X'),    // wrong version
        (16, 65),     // capability limit
        (20, 255),    // declared event count
        (28, 10),     // noncanonical capability ordering
        (34 + 32, 1), // event one cannot cite itself
    ] {
        let mut bad = encoded.clone();
        bad[offset] = value;
        assert!(CausalTrace::decode_v1(&bad).is_err(), "offset {offset}");
    }
    let mut trailing = encoded;
    trailing.push(0);
    assert!(CausalTrace::decode_v1(&trailing).is_err());
}

#[test]
fn raw_budget_advances_even_on_empty_pages_and_respects_the_pinned_horizon() {
    let mut trace = CausalTrace::new(73, vec![ADD, SCALE]).unwrap();
    let first = input_module::add(&mut trace, AT, 2, None);
    transform_module::scale(&mut trace, AT, 3, first);
    let horizon = trace.tail();
    input_module::add(&mut trace, AT, 4, Some(horizon.through));

    let (page, rows) = trace
        .replay_page(trace.start(), horizon, 1, &[SCALE])
        .unwrap();
    assert_eq!(rows.count(), 0);
    assert_eq!(page.next.through, 1);
    assert!(!page.is_complete());
    let (last, rows) = trace.replay_page(page.next, horizon, 2, &[SCALE]).unwrap();
    assert_eq!(rows.map(|row| row.id).collect::<Vec<_>>(), [2]);
    assert!(last.is_complete());
    assert_eq!(last.next, horizon);
    assert!(matches!(
        trace.replay_page(trace.start(), horizon, 0, &[SCALE]),
        Err(TraceError::Capacity)
    ));
    assert!(matches!(
        trace.replay_page(trace.tail(), horizon, 1, &[SCALE]),
        Err(TraceError::Cursor)
    ));
}

#[test]
fn verified_pages_reject_changed_filtered_unread_rows_but_accept_append() {
    use simumonde_core::causal_trace::TraceResumeError;
    let mut pinned = CausalTrace::new(73, vec![ADD, SCALE]).unwrap();
    let first = input_module::add(&mut pinned, AT, 2, None);
    let mut changed = pinned.clone();
    transform_module::scale(&mut pinned, AT, 3, first);
    transform_module::scale(&mut changed, AT, 5, first);
    let horizon = pinned.tail();
    let mut appended = pinned.clone();
    input_module::add(&mut appended, AT, 4, Some(horizon.through));

    assert!(matches!(
        changed.replay_verified_page(&pinned, pinned.start(), horizon, 1, &[ADD]),
        Err(TraceResumeError::PrefixChanged)
    ));
    let (meta, rows) = appended
        .replay_verified_page(&pinned, pinned.start(), horizon, 1, &[ADD])
        .unwrap();
    assert_eq!(rows.map(|row| row.id).collect::<Vec<_>>(), [1]);
    let (last, rows) = appended
        .replay_verified_page(&pinned, meta.next, horizon, 1, &[ADD])
        .unwrap();
    assert!(last.is_complete());
    assert_eq!(rows.count(), 0);
    assert!(matches!(
        appended.replay_verified_page(&pinned, pinned.start(), appended.tail(), 1, &[ADD]),
        Err(TraceResumeError::Replay(TraceError::Cursor))
    ));
}
