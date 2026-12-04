use std::{collections::BTreeMap, process::Command};

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn native_cli_exposes_fictional_transport_in_either_direction() {
    let numeric = |amounts: [&str; 3]| {
        let duration = "1000";
        let output = run(&[
            "passive-three-store",
            duration,
            "0.6931471805599453",
            amounts[0],
            amounts[1],
            amounts[2],
        ]);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let stdout = String::from_utf8(output.stdout).unwrap();
        let fields = stdout
            .lines()
            .map(|line| line.split_once('=').unwrap())
            .collect::<BTreeMap<_, _>>();
        assert_eq!(fields.len(), 9);
        assert_eq!(fields["model"], "passive-three-store");
        assert_eq!(fields["clinical_use"], "unsupported");
        assert_eq!(fields["units"], "arbitrary");
        assert_eq!(fields["duration_ms"], duration);
        ["left", "center", "right"].map(|field| fields[field].parse::<f64>().unwrap())
    };
    let results = [
        (numeric(["48", "0", "0"]), [29.0, 14.0, 5.0]),
        (numeric(["0", "0", "48"]), [5.0, 14.0, 29.0]),
    ];
    for (actual, expected) in results {
        for (got, want) in actual.into_iter().zip(expected) {
            assert!((got - want).abs() <= 1e-12, "{got} vs {want}");
        }
    }
}

#[test]
fn invalid_arguments_produce_no_observations() {
    for args in [
        &["passive-three-store", "0", "0.5", "1", "2", "3"][..],
        &["passive-three-store", "1000", "NaN", "1", "2", "3"],
        &["passive-three-store", "1000", "0.5", "1", "-2", "3"],
        &["passive-three-store", "1000", "0.5", "1", "2", "3", "extra"],
    ] {
        let output = run(args);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}
