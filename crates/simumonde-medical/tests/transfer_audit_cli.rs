use std::process::Command;

#[test]
fn emits_versioned_units_and_six_reproducible_audit_rows() {
    let execute = || {
        Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
            .arg("transfer-audit")
            .output()
            .unwrap()
    };
    let actual = execute();
    assert!(actual.status.success());
    assert!(actual.stderr.is_empty());
    let repeat = execute();
    assert!(repeat.status.success());
    assert_eq!(repeat.stdout, actual.stdout);

    let output = std::str::from_utf8(&actual.stdout).unwrap();
    let lines: Vec<_> = output.lines().collect();
    assert!(output.ends_with('\n'));
    assert_eq!(lines.len(), 11);
    assert_eq!(
        &lines[..5],
        [
            "schema=1",
            "fixture=transfer-audit",
            "intended_use=fictional-simulation",
            "scope=fixed-volume-integer-rounding",
            "partitions\tstep_ms\tfinal_air_nmol\tanalytical_air_nmol\terror_nmol\tbound_nmol"
        ]
    );
    for (&line, expected_partitions) in lines[5..].iter().zip([1, 2, 4, 8, 20, 40]) {
        let row: Vec<_> = line.split('\t').collect();
        assert_eq!(row.len(), 6);
        let partitions = row[0].parse::<u64>().unwrap();
        let step_ms = row[1].parse::<u64>().unwrap();
        let final_air = row[2].parse::<u64>().unwrap();
        let analytical_air = row[3].parse::<f64>().unwrap();
        let error = row[4].parse::<f64>().unwrap();
        let bound = row[5].parse::<f64>().unwrap();
        assert_eq!(partitions, expected_partitions);
        assert_eq!(partitions * step_ms, 4000);
        assert_eq!(analytical_air, 67_984.937_5);
        assert_eq!(error, final_air as f64 - analytical_air);
        assert_eq!(bound, partitions as f64);
        assert!((0.0..bound).contains(&error));
    }
}

#[test]
fn rejects_arguments_with_usage_and_no_audit_rows() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(["transfer-audit", "unexpected"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(
        std::str::from_utf8(&output.stderr)
            .unwrap()
            .contains("transfer-audit")
    );
}
