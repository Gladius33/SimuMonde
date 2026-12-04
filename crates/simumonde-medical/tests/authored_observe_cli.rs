use std::io::Write;
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = concat!(
    "p01-boundary-program-v1\nduration_ms\tairway_cmh2o\tinflow_ml_per_s\n",
    "1000\t0\t5.545177444479562\n1000\t-0.5\t5.545177444479562\n",
    "1000\t0.5\t5.545177444479562\n"
);

fn sample(period: &str, channel: &str, input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(["authored-observe", period, channel])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // An invalid command-line channel or period can exit before reading stdin.
    if !input.is_empty() {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

#[test]
fn sampling_distinguishes_no_source_from_the_latest_committed_model_reading() {
    let result = sample("500", "air-alveolar-pressure", PROGRAM);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        sample("500", "air-alveolar-pressure", PROGRAM).stdout
    );
    let output = String::from_utf8(result.stdout).unwrap();
    let rows = output
        .lines()
        .skip(7)
        .map(|row| row.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    for (row, (time, source, status, value)) in rows.iter().zip([
        ("500", "", "no-source", None),
        ("1000", "1000", "available", Some(0.0)),
        ("1500", "1000", "available", Some(0.0)),
        ("2000", "2000", "available", Some(-0.25)),
        ("2500", "2000", "available", Some(-0.25)),
        ("3000", "3000", "available", Some(0.125)),
    ]) {
        assert_eq!(row[..3], [time, source, status]);
        match value {
            Some(expected) => {
                let actual = row[3].parse::<f64>().unwrap();
                assert!((actual - expected).abs() <= 1e-12);
            }
            None => assert_eq!(row[3], ""),
        }
    }
    assert_eq!(rows.len(), 6);
}

#[test]
fn absent_oxygen_measurement_is_never_zero_or_a_hidden_inventory() {
    let result = sample("1000", "oxygen-saturation", PROGRAM);
    assert!(result.status.success());
    let output = String::from_utf8(result.stdout).unwrap();
    assert!(output.contains("channel=oxygen-saturation\nunit=%\n"));
    assert_eq!(
        output.lines().skip(7).collect::<Vec<_>>(),
        [
            "1000\t1000\tunavailable\t",
            "2000\t2000\tunavailable\t",
            "3000\t3000\tunavailable\t",
        ]
    );
}

#[test]
fn invalid_cli_or_excessive_cadence_rejects_without_output() {
    for result in [
        sample("0", "air-alveolar-pressure", ""),
        sample("10", "unsupported-field", ""),
        sample("1", "air-alveolar-pressure", PROGRAM),
    ] {
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
}
