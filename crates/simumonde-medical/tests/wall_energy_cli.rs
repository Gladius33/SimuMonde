use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const REQUEST: &str = concat!(
    "p01-wall-energy-program-v1\n",
    "wall\t1\t1\t1\t1\t2\t0\t0\t0\t0\n",
    "duration_ms\tairway_cmh2o\tmuscle_cmh2o\n",
    "1000\t3\t0\n",
    "1000\t0\t0\n",
);

fn run(input: &str, extra: &[&str]) -> Output {
    let mut p = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("wall-energy-run")
        .args(extra)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut handle = p.stdin.take().unwrap();
    let write = handle.write_all(input.as_bytes());
    drop(handle);
    if extra.is_empty() {
        write.unwrap();
    }
    p.wait_with_output().unwrap()
}

#[test]
fn authored_wall_work_is_rendered_separately_and_repeats_byte_for_byte() {
    let r = run(REQUEST, &[]);
    assert!(r.status.success(), "{:?}", r.stderr);
    assert!(r.stderr.is_empty());
    assert_eq!(r.stdout, run(REQUEST, &[]).stdout);
    let s = String::from_utf8(r.stdout).unwrap();
    let lines = s.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 5);
    assert_eq!(
        lines[0],
        "simumonde-wall-energy-ledger-v1\theld-air-wall-only\tcmH2O*L\tnot-clinical"
    );
    assert_eq!(lines[4], "complete\t2");
    let phase_values = |line: &str| {
        line.split('\t')
            .map(|w| w.parse::<f64>().unwrap())
            .collect::<Vec<_>>()
    };
    for (got, expected) in lines[2..4].iter().map(|x| phase_values(x)).zip([
        [1000., 1., 1., 0., 2., 2., 6., 2., 2.],
        [
            2000.,
            1. / 3.,
            1. / 3.,
            2.,
            2. / 9.,
            -16. / 9.,
            0.,
            8. / 9.,
            8. / 9.,
        ],
    ]) {
        assert_eq!(got.len(), 11);
        for (&x, y) in got.iter().zip(expected) {
            assert!((x - y).abs() <= 2e-14, "{x} vs {y}");
        }
        assert!(got[9].abs() <= got[10]);
    }
}

#[test]
fn no_stdout_on_late_unverified_or_invalid_wall_phase() {
    for input in [
        format!("{REQUEST}1000\t1e13\t0\n"),
        format!("{REQUEST}1000\tNaN\t0\n"),
    ] {
        let r = run(&input, &[]);
        assert!(!r.status.success() && r.stdout.is_empty());
        assert!(String::from_utf8(r.stderr).unwrap().contains("line: 6"));
    }
    let r = run("", &["unexpected"]);
    assert!(!r.status.success() && r.stdout.is_empty());
}

#[test]
fn reciprocal_passive_fixture_discloses_the_nonzero_sampled_interface_defect() {
    let binary = env!("CARGO_BIN_EXE_simumonde-medical");
    let fixture = || {
        Command::new(binary)
            .arg("reciprocal-passive-work-fixture")
            .output()
            .unwrap()
    };
    let result = fixture();
    assert!(result.status.success(), "{:?}", result.stderr);
    assert!(result.stderr.is_empty());
    assert_eq!(result.stdout, fixture().stdout);
    let text = String::from_utf8(result.stdout).unwrap();
    let rows = text.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 6);
    assert_eq!(
        rows[0],
        "simumonde-sampled-passive-work-v1\tmedical-use-unsupported\tnot-conservation"
    );
    assert_eq!(rows[5], "complete\t3");
    let mut last_occupancy = 0.0;
    let mut previous_a = 120.0;
    for (line, (clock, muscle)) in
        rows[2..5]
            .iter()
            .zip([(1000.0, 0.0), (1500.0, 0.15), (2750.0, -0.1)])
    {
        let cols = line
            .split('\t')
            .map(|s| s.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(cols.len(), 15);
        assert!(cols.iter().all(|v| v.is_finite()));
        assert_eq!(cols[0], clock);
        assert!((cols[1] + cols[2] - 200.0).abs() <= 1e-12);
        assert_eq!(cols[3], last_occupancy);
        last_occupancy = cols[4];
        assert!((cols[6] + cols[7] - cols[8]).abs() <= 1e-14);
        assert!(cols[8].abs() > 1e-8);
        assert!((cols[9] + cols[8] - cols[10] - cols[11]).abs() <= cols[13]);
        assert!(cols[12].abs() <= cols[13]);
        let expected_muscle = (previous_a - cols[1]) * muscle * 98.0665 * 1e-6;
        assert!((cols[14] - expected_muscle).abs() <= 1e-15);
        previous_a = cols[1];
    }
    let unexpected = Command::new(binary)
        .args(["reciprocal-passive-work-fixture", "unexpected"])
        .output()
        .unwrap();
    assert!(!unexpected.status.success() && unexpected.stdout.is_empty());
}

#[test]
fn joint_reference_fixture_discloses_distinct_trajectories_and_uncorrected_work_closure() {
    let binary = env!("CARGO_BIN_EXE_simumonde-medical");
    let run = || {
        Command::new(binary)
            .arg("joint-passive-reference-fixture")
            .output()
            .unwrap()
    };
    let result = run();
    assert!(result.status.success(), "{:?}", result.stderr);
    assert!(result.stderr.is_empty());
    assert_eq!(result.stdout, run().stdout);
    let text = String::from_utf8(result.stdout).unwrap();
    let rows = text.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 6);
    assert_eq!(
        rows[0],
        "simumonde-joint-passive-reference-v1\tdiscrete-closure-only\tmedical-use-unsupported"
    );
    assert_eq!(rows[5], "complete\t3");
    for (line, clock) in rows[2..5].iter().zip([1000.0, 1500.0, 2750.0]) {
        let v = line
            .split('\t')
            .map(|s| s.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(v.len(), 13);
        assert!(v.iter().all(|v| v.is_finite()));
        assert_eq!(v[0], clock);
        assert!((v[3] + v[4] - 200.0).abs() <= 1e-12);
        assert!((v[3] - v[5]).abs() > 0.01);
        assert!(v[8] >= 0.0 && v[9] >= 0.0);
        assert!((v[6] - v[7] - v[8] - v[9]).abs() <= v[11]);
        assert!(v[10].abs() <= v[11]);
        assert!(v[12].abs() > 1e-8);
    }
    let unexpected = Command::new(binary)
        .args(["joint-passive-reference-fixture", "unexpected"])
        .output()
        .unwrap();
    assert!(!unexpected.status.success() && unexpected.stdout.is_empty());
}
