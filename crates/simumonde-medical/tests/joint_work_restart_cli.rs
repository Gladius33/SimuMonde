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
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!(
            "simumonde-joint-authoring-{}-{seq}",
            std::process::id()
        ));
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

#[test]
fn joint_comparison_matches_separate_process_outputs_and_never_touches_inputs() {
    let dir = Scratch::new();
    let checkpoint = dir.0.join("state");
    let checkpoint = checkpoint.to_str().unwrap();
    let other = dir.0.join("alternate.tsv");
    let alternate = String::from_utf8_lossy(INPUT).replace("500\t0.75\t", "500\t0.55\t");
    fs::write(&other, &alternate).unwrap();
    assert!(
        run(INPUT, &["joint-passive-work-save", "1", checkpoint])
            .status
            .success()
    );
    let saved_state = fs::read(checkpoint).unwrap();
    let b = run(INPUT, &["joint-passive-work-run"]);
    let a = run(alternate.as_bytes(), &["joint-passive-work-run"]);
    let result = run(
        INPUT,
        &[
            "joint-passive-work-compare",
            checkpoint,
            other.to_str().unwrap(),
        ],
    );
    assert!(b.status.success() && a.status.success() && result.status.success());
    let base_text = String::from_utf8(b.stdout).unwrap();
    let alt_text = String::from_utf8(a.stdout).unwrap();
    let compared = String::from_utf8(result.stdout).unwrap();
    let base = base_text.lines().collect::<Vec<_>>();
    let alt = alt_text.lines().collect::<Vec<_>>();
    let out = compared.lines().collect::<Vec<_>>();
    assert_eq!(out.len(), 6);
    assert_eq!(out[1], "fork_elapsed_ms\t1000");
    assert_eq!(out[5], "complete");
    let fields = |s: &str| {
        s.split('\t')
            .map(|x| x.parse::<f64>().unwrap())
            .collect::<Vec<_>>()
    };
    for j in 3..5 {
        let v = fields(out[j]);
        let b = fields(base[j]);
        let a = fields(alt[j]);
        assert_eq!(v[0], b[0]);
        assert_eq!(v[0], a[0]);
        for (start, col) in [(1, 3), (4, 5), (7, 7)] {
            assert_eq!(v[start], b[col]);
            assert_eq!(v[start + 1], a[col]);
            assert_eq!(v[start + 2], a[col] - b[col]);
        }
    }
    assert_eq!(fs::read(checkpoint).unwrap(), saved_state);
    assert_eq!(fs::read(&other).unwrap(), alternate.as_bytes());
}

#[test]
fn mismatched_prefix_grid_and_late_error_emit_no_comparison_stdout() {
    let dir = Scratch::new();
    let checkpoint = dir.0.join("state");
    let checkpoint = checkpoint.to_str().unwrap();
    let other = dir.0.join("alternate.tsv");
    assert!(
        run(INPUT, &["joint-passive-work-save", "1", checkpoint])
            .status
            .success()
    );
    for (from, to, error) in [
        ("1000\t1\t", "1000\t0.9\t", "ChangedPrefix"),
        ("500\t0.75\t", "501\t0.75\t", "ChangedGrid"),
        ("1250\t-0.2\t", "1250\t1e13\t", "Alternate"),
    ] {
        fs::write(&other, String::from_utf8_lossy(INPUT).replace(from, to)).unwrap();
        let p = run(
            INPUT,
            &[
                "joint-passive-work-compare",
                checkpoint,
                other.to_str().unwrap(),
            ],
        );
        assert!(!p.status.success() && p.stdout.is_empty());
        assert!(String::from_utf8(p.stderr).unwrap().contains(error));
    }
}

const CONFIG: &[u8] = b"simumonde-joint-setup-v1\nwall-cmH2O-L\t1\t1.5\t2\t3\t2\t-0\t0.25\nliquid-Pa-mL\t600\t400\t3\t4\t0.5\t650\n";

