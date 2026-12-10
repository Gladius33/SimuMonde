use std::{
    io::Write,
    process::{Command, Stdio},
};
fn invoke(program: &str) -> std::process::Output {
    invoke_args(program, &["synthetic-reservoir-ramp"])
}

fn invoke_args(program: &str, args: &[&str]) -> std::process::Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin
        .take()
        .unwrap()
        .write_all(program.as_bytes())
        .unwrap();
    c.wait_with_output().unwrap()
}

const EXAMPLE: &str = "simumonde-synthetic-reservoir-ramp-v1\ncircuit\t0\t1\t2\t2\t0\nphase\t500\t2\nphase\t500\t4\nphase\t1000\t0\n";

#[test]
fn authored_synthetic_inlet_uses_actual_prior_ramp_and_reports_mass_balance() {
    let parsed = invoke(EXAMPLE);
    assert!(
        parsed.status.success(),
        "{}",
        String::from_utf8_lossy(&parsed.stderr)
    );
    let out = String::from_utf8(parsed.stdout).unwrap();
    let rows = out
        .lines()
        .skip(2)
        .map(|row| {
            row.split('\t')
                .map(|x| x.parse::<f64>().unwrap())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 3);
    let mut before = 2.0;
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(
            &row[..4],
            &[
                [500.0, 0.0, 2.0, 0.5],
                [1000.0, 2.0, 4.0, 1.5],
                [2000.0, 4.0, 0.0, 2.0]
            ][i]
        );
        assert!((before + row[3] - row[4] - row[5]).abs() < 1e-12);
        before = row[5];
    }
}

#[test]
fn late_malformed_synthetic_ramp_refuses_the_whole_program() {
    let invalid = format!("{EXAMPLE}phase\t1\tNaN\n");
    let result = invoke(&invalid);
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
}

#[test]
fn continuous_observation_keeps_phase_endpoints_and_matches_an_independent_solution() {
    let output = invoke_args(
        EXAMPLE,
        &[
            "synthetic-reservoir-ramp-observe",
            "0,250,500,700,1000,1250,2000",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let samples = String::from_utf8(output.stdout).unwrap();
    let rows: Vec<_> = samples
        .lines()
        .skip(2)
        .map(|row| {
            row.split('\t')
                .map(|x| x.parse::<f64>().unwrap())
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(rows.len(), 7);
    // For dV/dt + V/2 = q0 + kt, V(t) = 2(q0 + kt - 2k)
    // + (V0 - 2(q0 - 2k)) exp(-t/2).
    let exact = |v, q, k, t: f64| {
        2.0 * (q + k * t - 2.0 * k) + (v - 2.0 * (q - 2.0 * k)) * (-t / 2.0).exp()
    };
    let v500 = exact(2.0, 0.0, 4.0, 0.5);
    let v1000 = exact(v500, 2.0, 4.0, 0.5);
    for (row, (time, inlet, volume)) in rows.iter().zip([
        (0.0, 0.0, 2.0),
        (250.0, 1.0, exact(2.0, 0.0, 4.0, 0.25)),
        (500.0, 2.0, v500),
        (700.0, 2.8, exact(v500, 2.0, 4.0, 0.2)),
        (1000.0, 4.0, v1000),
        (1250.0, 3.0, exact(v1000, 4.0, -4.0, 0.25)),
        (2000.0, 0.0, exact(v1000, 4.0, -4.0, 1.0)),
    ]) {
        assert_eq!(row[0], time);
        assert!((row[1] - inlet).abs() < 1e-12);
        assert!((row[2] - volume).abs() < 1e-12);
        assert!((row[3] - volume / 2.0).abs() < 1e-12);
    }
    let trace = String::from_utf8(invoke(EXAMPLE).stdout).unwrap();
    let endpoint_only = String::from_utf8(
        invoke_args(
            EXAMPLE,
            &["synthetic-reservoir-ramp-observe", "500,1000,2000"],
        )
        .stdout,
    )
    .unwrap();
    for (trace_row, observed) in trace.lines().skip(2).zip(endpoint_only.lines().skip(2)) {
        let t: Vec<_> = trace_row.split('\t').collect();
        let o: Vec<_> = observed.split('\t').collect();
        assert_eq!(o, [t[0], t[2], t[5], t[6]]);
        assert!(samples.lines().any(|row| row == observed));
    }
}

#[test]
fn invalid_observation_grid_refuses_the_whole_report() {
    for grid in ["", "0,0", "999,100", "500,2001", "+0", "00", "0,"] {
        let result = invoke_args(EXAMPLE, &["synthetic-reservoir-ramp-observe", grid]);
        assert!(!result.status.success(), "accepted {grid:?}");
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn ramp_phase_splits_are_exact_and_do_not_repeat_prior_rows() {
    use simumonde_medical::arterial_ramp_program::{run, run_split};
    let whole = run(EXAMPLE.as_bytes()).unwrap();
    for split in [1, 2] {
        let (prefix, suffix) = run_split(EXAMPLE.as_bytes(), split).unwrap();
        assert_eq!(prefix.lines().skip(2).count(), split);
        assert!(whole.starts_with(&prefix));
        assert_eq!(
            whole.lines().skip(2 + split).collect::<Vec<_>>(),
            suffix.lines().skip(2).collect::<Vec<_>>()
        );
    }
    for bad in [0, 3, 4, usize::MAX] {
        assert!(run_split(EXAMPLE.as_bytes(), bad).is_err());
    }
}

#[test]
fn ramp_checkpoint_requires_original_source_and_exact_boundary() {
    use simumonde_medical::arterial_ramp_program::{resume, run_split, save};
    let root = std::env::temp_dir().join(format!("simumonde-ramp-api-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("ramp.bin");
    let source = EXAMPLE.as_bytes();
    let (prefix, suffix) = run_split(source, 1).unwrap();
    assert!(save(source, 0, &path).is_err());
    assert!(!path.exists());
    assert_eq!(save(source, 1, &path).unwrap(), prefix);
    let bytes = std::fs::read(&path).unwrap();
    assert!(save(source, 2, &path).is_err());
    assert_eq!(resume(source, &path).unwrap(), suffix);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let equivalent = EXAMPLE.replace("phase\t500\t2", "phase\t500\t2.0");
    assert!(resume(equivalent.as_bytes(), &path).is_err());
    for offset in [0, 8, 10, 18, bytes.len() - 1] {
        let mut corrupted = bytes.clone();
        corrupted[offset] ^= 1;
        std::fs::write(&path, corrupted).unwrap();
        assert!(resume(source, &path).is_err(), "offset {offset}");
    }
    std::fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
    assert!(resume(source, &path).is_err());
    std::fs::remove_dir_all(&root).unwrap();
}
