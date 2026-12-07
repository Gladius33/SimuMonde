use simumonde_core::{
    command_checkpoint::{self, CommandSession},
    command_receipts::CommandReceipts,
    command_transaction::CommandOutcome,
    extension_checkpoint::{
        ExtensionCheckpoint, ExtensionCheckpointError as Error, ExtensionSchema, ExtensionSection,
        ExtensionSpec, MAX_SECTION_BYTES,
    },
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

type Rejection = fn(&Error) -> bool;
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-extension-checkpoint-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("extension checkpoint fixture: {error}"),
            }
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const SEQUENCE: ExtensionSchema = ExtensionSchema {
    namespace: "demo.sequence",
    version: 7,
};
const LABEL: ExtensionSchema = ExtensionSchema {
    namespace: "demo.label",
    version: 2,
};
const FOREIGN: ExtensionSchema = ExtensionSchema {
    namespace: "other.label",
    version: 2,
};

fn sequence(bytes: &[u8]) -> bool {
    let Some((&count, body)) = bytes.split_first() else {
        return false;
    };
    let (values, remainder) = body.as_chunks::<2>();
    remainder.is_empty()
        && values.len() == usize::from(count)
        && values
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .try_fold(0, |previous, value| (value > previous).then_some(value))
            .is_some()
}
fn label(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(u8::is_ascii_lowercase)
}
fn spec() -> [ExtensionSpec; 2] {
    [
        ExtensionSpec {
            schema: SEQUENCE,
            max_payload: 9,
            validate: sequence,
        },
        ExtensionSpec {
            schema: LABEL,
            max_payload: 8,
            validate: label,
        },
    ]
}
fn section(schema: ExtensionSchema, payload: &[u8]) -> ExtensionSection<'_> {
    ExtensionSection { schema, payload }
}

#[test]
fn actual_restart_preserves_typed_state_and_canonical_bytes_across_input_orders() {
    let dir = Fixture::new();
    let a = dir.0.join("a");
    let b = dir.0.join("b");
    let start = [section(SEQUENCE, &[1, 7, 0]), section(LABEL, b"alpha")];
    let mut reversed_manifest = spec();
    reversed_manifest.reverse();
    let mut first = ExtensionCheckpoint::create(&a, &spec(), &start).unwrap();
    let second =
        ExtensionCheckpoint::create(&b, &reversed_manifest, &[start[1], start[0]]).unwrap();
    assert_eq!(fs::read(&a).unwrap(), fs::read(&b).unwrap());
    assert_eq!(second.get(SEQUENCE), Some(&[1, 7, 0][..]));
    assert_eq!(
        first.get(ExtensionSchema {
            version: 8,
            ..SEQUENCE
        }),
        None
    );
    assert_eq!(first.get(FOREIGN), None);

    let mut stale = ExtensionCheckpoint::open(&a, &reversed_manifest).unwrap();
    let updated = [section(LABEL, b"beta"), section(SEQUENCE, &[2, 7, 0, 9, 0])];
    assert!(first.replace(&updated).unwrap());
    assert!(!first.replace(&[updated[1], updated[0]]).unwrap());
    let committed = fs::read(&a).unwrap();
    assert!(matches!(stale.replace(&start), Err(Error::StaleOwner)));
    assert_eq!(stale.get(LABEL), Some(&b"alpha"[..]));
    drop(first);
    let reopened = ExtensionCheckpoint::open(&a, &spec()).unwrap();
    assert_eq!(reopened.get(SEQUENCE), Some(&[2, 7, 0, 9, 0][..]));
    assert_eq!(reopened.get(LABEL), Some(&b"beta"[..]));
    let direct = dir.0.join("direct");
    ExtensionCheckpoint::create(&direct, &spec(), &updated).unwrap();
    assert_eq!(fs::read(&direct).unwrap(), committed);
    assert_eq!(fs::read(&a).unwrap(), committed);
    assert!(ExtensionCheckpoint::create(&a, &spec(), &start).is_err());
    assert_eq!(fs::read(&a).unwrap(), committed);
}

