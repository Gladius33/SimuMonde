use simumonde_core::command_checkpoint::{CommandSession, load};
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const KEY: &str = "rollback-test-0001";
const DIGEST: [u8; 32] = [38; 32];
static NEXT: AtomicU64 = AtomicU64::new(0);

struct PrivateDirectory(PathBuf);

impl PrivateDirectory {
    fn create() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-receipt-case38-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("test directory: {error}"),
            }
        }
    }
}

impl Drop for PrivateDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn archive_case_38_rollback_projection() {
    // Abstract two-column state; the economy still belongs outside the core.
    let directory = PrivateDirectory::create();
    let path = directory.0.join("state.sm");
    let mut session = CommandSession::create_published(&path, vec![7, 0]).unwrap();
    let prior = session.published_v2_bytes().unwrap();
    let attempted = session.submit(KEY, DIGEST, |candidate| {
        candidate.swap(0, 1);
        assert_eq!(candidate, &[0, 7]);
        Err("injected after mutation")
    });
    assert!(matches!(
        attempted,
        Err(CommandError::Apply("injected after mutation"))
    ));
    let unchanged = session.state() == [7, 0];
    assert!(unchanged);
    assert_eq!(session.lookup_receipt(KEY, DIGEST), Ok(None));
    assert_eq!(session.published_v2_bytes().unwrap(), prior);
    assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
    drop(session);

    let mut reopened = CommandSession::open(&path).unwrap();
    assert_eq!(reopened.state(), &[7, 0]);
    assert_eq!(reopened.lookup_receipt(KEY, DIGEST), Ok(None));
    let outcome = reopened.submit(KEY, DIGEST, |candidate| {
        let amount = candidate[0];
        candidate.swap(0, 1);
        Ok::<_, ()>(vec![amount])
    });
    let Ok(CommandOutcome::Applied(receipt)) = outcome else {
        panic!("same key was not applied after rollback");
    };
    assert_eq!(receipt, &[7]);
    let committed = reopened.published_v2_bytes().unwrap();
    assert_ne!(committed, prior);
    drop(reopened);
    let restored = load(&path).unwrap();
    assert_eq!(restored.state, &[0, 7]);
    assert_eq!(restored.receipts.lookup(KEY, DIGEST), Ok(Some(&vec![7])));

    let mut reopened = CommandSession::open(&path).unwrap();
    let replayed = reopened.submit(KEY, DIGEST, |_| -> Result<_, ()> {
        panic!("replaying the successful retry must not run the mutator")
    });
    assert_eq!(replayed.unwrap(), CommandOutcome::Replayed(receipt.clone()));
    assert_eq!(reopened.published_v2_bytes().unwrap(), committed);

    println!("reference-case38-start");
    println!("failure-observed\t{}", attempted.is_err());
    println!("state-restored\t{unchanged}");
    println!("same-key-applied\ttrue");
    println!("result\t{}", receipt[0]);
    println!("reference-case38-end");
}
