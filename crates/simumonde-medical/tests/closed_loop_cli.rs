use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn native_closed_loop_applies_two_distinct_commands_in_order() {
    let output = run(&[
        "closed-loop-run",
        "0",
        "80",
        "1000",
        "0.6931471805599453",
        "0",
        "1000",
        "0",
        "0.6931471805599453",
    ]);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(
        &rows[..6],
        [
            "schema=1",
            "model=closed-liquid-loop",
            "intended_use=fictional-simulation",
            "clinical_use=unsupported",
            "units=arbitrary",
            "elapsed_ms\tamount_a\tamount_b",
        ]
    );
    assert_eq!(rows.len(), 9);
    for (row, (time, a, b)) in
        rows[6..]
            .iter()
            .zip([("0", 0.0, 80.0), ("1000", 40.0, 40.0), ("2000", 20.0, 60.0)])
    {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[0], time);
        for (field, expected) in [(fields[1], a), (fields[2], b)] {
            let got = field.parse::<f64>().unwrap();
            assert!((got - expected).abs() <= 1e-12);
        }
    }
}

#[test]
fn native_closed_loop_rejects_late_failure_without_partial_trace() {
    for args in [
        &["closed-loop-run", "1", "2"][..],
        &[
            "closed-loop-run",
            "1",
            "2",
            "1000",
            "0.4",
            "0.2",
            "1000",
            "0.4",
            "NaN",
        ],
        &[
            "closed-loop-run",
            "1",
            "2",
            "1000",
            "0.4",
            "0.2",
            "86400000",
            "0",
            "0",
        ],
        &[
            "closed-loop-run",
            "1",
            "2",
            "1000",
            "0.4",
            "0.2",
            "1000",
            "0.4",
        ],
    ] {
        let output = run(args);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}
