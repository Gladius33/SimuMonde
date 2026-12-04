use simumonde_medical::{
    coupled_passive::CoupledPassive, passive_checkpoint::PASSIVE_CHECKPOINT_LEN,
};
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

static NONCE: AtomicU64 = AtomicU64::new(0);

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        loop {
            let nonce = NONCE.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "simumonde passive restart {} {nonce}",
                std::process::id()
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("cannot create test directory: {error}"),
            }
        }
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(directory: &Path, args: &[&OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .current_dir(directory)
        .args(args)
        .output()
        .unwrap()
}

fn successful(output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "status: {}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    output.stdout
}

fn rejected(output: Output) {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty(), "failed command emitted stdout");
    assert!(
        !output.stderr.is_empty(),
        "failed command had no diagnostic"
    );
}

#[test]
fn fresh_process_resumes_exact_uninterrupted_suffix_after_each_prefix() {
    let dir = TestDirectory::new();
    let dir = dir.path();
    let complete = successful(run(dir, &[OsStr::new("passive-scenario")]));
    let lines: Vec<&[u8]> = complete.split_inclusive(|&byte| byte == b'\n').collect();
    assert_eq!(lines.len(), 8);
    assert!(lines[4].starts_with(b"event\tstep_ms\telapsed_ms\t"));
    for (row, event) in lines[5..].iter().zip([
        &b"equilibrium\t"[..],
        &b"transfer-forward\t"[..],
        &b"transfer-reverse\t"[..],
    ]) {
        assert!(row.starts_with(event));
    }
    for (prefix, argument) in [(1, "1"), (2, "2")] {
        let name = format!("fixture prefix {prefix}.bin");
        let checkpoint = dir.join(name);
        let path = checkpoint.as_os_str();
        let save = successful(run(
            dir,
            &[OsStr::new("passive-save"), OsStr::new(argument), path],
        ));
        assert!(save.is_empty());
        let original = fs::read(&checkpoint).unwrap();
        assert_eq!(original.len(), PASSIVE_CHECKPOINT_LEN);
        let completed = successful(run(dir, &[OsStr::new("passive-prefix"), path]));
        assert_eq!(completed, lines[..5 + prefix].concat());
        assert_eq!(fs::read(&checkpoint).unwrap(), original);
        let expected = [lines[..5].concat(), lines[5 + prefix..].concat()].concat();
        for _ in 0..2 {
            let resumed = successful(run(dir, &[OsStr::new("passive-resume"), path]));
            assert_eq!(resumed, expected, "wrong suffix for prefix {prefix}");
            assert_eq!(fs::read(&checkpoint).unwrap(), original);
        }
    }
}

#[test]
fn failed_commands_leave_checkpoints_and_stdout_untouched() {
    let dir = TestDirectory::new();
    let dir = dir.path();
    let checkpoint = dir.join("existing checkpoint.bin");
    let path = checkpoint.as_os_str();
    let save = OsStr::new("passive-save");
    let resume = OsStr::new("passive-resume");
    assert!(successful(run(dir, &[save, OsStr::new("1"), path])).is_empty());
    let original = fs::read(&checkpoint).unwrap();

    rejected(run(dir, &[save, OsStr::new("2"), path]));
    rejected(run(dir, &[resume, path, OsStr::new("extra")]));
    rejected(run(
        dir,
        &[OsStr::new("passive-prefix"), path, OsStr::new("extra")],
    ));
    assert_eq!(fs::read(&checkpoint).unwrap(), original);

    let absent = dir.join("untouched destination.bin");
    for invalid in ["0", "3", "01", "invalid"] {
        rejected(run(dir, &[save, OsStr::new(invalid), absent.as_os_str()]));
        assert!(!absent.exists());
    }
    rejected(run(
        dir,
        &[
            save,
            OsStr::new("1"),
            absent.as_os_str(),
            OsStr::new("extra"),
        ],
    ));
    rejected(run(dir, &[save, OsStr::new("1")]));
    rejected(run(dir, &[resume]));
    rejected(run(dir, &[resume, absent.as_os_str()]));
    assert!(!absent.exists());

    let mut trailing = original.clone();
    trailing.push(0);
    let mut malformed = original.clone();
    malformed[0] ^= 0xff;
    // The final word is the fluid store, so flipping one byte yields a
    // valid model checkpoint at the proper clock but not the named fixture.
    let mut other_fixture = original.clone();
    let other_len = other_fixture.len();
    other_fixture[other_len - 8] ^= 1;
    assert!(CoupledPassive::decode_checkpoint(&other_fixture).is_ok());
    for (name, data) in [
        ("other fixture", other_fixture.as_slice()),
        ("malformed checkpoint", malformed.as_slice()),
        ("trailing bytes", trailing.as_slice()),
        ("truncated checkpoint", &original[..original.len() - 1]),
    ] {
        let file = dir.join(name);
        fs::write(&file, data).unwrap();
        rejected(run(dir, &[resume, file.as_os_str()]));
        assert_eq!(fs::read(&file).unwrap(), data);
    }
    assert_eq!(fs::read(&checkpoint).unwrap(), original);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 5);
}
