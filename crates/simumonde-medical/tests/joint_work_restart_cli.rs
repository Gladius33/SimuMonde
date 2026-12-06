use std::{
    fs,
    io::Write as _,
    path::PathBuf,
    process::{Command, Output, Stdio},
};

const INPUT: &[u8] = b"p01-reciprocal-program-v1\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n1000\t1\t0\t0\t0\n500\t0.75\t0.15\t-2\t0\n1250\t-0.2\t-0.1\t1\t0\n";

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p =
            std::env::temp_dir().join(format!("simumonde-joint-authoring-{}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(input: &[u8], args: &[&str]) -> Output {
    let mut p = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin.take().unwrap().write_all(input).unwrap();
    p.wait_with_output().unwrap()
}

#[test]
fn separate_process_joint_suffix_equals_full_run_and_checkpoint_is_never_overwritten() {
    let scratch = Scratch::new();
    let full = run(INPUT, &["joint-passive-work-run"]);
    assert!(full.status.success(), "{:?}", full.stderr);
    let st = String::from_utf8(full.stdout).unwrap();
    let expected = st.lines().collect::<Vec<_>>();
    assert_eq!(expected.len(), 6);
    for n in 1..=2 {
        let path = scratch.0.join(format!("checkpoint-{n}"));
        let path = path.to_str().unwrap();
        let ordinal = n.to_string();
        let save = run(INPUT, &["joint-passive-work-save", &ordinal, path]);
        assert!(save.status.success(), "{:?}", save.stderr);
        let before = fs::read(path).unwrap();
        let got = run(INPUT, &["joint-passive-work-resume", path]);
        assert!(got.status.success(), "{:?}", got.stderr);
        let text = String::from_utf8(got.stdout).unwrap();
        let lines = text.lines().collect::<Vec<_>>();
        assert_eq!(&lines[..2], &expected[..2]);
        assert_eq!(&lines[2..], &expected[n + 2..]);
        let second = run(INPUT, &["joint-passive-work-save", &ordinal, path]);
        assert!(!second.status.success() && second.stdout.is_empty());
        let change = String::from_utf8_lossy(INPUT).replace("1000\t1\t", "1000\t1.0\t");
        let lexical = run(change.as_bytes(), &["joint-passive-work-resume", path]);
        assert!(!lexical.status.success() && lexical.stdout.is_empty());
        assert_eq!(fs::read(path).unwrap(), before);
        let forged = scratch.0.join(format!("tampered-{n}"));
        let mut bytes = before;
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&forged, bytes).unwrap();
        let tampered = run(
            INPUT,
            &["joint-passive-work-resume", forged.to_str().unwrap()],
        );
        assert!(!tampered.status.success() && tampered.stdout.is_empty());
    }
}
