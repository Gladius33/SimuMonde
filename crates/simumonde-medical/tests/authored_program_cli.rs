use std::io::Write;
use std::process::{Command, Output, Stdio};

const HEADER: &str = "p01-boundary-program-v1\nduration_ms\tairway_cmh2o\tinflow_ml_per_s\n";
const INPUT: &str =
    "1000\t0\t5.545177444479562\n1000\t-0.5\t5.545177444479562\n1000\t0.5\t5.545177444479562\n";

fn authored(source: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("authored-run")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(source).unwrap();
    drop(input);
    child.wait_with_output().unwrap()
}

#[test]
fn authored_boundaries_compute_real_changes_with_exact_accounting() {
    let program = format!("{HEADER}{INPUT}");
    let result = authored(program.as_bytes());
    assert!(result.status.success(), "{:?}", result.stderr);
    assert_eq!(result.stdout, authored(program.as_bytes()).stdout);
    let output = String::from_utf8(result.stdout).unwrap();
    let lines = output.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 8);
    assert_eq!(
        &lines[..4],
        &[
            "schema=1",
            "fixture=authored-boundary",
            "intended_use=fictional-simulation",
            "subject=sim-adult-demo-01",
        ]
    );
    let columns = lines[4].split('\t').collect::<Vec<_>>();
    assert_eq!(columns[10], "transfer_direction");
    for (line, expected) in lines[5..].iter().zip([
        ("0", "1000", "none", "0", "50", "50"),
        ("1", "2000", "air-to-fluid", "4", "46", "54"),
        ("2", "3000", "fluid-to-air", "4", "50", "50"),
    ]) {
        let c = line.split('\t').collect::<Vec<_>>();
        assert_eq!((c[0], c[2], c[10], c[11], c[12], c[13]), expected);
        assert_eq!(c[14], "100");
    }

    let alternate = format!("{HEADER}1000\t0\t5.545177444479562\n500\t0\t5.545177444479562\n");
    let other = authored(alternate.as_bytes());
    assert!(other.status.success());
    let last = String::from_utf8(other.stdout).unwrap();
    let fields = last.lines().last().unwrap().split('\t').collect::<Vec<_>>();
    assert_eq!((fields[2], fields[10], fields[12]), ("1500", "none", "50"));
}

#[test]
fn late_parse_failure_is_nonzero_and_never_emits_a_partial_trace() {
    for late in ["1000\tNaN\t0\n", "60001\t0\t0\n", "5\t0\t0\textra\n"] {
        let program = format!("{HEADER}{INPUT}{late}");
        let result = authored(program.as_bytes());
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(!result.stderr.is_empty());
    }
}

#[test]
fn validly_formatted_late_model_failure_never_emits_a_partial_trace() {
    let program = format!("{HEADER}{INPUT}1000\t-100\t0\n");
    let result = authored(program.as_bytes());
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    let diagnostic = String::from_utf8(result.stderr).unwrap();
    assert!(diagnostic.contains("unable to run synthetic boundary program"));
}
