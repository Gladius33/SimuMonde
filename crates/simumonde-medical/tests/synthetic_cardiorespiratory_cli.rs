use std::{f64::consts::LN_2, process::Command};

#[test]
fn the_held_joint_model_consumes_only_the_preceding_committed_excursion() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("synthetic-cardiorespiratory")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 10);
    assert_eq!(
        &rows[..5],
        [
            "schema=1",
            "model=synthetic-cardiorespiratory-coupling",
            "intended_use=fictional-simulation",
            "clinical_use=unsupported",
            "coupling_input=committed-prior-excursion",
        ]
    );
    let parse = |row: &str| {
        row.split('\t')
            .skip(1)
            .map(|v| v.parse::<f64>().unwrap())
            .collect::<Vec<_>>()
    };
    assert!(rows[6].starts_with("open\t") && rows[8].starts_with("coupled\t"));
    let first = parse(rows[6]);
    assert_eq!(first, parse(rows[8]));
    let open = parse(rows[7]);
    let coupled = parse(rows[9]);
    let near = |got: f64, expected: f64| {
        assert!((got - expected).abs() <= 1e-12, "{got} vs {expected}");
    };
    assert_eq!(&first[..3], &[1000.0, 0.0, 2.5]);
    assert_eq!(&open[..3], &[2000.0, 2.5, 2.4375]);
    assert_eq!(&coupled[..3], &open[..3]);
    assert_eq!(open[4], 0.0);
    assert_eq!(coupled[4], 2.0);
    near(open[3] - coupled[3], 2.0);
    near(open[5], 8.0);
    near(coupled[5], 8.0 - 1.0 / LN_2);
    assert!(coupled[6] < open[6]);
}
