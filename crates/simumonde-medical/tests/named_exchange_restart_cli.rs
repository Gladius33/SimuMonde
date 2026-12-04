use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

static NONCE: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        for _ in 0..64 {
            let path = std::env::temp_dir().join(format!(
                "named-exchange-restart-{}-{}",
                std::process::id(),
                NONCE.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(err) => panic!("test directory: {err}"),
            }
        }
        panic!("no available test directory");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str], path: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"));
    command.args(args);
    if let Some(path) = path {
        command.arg(path);
    }
    command.output().unwrap()
}

fn successful(output: Output) -> (String, Vec<String>) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    let mut lines = text.lines();
    let header = lines.by_ref().take(5).collect::<Vec<_>>().join("\n");
    assert!(header.contains("clinical_use=unsupported"));
    (header, lines.map(str::to_owned).collect())
}

#[test]
fn separate_process_restarts_reproduce_exact_full_trace_at_both_splits() {
    let scratch = Scratch::new();
    let (header, continuous) = successful(run(&["named-exchange-run"], None));
    assert_eq!(continuous.len(), 3);
    for split in [1, 2] {
        let path = scratch.0.join(format!("checkpoint {split}.bin"));
        let (prefix_header, mut prefix) = successful(run(
            &["named-exchange-save", &split.to_string()],
            Some(&path),
        ));
        assert_eq!(prefix_header, header);
        assert_eq!(prefix.len(), split);
        let before = fs::read(&path).unwrap();
        let resume = run(&["named-exchange-resume"], Some(&path));
        let (suffix_header, suffix) = successful(resume);
        assert_eq!(suffix_header, header);
        assert_eq!(suffix.len(), 3 - split);
        assert_eq!(fs::read(&path).unwrap(), before);
        prefix.extend(suffix);
        assert_eq!(prefix, continuous);
        let no_clobber = run(&["named-exchange-save", "1"], Some(&path));
        assert!(!no_clobber.status.success() && no_clobber.stdout.is_empty());
        assert_eq!(fs::read(path).unwrap(), before);
    }
}

#[test]
fn syntactically_valid_but_wrong_prefix_is_rejected_without_writing() {
    let scratch = Scratch::new();
    let path = scratch.0.join("wrong prefix.bin");
    successful(run(&["named-exchange-save", "1"], Some(&path)));
    let mut changed = fs::read(&path).unwrap();
    let last = changed.last_mut().unwrap();
    *last ^= 1;
    fs::write(&path, &changed).unwrap();
    let result = run(&["named-exchange-resume"], Some(&path));
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8_lossy(&result.stderr).contains("PrefixMismatch"));
    assert_eq!(fs::read(path).unwrap(), changed);
}
