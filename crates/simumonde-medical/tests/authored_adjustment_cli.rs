use std::io::Write;
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = concat!(
    "p01-boundary-program-v1\nduration_ms\tairway_cmh2o\tinflow_ml_per_s\n",
    "1000\t0\t5.545177444479562\n1000\t-0.5\t5.545177444479562\n",
    "1000\t0.5\t5.545177444479562\n"
);
const INFLOW: &str = "5.545177444479562";

fn adjust(time: &str, pressure: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(["authored-adjust", time, pressure, INFLOW])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(PROGRAM.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn one_adjustment_changes_only_its_command_then_actual_later_state() {
    let result = adjust("1000", "0");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, adjust("1000", "0").stdout);
    let s = String::from_utf8(result.stdout).unwrap();
    let lines = s.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 11);
    assert_eq!(
        lines[4..7],
        [
            "changed_start_ms=1000",
            "changed_index=1",
            "first_divergence_index=1"
        ]
    );
    let rows = lines[8..]
        .iter()
        .map(|row| row.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(
        &rows[0][2..],
        ["none", "0", "0", INFLOW, INFLOW, "0", "0", "100", "100"]
    );
    assert_eq!(
        &rows[1][2..],
        [
            "selected", "-0.5", "0", INFLOW, INFLOW, "-0.25", "0", "100", "100"
        ]
    );
    assert_eq!(&rows[2][2..5], ["none", "0.5", "0.5"]);
    assert_ne!(rows[2][7], rows[2][8]);
    assert_eq!(&rows[2][9..], ["100", "100"]);
}

#[test]
fn a_noop_is_visible_but_no_state_diverges() {
    let result = adjust("1000", "-0.5");
    assert!(result.status.success());
    let s = String::from_utf8(result.stdout).unwrap();
    assert!(s.contains("changed_index=1\nfirst_divergence_index=none\n"));
}

#[test]
fn midpoint_endpoint_and_impossible_model_drive_return_no_trace() {
    for (time, pressure) in [("1500", "0"), ("3000", "0"), ("1000", "-100")] {
        let result = adjust(time, pressure);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(!result.stderr.is_empty());
    }
}
