use std::{
    io::Write,
    process::{Command, Stdio},
};
fn invoke(program: &str) -> std::process::Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("synthetic-reservoir-ramp")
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