#[test]
fn explicit_installed_setup_is_bound_into_recovery_and_paired_comparison() {
    let dir = Scratch::new();
    let setup = dir.0.join("setup.tsv");
    let other = dir.0.join("alternate.tsv");
    let checkpoint = dir.0.join("state");
    let setup = setup.to_str().unwrap();
    let other = other.to_str().unwrap();
    let checkpoint = checkpoint.to_str().unwrap();
    fs::write(setup, CONFIG).unwrap();
    fs::write(
        other,
        String::from_utf8_lossy(INPUT).replace("500\t0.75\t", "500\t0.55\t"),
    )
    .unwrap();
    let full = run(INPUT, &["joint-passive-work-run", "--setup", setup]);
    let default = run(INPUT, &["joint-passive-work-run"]);
    assert!(full.status.success(), "{:?}", full.stderr);
    assert!(default.status.success() && default.stdout != full.stdout);
    assert!(
        run(
            INPUT,
            &["joint-passive-work-save", "1", checkpoint, "--setup", setup]
        )
        .status
        .success()
    );
    let saved = fs::read(checkpoint).unwrap();
    let resume = run(
        INPUT,
        &["joint-passive-work-resume", checkpoint, "--setup", setup],
    );
    assert!(resume.status.success());
    let rows = String::from_utf8(full.stdout).unwrap();
    let got = String::from_utf8(resume.stdout).unwrap();
    let original = rows.lines().collect::<Vec<_>>();
    let continued = got.lines().collect::<Vec<_>>();
    assert_eq!(&continued[..2], &original[..2]);
    assert_eq!(&continued[2..], &original[3..]);
    assert!(
        run(
            INPUT,
            &[
                "joint-passive-work-compare",
                checkpoint,
                other,
                "--setup",
                setup
            ]
        )
        .status
        .success()
    );
    let wrong = run(INPUT, &["joint-passive-work-resume", checkpoint]);
    assert!(!wrong.status.success() && wrong.stdout.is_empty());
    assert!(
        String::from_utf8(wrong.stderr)
            .unwrap()
            .contains("InitialMismatch")
    );
    fs::write(
        setup,
        String::from_utf8_lossy(CONFIG).replace("\t600\t400", "\t590\t410"),
    )
    .unwrap();
    let wrong = run(
        INPUT,
        &[
            "joint-passive-work-compare",
            checkpoint,
            other,
            "--setup",
            setup,
        ],
    );
    assert!(!wrong.status.success() && wrong.stdout.is_empty());
    assert!(
        String::from_utf8(wrong.stderr)
            .unwrap()
            .contains("InitialMismatch")
    );
    assert_eq!(fs::read(checkpoint).unwrap(), saved);
}

#[test]
fn unavailable_or_invalid_explicit_setup_does_not_fall_back_or_create_a_record() {
    let dir = Scratch::new();
    let bad = dir.0.join("bad.tsv");
    let missing = dir.0.join("missing.tsv");
    let checkpoint = dir.0.join("state");
    let program = dir.0.join("program.tsv");
    fs::write(&program, INPUT).unwrap();
    fs::write(
        &bad,
        String::from_utf8_lossy(CONFIG).replace("liquid-Pa-mL", "liquid-cmH2O-L"),
    )
    .unwrap();
    for path in [&bad, &missing] {
        // Setup preflight can exit without reading stdin. A regular file
        // supplies valid input without racing a write to a closed pipe.
        let p = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
            .args([
                "joint-passive-work-save",
                "1",
                checkpoint.to_str().unwrap(),
                "--setup",
                path.to_str().unwrap(),
            ])
            .stdin(Stdio::from(fs::File::open(&program).unwrap()))
            .output()
            .unwrap();
        assert!(!p.status.success() && p.stdout.is_empty());
        assert!(
            String::from_utf8(p.stderr)
                .unwrap()
                .contains("invalid mechanical joint setup")
        );
        assert!(!checkpoint.exists());
    }
}

