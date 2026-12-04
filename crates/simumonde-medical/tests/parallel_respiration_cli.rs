use std::{f64::consts::LN_2, process::Command};

#[test]
fn opposing_actual_regional_flows_are_not_erased_by_the_net() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("parallel-respiration")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 8);
    assert_eq!(
        &rows[..5],
        [
            "schema=1",
            "model=parallel-respiration",
            "intended_use=fictional-simulation",
            "clinical_use=unsupported",
            "flow_observation=instantaneous-phase-end",
        ]
    );
    let magnitude = LN_2 / 8.0;
    for (row, want) in rows[6..].iter().zip([
        [1000.0, 1.5, 1.0, 2.5, LN_2, LN_2, 2.0 * LN_2, 0.0],
        [
            2000.0, 1.3125, 1.125, -0.0625, -magnitude, magnitude, 0.0, magnitude,
        ],
    ]) {
        let have = row
            .split('\t')
            .map(|column| column.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(have.len(), want.len());
        for (got, expected) in have.into_iter().zip(want) {
            assert!((got - expected).abs() <= 1e-12, "{got} vs {expected}");
        }
    }
}