#[test]
fn invalid_full_set_never_publishes_any_section_or_consumes_the_owner() {
    let dir = Fixture::new();
    let existing = dir.0.join("exists");
    let missing = dir.0.join("missing");
    let known = [section(SEQUENCE, &[1, 7, 0]), section(LABEL, b"alpha")];
    let mut owner = ExtensionCheckpoint::create(&existing, &spec(), &known).unwrap();
    let before = fs::read(&existing).unwrap();
    let seq = known[0];
    let lab = known[1];
    let invalid_payload = section(SEQUENCE, &[2, 7, 0, 7, 0]);
    let invalid: [(Vec<ExtensionSection<'_>>, Rejection); 6] = [
        (vec![seq], |e| matches!(e, Error::MissingSection)),
        (vec![seq, seq], |e| matches!(e, Error::DuplicateNamespace)),
        (vec![seq, section(FOREIGN, b"alpha")], |e| {
            matches!(e, Error::UnknownNamespace)
        }),
        (
            vec![
                section(
                    ExtensionSchema {
                        version: 6,
                        ..SEQUENCE
                    },
                    &[1, 7, 0],
                ),
                lab,
            ],
            |e| matches!(e, Error::SchemaMismatch),
        ),
        (vec![lab, invalid_payload], |e| {
            matches!(e, Error::InvalidPayload)
        }),
        (vec![seq, section(LABEL, b"veryverylong")], |e| {
            matches!(e, Error::TooLarge)
        }),
    ];
    for (input, failure) in invalid {
        assert!(failure(&owner.replace(&input).unwrap_err()));
        assert!(
            matches!(ExtensionCheckpoint::create(&missing, &spec(), &input), Err(error) if failure(&error))
        );
        assert!(!missing.exists());
        assert_eq!(owner.get(LABEL), Some(&b"alpha"[..]));
        assert_eq!(fs::read(&existing).unwrap(), before);
    }
    let bad_manifest = [spec()[0], spec()[0]];
    assert!(matches!(
        ExtensionCheckpoint::open(&existing, &bad_manifest),
        Err(Error::DuplicateNamespace)
    ));
    let too_large = [ExtensionSpec {
        max_payload: MAX_SECTION_BYTES + 1,
        ..spec()[0]
    }];
    assert!(matches!(
        ExtensionCheckpoint::create(&missing, &too_large, &[seq]),
        Err(Error::InvalidManifest)
    ));
    let bad_name = ExtensionSchema {
        namespace: "demo..bad",
        version: 1,
    };
    let invalid_manifest = [ExtensionSpec {
        schema: bad_name,
        ..spec()[0]
    }];
    assert!(matches!(
        ExtensionCheckpoint::open(&existing, &invalid_manifest),
        Err(Error::InvalidNamespace)
    ));
    assert!(!missing.exists());
}

fn payload(rows: &[(ExtensionSchema, &[u8])]) -> Vec<u8> {
    let mut bytes = b"SMEXTN01".to_vec();
    bytes.extend_from_slice(&(rows.len() as u16).to_le_bytes());
    for (schema, payload) in rows {
        bytes.push(schema.namespace.len() as u8);
        bytes.extend_from_slice(&schema.version.to_le_bytes());
        bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        bytes.extend_from_slice(schema.namespace.as_bytes());
        bytes.extend_from_slice(payload);
    }
    bytes
}

#[test]
fn a_valid_native_envelope_does_not_make_invalid_extensions_publishable() {
    let dir = Fixture::new();
    let bad = dir.0.join("candidate");
    let seq = (SEQUENCE, &[1, 7, 0][..]);
    let lab = (LABEL, &b"alpha"[..]);
    let correct = payload(&[lab, seq]);
    let malformed: Vec<(Vec<u8>, Rejection)> = vec![
        (payload(&[lab, lab]), |e| {
            matches!(e, Error::DuplicateNamespace)
        }),
        (payload(&[seq, lab]), |e| matches!(e, Error::Noncanonical)),
        (payload(&[lab]), |e| matches!(e, Error::MissingSection)),
        (payload(&[seq, (FOREIGN, lab.1)]), |e| {
            matches!(e, Error::UnknownNamespace)
        }),
        (
            payload(&[
                lab,
                (
                    ExtensionSchema {
                        version: 8,
                        ..SEQUENCE
                    },
                    seq.1,
                ),
            ]),
            |e| matches!(e, Error::SchemaMismatch),
        ),
        (correct[..correct.len() - 1].to_vec(), |e| {
            matches!(e, Error::Malformed)
        }),
        ([correct.clone(), vec![0]].concat(), |e| {
            matches!(e, Error::Malformed)
        }),
    ];
    for (state, failure) in malformed {
        command_checkpoint::save(&bad, &state, &CommandReceipts::default()).unwrap();
        let before = fs::read(&bad).unwrap();
        assert!(matches!(ExtensionCheckpoint::open(&bad, &spec()), Err(error) if failure(&error)));
        assert_eq!(fs::read(&bad).unwrap(), before);
    }
    let receipt_file = dir.0.join("other-receipts");
    let mut session = CommandSession::create(&receipt_file, correct).unwrap();
    assert_eq!(
        session
            .submit("neutral-test-0001", [13; 32], |_| Ok::<_, ()>(vec![1]))
            .unwrap(),
        CommandOutcome::Applied(vec![1])
    );
    assert!(matches!(
        ExtensionCheckpoint::open(&receipt_file, &spec()),
        Err(Error::UnexpectedReceipts)
    ));
    let staged = dir.0.join(".simumonde-stage-100-0");
    assert!(
        ExtensionCheckpoint::create(
            &staged,
            &spec(),
            &[section(LABEL, b"alpha"), section(SEQUENCE, &[1, 7, 0])]
        )
        .is_err()
    );
    assert!(!staged.exists());
}

#[test]
fn combined_section_budget_is_checked_before_publication() {
    let dir = Fixture::new();
    let path = dir.0.join("too-large");
    let schemas = ["demo.a", "demo.b", "demo.c", "demo.d"].map(|namespace| ExtensionSchema {
        namespace,
        version: 1,
    });
    let specs = schemas.map(|schema| ExtensionSpec {
        schema,
        max_payload: MAX_SECTION_BYTES,
        validate: |_| true,
    });
    let bytes = vec![0u8; MAX_SECTION_BYTES];
    let sections = schemas.map(|schema| section(schema, &bytes));
    assert!(matches!(
        ExtensionCheckpoint::create(&path, &specs, &sections),
        Err(Error::TooLarge)
    ));
    assert!(!path.exists());
}
