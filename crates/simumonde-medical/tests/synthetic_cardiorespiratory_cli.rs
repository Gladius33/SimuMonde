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

#[test]
fn four_fictional_phases_report_the_analytic_hydraulic_budget() {
    let execute = || {
        Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
            .arg("synthetic-joint-budget")
            .output()
            .unwrap()
    };
    let out = execute();
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    assert_eq!(out.stdout, execute().stdout);
    let s = String::from_utf8(out.stdout).unwrap();
    let rows = s.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[1], "model=synthetic-joint-budget");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let last_storage = 4.0 - 1.5 / LN_2;
    let expected = [
        [0.0, 1000.0, 0.0, 8.0 * LN_2, 8.0],
        [1000.0, 2000.0, 2.5, 0.0, 4.0],
        [2000.0, 4000.0, 2.4375, 4.0 * LN_2 - 2.0, last_storage],
        [4000.0, 5000.0, 0.36328125, 0.0, last_storage * 0.5],
    ];
    let mut previous_storage = 8.0;
    for (row, want) in rows[5..].iter().zip(expected) {
        let v = row
            .split('\t')
            .map(|x| x.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(v.len(), 9);
        let near = |observed: f64, target: f64| {
            assert!((observed - target).abs() <= 1e-12, "{observed} vs {target}");
        };
        for (i, j) in [(0, 0), (1, 1), (2, 2), (3, 3), (8, 4)] {
            near(v[i], want[j]);
        }
        let entered = want[3] * (want[1] - want[0]) / 1000.0;
        near(v[4], entered);
        near(v[5], want[4] - previous_storage);
        near(v[6], entered - (want[4] - previous_storage));
        near(v[7], 0.0);
        previous_storage = want[4];
    }
}

#[test]
fn the_same_external_pressure_changes_both_mechanical_boundaries() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("shared-pressure-fixture")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 7);
    assert_eq!(rows[1], "model=shared-pressure-fixture");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let prior = [1000.0, 0.0, 4.0, 2.0, 2.0, 300.0, 300.0];
    let load = [1000.0, 98.0665, 3.0, 1.5, 1.5, 250.96675, 349.03325];
    for (row, branch, expected) in [(rows[5], "reference", prior), (rows[6], "loaded", load)] {
        let mut columns = row.split('\t');
        assert_eq!(columns.next(), Some(branch));
        let nums = columns
            .map(|x| x.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(nums.len(), expected.len());
        for (result, want) in nums.into_iter().zip(expected) {
            assert!((result - want).abs() <= 1e-12, "{result} vs {want}");
        }
    }
}