#[test]
fn joint_common_endpoints_compare_independent_grids_without_interpolating_or_shortening() {
    let dir = Scratch::new();
    let checkpoint = dir.0.join("common-state");
    let checkpoint = checkpoint.to_str().unwrap();
    let other = dir.0.join("common-alternate.tsv");
    let name = other.to_str().unwrap();
    let alternate = String::from_utf8_lossy(INPUT)
        .replace(
            "500\t0.75\t0.15\t-2\t0\n",
            "200\t0.55\t0.15\t-2\t0\n300\t0.80\t0.15\t-2\t0\n",
        )
        .replace(
            "1250\t-0.2\t-0.1\t1\t0\n",
            "300\t-0.2\t-0.1\t1\t0\n950\t-0.1\t-0.1\t1\t0\n",
        );
    fs::write(&other, &alternate).unwrap();
    assert!(
        run(INPUT, &["joint-passive-work-save", "1", checkpoint])
            .status
            .success()
    );
    let saved = fs::read(checkpoint).unwrap();

    let separate = |input| {
        let out = run(input, &["joint-passive-work-run"]);
        assert!(out.status.success(), "{:?}", out.stderr);
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .skip(3)
            .take_while(|line| *line != "complete")
            .map(|line| {
                line.split('\t')
                    .map(|x| x.parse::<f64>().unwrap())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let expected = [separate(INPUT), separate(alternate.as_bytes())];
    let command = ["joint-passive-work-compare-common", checkpoint, name];
    let actual = run(INPUT, &command);
    assert!(actual.status.success(), "{:?}", actual.stderr);
    assert_eq!(actual.stdout, run(INPUT, &command).stdout);
    let output = String::from_utf8(actual.stdout).unwrap();
    let rows = output.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 7);
    assert_eq!(
        rows[0],
        "simumonde-joint-common-boundaries-v1\texact-endpoints-only\tnot-clinical"
    );
    assert_eq!(rows[1], "fork_elapsed_ms\t1000");
    assert_eq!(rows[2], "unpaired_endpoints\t0\t2");
    assert_eq!(rows[6], "complete");
    for (row, (time, counts)) in rows[4..6].iter().zip([(1500., [1, 2]), (2750., [2, 4])]) {
        let columns = row
            .split('\t')
            .map(|f| f.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(&columns[..3], &[time, counts[0] as f64, counts[1] as f64]);
        for i in 0..2 {
            let own = &expected[i][..counts[i]];
            assert_eq!(own.last().unwrap()[0], time);
            assert_eq!(columns[3 + i], own.last().unwrap()[3]);
            for (dst, src) in [(5, 5), (7, 7), (9, 8)] {
                assert_eq!(columns[dst + i], own.iter().map(|r| r[src]).sum::<f64>());
            }
        }
    }
    assert_eq!(fs::read(&other).unwrap(), alternate.as_bytes());
    assert_eq!(fs::read(checkpoint).unwrap(), saved);
    let strict = run(INPUT, &["joint-passive-work-compare", checkpoint, name]);
    assert!(!strict.status.success() && strict.stdout.is_empty());

    for (changed, error) in [
        (
            alternate.replace("950\t-0.1", "951\t-0.1"),
            "DifferentHorizon",
        ),
        (
            alternate.replace("1000\t1\t", "1000\t0.9\t"),
            "ChangedPrefix",
        ),
        (alternate.replace("950\t-0.1", "950\t1e13"), "Alternate"),
    ] {
        fs::write(&other, &changed).unwrap();
        let refused = run(INPUT, &command);
        assert!(!refused.status.success() && refused.stdout.is_empty());
        assert!(String::from_utf8_lossy(&refused.stderr).contains(error));
        assert_eq!(fs::read(&other).unwrap(), changed.as_bytes());
        assert_eq!(fs::read(checkpoint).unwrap(), saved);
    }
}
