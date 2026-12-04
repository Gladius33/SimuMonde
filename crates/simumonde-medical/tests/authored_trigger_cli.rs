use std::io::Write;
use std::process::{Command, Output, Stdio};

const HEADER: &str = "p01-boundary-program-v1\nduration_ms\tairway_cmh2o\tinflow_ml_per_s\n";
const PROGRAM: &str = concat!(
    "1000\t0\t5.545177444479562\n1000\t-0.5\t5.545177444479562\n",
    "1000\t0.5\t5.545177444479562\n"
);

fn run(threshold: &str, data: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(["authored-trigger", threshold])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(data) = data {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(format!("{HEADER}{data}").as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

fn trace(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn selects_the_next_command_from_a_committed_prior_reading() {
    let expected = concat!(
        "schema=1\nfixture=authored-trigger\nintended_use=fictional-simulation\n",
        "threshold_cmh2o=0.1\ntrigger=selected\nsource_ms=2000\nobserved_cmh2o=-0.25\n",
        "selected_next_index=2\ncommand_changed=true\nfirst_divergence_index=2\n"
    );
    assert_eq!(trace(run("0.1", Some(PROGRAM))), expected);
    assert_eq!(trace(run("0.1", Some(PROGRAM))), expected);
}

#[test]
fn no_crossing_or_a_crossing_at_the_final_frontier_is_not_an_action() {
    let last =
        "1000\t0\t5.545177444479562\n1000\t0\t5.545177444479562\n1000\t0.5\t5.545177444479562\n";
    for (threshold, input) in [("0.5", PROGRAM), ("0.1", last)] {
        let s = trace(run(threshold, Some(input)));
        assert!(s.ends_with("\ntrigger=none\n"));
        assert!(!s.contains("selected_next_index"));
    }
    let invalid = run("NaN", None);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
}
