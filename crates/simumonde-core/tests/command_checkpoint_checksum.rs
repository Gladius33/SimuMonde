use simumonde_core::command_checkpoint::{
    CheckpointError, CommandSession, STATE_LIMIT, load, save,
};
use simumonde_core::command_receipts::{CommandReceipts, RECEIPT_SNAPSHOT_LIMIT};
use simumonde_core::command_transaction::CommandOutcome;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const KEY: &str = "checksum-demo-01";
const DIGEST: [u8; 32] = [8; 32];
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-checksum-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn legacy_checkpoint_is_readable_and_next_write_upgrades_it() {
    let dir = Scratch::new();
    let path = dir.0.join("checkpoint");
    const LEGACY: &[u8] = b"SMCMIT01\x02\0\0\0\x01\x02SMRCPT01\0\0";
    fs::write(&path, LEGACY).unwrap();
    let mut session = CommandSession::open(&path).unwrap();
    assert_eq!(session.state(), [1, 2]);
    assert_eq!(fs::read(&path).unwrap(), LEGACY);

    let result = session
        .submit(KEY, DIGEST, |state| {
            state.push(3);
            Ok::<_, ()>(vec![19])
        })
        .unwrap();
    assert_eq!(result, CommandOutcome::Applied(vec![19]));
    assert!(fs::read(&path).unwrap().starts_with(b"SMCMIT02"));
    let upgraded = load(&path).unwrap();
    assert_eq!(upgraded.state, [1, 2, 3]);
    assert_eq!(upgraded.receipts.lookup(KEY, DIGEST), Ok(Some(&vec![19])));
}

#[test]
fn version_two_uses_standard_crc32_and_rejects_silent_payload_changes() {
    let dir = Scratch::new();
    let path = dir.0.join("checkpoint");
    let empty = CommandReceipts::default();
    save(&path, &[1, 2], &empty).unwrap();
    // Independently calculated via zlib CRC32 for this exact binary fixture.
    assert_eq!(
        fs::read(&path).unwrap(),
        b"SMCMIT02\x02\0\0\0\x01\x02SMRCPT01\0\0\xcd\x76\x97\x38"
    );

    let mut receipts = CommandReceipts::default();
    receipts.record_success(KEY, DIGEST, vec![19]).unwrap();
    save(&path, &[1, 2], &receipts).unwrap();
    let saved = fs::read(&path).unwrap();
    let last_receipt_byte = saved.len() - 5;
    for offset in [12, last_receipt_byte, last_receipt_byte + 1] {
        let mut modified = saved.clone();
        modified[offset] ^= 0x01;
        fs::write(&path, &modified).unwrap();
        assert!(matches!(
            load(&path),
            Err(CheckpointError::ChecksumMismatch)
        ));
    }
}

#[test]
fn bounded_reader_rejects_extra_bytes_and_oversized_state() {
    let dir = Scratch::new();
    let path = dir.0.join("checkpoint");
    let oversized_file = fs::File::create(&path).unwrap();
    oversized_file
        .set_len((8 + 4 + STATE_LIMIT + RECEIPT_SNAPSHOT_LIMIT + 4 + 1) as u64)
        .unwrap();
    drop(oversized_file);
    assert!(matches!(load(&path), Err(CheckpointError::TooLarge)));

    let mut oversized_state = b"SMCMIT01".to_vec();
    oversized_state.extend_from_slice(&((STATE_LIMIT + 1) as u32).to_le_bytes());
    fs::write(&path, oversized_state).unwrap();
    assert!(matches!(load(&path), Err(CheckpointError::TooLarge)));
}
