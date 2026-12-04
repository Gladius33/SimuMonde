use std::{f64::consts::LN_2, process::Command};

#[test]
fn periodic_storage_and_boundary_jump_come_from_the_real_cli() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("arterial-rcr-cycle")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 8);
    assert_eq!(
        &rows[..4],
        [
            "schema=1",
            "model=arterial-rcr-cycle",
            "intended_use=fictional-simulation",
            "clinical_use=unsupported",
        ]
    );
    let initial: f64 = rows[4]
        .strip_prefix("initial_volume_ml=")
        .unwrap()
        .parse()
        .unwrap();
    let frame = |line: &str| {
        line.split('\t')
            .map(|column| column.parse::<f64>().unwrap())
            .collect::<Vec<_>>()
    };
    let high = frame(rows[6]);
    let low = frame(rows[7]);
    assert_eq!(high.len(), 7);
    assert_eq!(low.len(), 7);
    assert_eq!(high[0], 1000.0);
    assert_eq!(low[0], 2000.0);
    let near = |got: f64, expected: f64| {
        assert!((got - expected).abs() <= 1e-12, "{got} vs {expected}");
    };
    near(initial, 8.0 / 3.0);
    near(high[1], 16.0 / 3.0);
    near(low[1], initial);
    near(initial + high[2] - high[3], high[1]);
    near(high[1] + low[2] - low[3], low[1]);
    near(high[2] + low[2], high[3] + low[3]);
    near(high[5] - low[4], 4.0 * LN_2);
    near(high[6], low[4]);
    near(low[5], low[6]);
}

#[test]
fn extra_tokens_do_not_execute_the_case() {
    let result = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(["arterial-rcr-cycle", "extra"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
}
