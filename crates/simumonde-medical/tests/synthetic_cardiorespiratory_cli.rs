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

#[test]
fn separate_processes_reproduce_the_same_trace_from_each_interior_boundary() {
    use std::{fs, path::Path};
    let root = std::env::temp_dir().join(format!(
        "simumonde-joint-operator-replay-{}",
        std::process::id()
    ));
    fs::create_dir(&root).unwrap();
    let run = |args: &[&str], path: Option<&Path>| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"));
        cmd.args(args);
        if let Some(path) = path {
            cmd.arg(path);
        }
        cmd.output().unwrap()
    };
    let full = run(&["synthetic-joint-budget"], None);
    assert!(full.status.success());
    let full = String::from_utf8(full.stdout).unwrap();
    let rows = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    for split in ["1", "2", "3"] {
        let path = root.join(format!("state {split}.bin"));
        let pre = run(&["synthetic-joint-budget-save", split], Some(&path));
        assert!(
            pre.status.success(),
            "{}",
            String::from_utf8_lossy(&pre.stderr)
        );
        let before = fs::read(&path).unwrap();
        let post = run(&["synthetic-joint-budget-resume"], Some(&path));
        assert!(
            post.status.success(),
            "{}",
            String::from_utf8_lossy(&post.stderr)
        );
        let pre = rows(pre.stdout);
        let post = rows(post.stdout);
        assert!(full.starts_with(&pre));
        let exact_suffix = post.split_inclusive('\n').skip(5).collect::<String>();
        assert_eq!(format!("{pre}{exact_suffix}"), full);
        let refused = run(&["synthetic-joint-budget-save", split], Some(&path));
        assert!(!refused.status.success() && refused.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), before);
        let mut wrong = before;
        wrong[88..96].copy_from_slice(&0.0_f64.to_le_bytes());
        fs::write(&path, &wrong).unwrap();
        let refused = run(&["synthetic-joint-budget-resume"], Some(&path));
        assert!(!refused.status.success() && refused.stdout.is_empty());
        assert!(String::from_utf8_lossy(&refused.stderr).contains("PrefixMismatch"));
        assert_eq!(fs::read(&path).unwrap(), wrong);
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn authored_shared_pressure_program_exposes_real_ordered_boundaries_and_no_partial_output() {
    use std::{io::Write, process::Stdio};
    let run = |last: &str| {
        let mut process = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
            .arg("shared-pressure-run")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let program = format!(
            concat!(
                "p01-shared-pressure-program-v1\n",
                "duration_ms\texternal_pa\tairway_pa\tliquid_source_pa\tliquid_sink_pa\n",
                "1000\t0\t392.266\t400\t200\n",
                "1000\t98.0665\t392.266\t400\t200\n",
                "{}\n"
            ),
            last
        );
        process
            .stdin
            .take()
            .unwrap()
            .write_all(program.as_bytes())
            .unwrap();
        process.wait_with_output().unwrap()
    };
    let output = run("2000\t0\t0\t400\t200");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[1], "model=authored-shared-pressure");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let expected = [
        (0.0, 1000.0, 2.0, 300.0),
        (1000.0, 2000.0, 2.5, 250.96675),
        (2000.0, 4000.0, 0.625, 287.7416875),
    ];
    for (row, want) in rows[5..].iter().zip(expected) {
        let col = row
            .split('\t')
            .map(|x| x.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(col.len(), 14);
        assert_eq!((col[0], col[1]), (want.0, want.1));
        assert!((col[7] - want.2).abs() <= 1e-12);
        assert!((col[9] - want.3).abs() <= 1e-12);
        assert!(col[13].abs() <= 1e-12);
    }
    let rejected = run("2000\t500\t0\t400\t200");
    assert!(!rejected.status.success() && rejected.stdout.is_empty());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("NegativeEquilibrium"));
}

#[test]
fn the_closed_pressure_fixture_preserves_stock_and_reverses_real_transfer() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("closed-shared-pressure")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 7);
    assert_eq!(rows[1], "model=closed-shared-pressure");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let g = LN_2 / 2.0;
    let load = [
        1000.0,
        98.0665,
        3.0,
        1.5,
        1.5,
        75.483375,
        124.516625,
        24.516625,
        49.03325 * g,
    ];
    let release = [
        2000.0,
        0.0,
        4.0,
        2.75,
        2.75,
        87.7416875,
        112.2583125,
        -12.2583125,
        -24.516625 * g,
    ];
    for (row, label, want) in [(rows[5], "load", load), (rows[6], "release", release)] {
        let mut fields = row.split('\t');
        assert_eq!(fields.next(), Some(label));
        let v = fields
            .map(|s| s.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(v.len(), want.len());
        for (got, expected) in v.iter().zip(want) {
            assert!((got - expected).abs() <= 1e-12, "{got} != {expected}");
        }
        assert!((v[5] + v[6] - 200.0).abs() <= 1e-12);
    }
}

#[test]
fn the_analytic_periodic_closed_pressure_fixture_needs_no_warmup() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("closed-shared-pressure-cycle")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 11);
    assert_eq!(rows[1], "model=closed-shared-pressure-cycle");
    assert_eq!(rows[3], "clinical_use=unsupported");
    assert_eq!(rows[4], "initialization=analytic-two-phase-fixed-point");
    let start = 100.0 - 98.0665 / 6.0;
    let loaded = 100.0 - 98.0665 / 3.0;
    let expected = [
        ("initial", 0.0, 11.0 / 3.0, 3.8, start, 0.0),
        ("load", 1000.0, 10.0 / 3.0, 3.2, loaded, start - loaded),
        ("release", 2000.0, 11.0 / 3.0, 3.8, start, loaded - start),
        ("load", 3000.0, 10.0 / 3.0, 3.2, loaded, start - loaded),
        ("release", 4000.0, 11.0 / 3.0, 3.8, start, loaded - start),
    ];
    for (row, (phase, t, x, y, a, transfer)) in rows[6..].iter().zip(expected) {
        let mut fields = row.split('\t');
        assert_eq!(fields.next(), Some(phase));
        let v = fields
            .map(|s| s.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        let target = [t, x, y, a, 200.0 - a, transfer];
        assert_eq!(v.len(), target.len());
        for (observed, expected) in v.iter().zip(target) {
            assert!(
                (observed - expected).abs() <= 1e-12,
                "{observed} vs {expected}"
            );
        }
    }
}

#[test]
fn the_derived_chest_wall_pressure_affects_only_the_next_liquid_phase() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("chest-wall-closed-fixture")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[1], "model=chest-wall-closed-fixture");
    assert_eq!(rows[3], "clinical_use=unsupported");
    assert_eq!(
        rows[4],
        "coupling=committed-air-state-held-over-liquid-step"
    );
    let dm = 98.0665 / 12.0;
    let expected = [
        [
            1000.0,
            1.0 / 3.0,
            1.0 / 3.0,
            0.0,
            1.0 / 3.0,
            0.0,
            100.0,
            100.0,
            0.0,
        ],
        [
            2000.0,
            4.0 / 9.0,
            4.0 / 9.0,
            1.0 / 3.0,
            4.0 / 9.0,
            98.0665 / 3.0,
            100.0 - dm,
            100.0 + dm,
            dm,
        ],
    ];
    for (row, want) in rows[6..].iter().zip(expected) {
        let v = row
            .split('\t')
            .map(|s| s.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(v.len(), want.len());
        for (observed, expected) in v.iter().zip(want) {
            assert!(
                (observed - expected).abs() <= 1e-12,
                "{observed} vs {expected}"
            );
        }
    }
}

#[test]
fn the_built_in_resolution_comparison_converges_towards_a_continuous_reference() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("chest-wall-resolution-fixture")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[1], "model=chest-wall-resolution-fixture");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let mut previous = [f64::MAX; 2];
    let exact_air = (1.0 - (-2.0_f64).exp()) / 2.0;
    for (row, n) in rows[6..].iter().zip([2.0, 10.0, 50.0]) {
        let v = row
            .split('\t')
            .map(|s| s.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(v.len(), 8);
        assert_eq!((v[0], v[1]), (n, 1000.0));
        assert!((v[4] - exact_air).abs() <= 1e-14);
        assert!((v[2] - v[4]).abs() == v[6]);
        assert!((v[3] - v[5]).abs() == v[7]);
        assert!(v[6] > 0.0 && v[6] < previous[0]);
        assert!(v[7] > 0.0 && v[7] < previous[1]);
        previous = [v[6], v[7]];
    }
    assert!(previous[0] < 0.006);
    assert!(previous[1] < 0.3);
}

#[test]
fn the_active_return_is_distinct_from_passive_and_net_transfer() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("closed-return-fixture")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 7);
    assert_eq!(rows[1], "model=closed-return-fixture");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let dm = 98.0665 / 12.0;
    let returned = 20.0 * LN_2;
    let expected = [
        [1000.0, 0.0, 120.0, 80.0, returned, returned, 0.0, returned],
        [
            2000.0,
            98.0665 / 3.0,
            120.0 - dm,
            80.0 + dm,
            returned + dm,
            returned,
            dm,
            returned + dm * LN_2,
        ],
    ];
    for (row, want) in rows[5..].iter().zip(expected) {
        let v = row
            .split('\t')
            .map(|s| s.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(v.len(), want.len());
        assert!((v[2] + v[3] - 200.0).abs() <= 1e-12);
        assert!((v[4] - v[5] - v[6]).abs() <= 1e-12);
        for (observed, expected) in v.iter().zip(want) {
            assert!(
                (observed - expected).abs() <= 1e-12,
                "{observed} vs {expected}"
            );
        }
    }
}

#[test]
fn the_occupancy_effect_waits_for_the_next_phase_and_preserves_closed_stock() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("chest-wall-reciprocal-fixture")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 12);
    assert_eq!(rows[1], "model=chest-wall-reciprocal-fixture");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let values = rows[6..]
        .iter()
        .map(|row| {
            row.split('\t')
                .skip(1)
                .map(|s| s.parse::<f64>().unwrap())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert_eq!(&values[0], &values[1]);
    assert_eq!(&values[2], &values[3]);
    let dm = 98.0665 / 12.0;
    let offset = -dm / 1000.0;
    let terminal_unlinked = 13.0 / 27.0;
    let terminal_reciprocal = terminal_unlinked - offset / 6.0;
    let near = |a: f64, b: f64| assert!((a - b).abs() <= 1e-12, "{a} vs {b}");
    near(values[5][1], offset);
    near(values[4][2], terminal_unlinked);
    near(values[5][2], terminal_reciprocal);
    near(values[4][3], (4.0 / 9.0) * 98.0665);
    near(values[5][3], ((4.0 / 9.0) + offset / 2.0) * 98.0665);
    for row in values {
        assert_eq!(row.len(), 6);
        near(row[4] + row[5], 200.0);
    }
}

#[test]
fn the_authored_reciprocal_operator_preserves_causal_loads_and_atomic_rejection() {
    use std::{io::Write, process::Stdio};
    let run = |last: &str| {
        let mut process = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
            .arg("reciprocal-wall-run")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let input = format!(
            concat!(
                "p01-reciprocal-program-v1\n",
                "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
                "1000\t1\t0\t0\t0\n1000\t1\t0\t0\t0\n",
                "{}\n"
            ),
            last
        );
        process
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        process.wait_with_output().unwrap()
    };
    let got = run("500\t1\t0\t0\t2");
    assert!(
        got.status.success(),
        "{}",
        String::from_utf8_lossy(&got.stderr)
    );
    assert!(got.stderr.is_empty());
    let stdout = String::from_utf8(got.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[1], "model=authored-reciprocal-wall");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let values = rows[5..]
        .iter()
        .map(|row| {
            row.split('\t')
                .map(|s| s.parse::<f64>().unwrap())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let near = |a: f64, b: f64| assert!((a - b).abs() <= 1e-12, "{a} vs {b}");
    assert_eq!(
        (values[0][0], values[1][0], values[2][0], values[2][1]),
        (0.0, 1000.0, 2000.0, 2500.0)
    );
    let offset = (values[1][10] - 100.0) / 1000.0;
    near(values[0][6], 0.0);
    near(values[1][6], 0.0);
    near(values[2][6], offset);
    near(values[2][7], (4.0 / 9.0 + offset / 2.0) * 98.0665);
    near(values[2][13], 1.0);
    for row in values {
        assert_eq!(row.len(), 15);
        near(row[10] + row[11], 200.0);
        near(row[12] - row[13], row[14]);
    }
    let rejected = run("500\t1\t0\t1000\t0");
    assert!(!rejected.status.success() && rejected.stdout.is_empty());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("EquilibriumOutsideStorage"));
}

#[test]
fn an_authored_reciprocal_file_replays_exactly_and_is_bound_to_its_original_bytes() {
    use std::{fs, io::Write, path::Path, process::Stdio};
    let root = std::env::temp_dir().join(format!(
        "simumonde-authored-reciprocal-{}",
        std::process::id()
    ));
    fs::create_dir(&root).unwrap();
    let file = root.join("point one.bin");
    let source = concat!(
        "p01-reciprocal-program-v1\n",
        "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
        "1000\t1\t0\t0\t0\n1000\t1\t0\t0\t0\n500\t1\t0\t0\t2\n",
    );
    let run = |args: &[&str], path: Option<&Path>, input: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"));
        command.args(args);
        if let Some(path) = path {
            command.arg(path);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let full = run(&["reciprocal-wall-run"], None, source);
    assert!(full.status.success());
    let full = String::from_utf8(full.stdout).unwrap();
    for split in ["1", "2"] {
        let file = root.join(format!("held {split}.bin"));
        let prefix = run(&["reciprocal-wall-save", split], Some(&file), source);
        assert!(
            prefix.status.success(),
            "{}",
            String::from_utf8_lossy(&prefix.stderr)
        );
        let before = fs::read(&file).unwrap();
        assert_eq!(&before[..8], b"SMARPV01");
        let suffix = run(&["reciprocal-wall-resume"], Some(&file), source);
        assert!(
            suffix.status.success(),
            "{}",
            String::from_utf8_lossy(&suffix.stderr)
        );
        let pre = String::from_utf8(prefix.stdout).unwrap();
        let post = String::from_utf8(suffix.stdout).unwrap();
        let rows = post.split_inclusive('\n').skip(5).collect::<String>();
        assert_eq!(format!("{pre}{rows}"), full);
        let same_text_crlf = source.replace('\n', "\r\n");
        assert!(
            run(&["reciprocal-wall-run"], None, &same_text_crlf)
                .status
                .success()
        );
        let rejected = run(&["reciprocal-wall-resume"], Some(&file), &same_text_crlf);
        assert!(!rejected.status.success() && rejected.stdout.is_empty());
        let not_overwritten = run(&["reciprocal-wall-save", split], Some(&file), source);
        assert!(!not_overwritten.status.success() && not_overwritten.stdout.is_empty());
        assert_eq!(fs::read(&file).unwrap(), before);
    }
    let invalid = source.replace("500\t1\t0\t0\t2", "500\t1\t0\t1000\t0");
    let rejected = run(&["reciprocal-wall-save", "1"], Some(&file), &invalid);
    assert!(!rejected.status.success() && rejected.stdout.is_empty());
    assert!(!file.exists());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_benchmark_reports_an_out_of_tolerance_boundary_instead_of_skipping_it() {
    use std::{fs, io::Write, process::Stdio};
    let root = std::env::temp_dir().join(format!(
        "simumonde-reciprocal-benchmark-{}",
        std::process::id()
    ));
    fs::create_dir(&root).unwrap();
    let reference = root.join("independent reference.tsv");
    let source = concat!(
        "p01-reciprocal-program-v1\n",
        "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
        "1000\t1\t0\t0\t0\n1000\t1\t0\t0\t0\n",
    );
    let run = |last_air: f64, last_ms: u64| {
        fs::write(
            &reference,
            format!(
                concat!(
                    "p01-reciprocal-benchmark-v1\ntolerances\t1e-10\t1e-10\t1e-10\n",
                    "end_ms\tair_region_0_l\tair_region_1_l\tliquid_a_ml\theld_a_pa\n",
                    "1000\t{}\t{}\t100\t0\n{}\t{}\t{}\t{}\t{}\n"
                ),
                1.0 / 3.0,
                1.0 / 3.0,
                last_ms,
                last_air,
                4.0 / 9.0,
                100.0 - 98.0665 / 12.0,
                98.0665 / 3.0
            ),
        )
        .unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
            .arg("reciprocal-wall-benchmark")
            .arg(&reference)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let p = run(4.0 / 9.0, 2000);
    assert!(p.status.success(), "{}", String::from_utf8_lossy(&p.stderr));
    let out = String::from_utf8(p.stdout).unwrap();
    assert!(out.contains("matched=true\nrows_compared=2\n"));
    assert!(out.contains("first_mismatch_ms=none\n"));
    let p = run(4.0 / 9.0 + 0.125, 2000);
    assert!(!p.status.success());
    let out = String::from_utf8(p.stdout).unwrap();
    assert!(out.contains("matched=false\nrows_compared=2\n"));
    assert!(out.contains("first_mismatch_ms=2000\n"));
    let p = run(4.0 / 9.0, 1999);
    assert!(!p.status.success() && p.stdout.is_empty());
    assert!(String::from_utf8_lossy(&p.stderr).contains("Frontier"));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_branch_operator_changes_only_an_unfinished_authored_suffix() {
    use std::{fs, io::Write, path::Path, process::Stdio};
    let root = std::env::temp_dir().join(format!(
        "simumonde-reciprocal-branch-{}",
        std::process::id()
    ));
    fs::create_dir(&root).unwrap();
    let file = root.join("fixed prefix.bin");
    let header = concat!(
        "p01-reciprocal-program-v1\n",
        "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n"
    );
    let pre_phase = "1000\t1\t0\t0\t0\n";
    let original = format!("{header}{pre_phase}1000\t1\t0\t0\t0\n");
    let alternate = format!("{header}{pre_phase}500\t2\t0\t0\t0\n250\t1\t0\t0\t2\n");
    let run = |args: &[&str], path: Option<&Path>, input: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"));
        command.args(args);
        if let Some(path) = path {
            command.arg(path);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let pre = run(&["reciprocal-wall-save", "1"], Some(&file), &original);
    assert!(
        pre.status.success(),
        "{}",
        String::from_utf8_lossy(&pre.stderr)
    );
    let before = fs::read(&file).unwrap();
    let suffix = run(&["reciprocal-wall-branch"], Some(&file), &alternate);
    assert!(
        suffix.status.success(),
        "{}",
        String::from_utf8_lossy(&suffix.stderr)
    );
    let alt = run(&["reciprocal-wall-run"], None, &alternate);
    assert!(alt.status.success());
    let suffix = String::from_utf8(suffix.stdout).unwrap();
    let prefix = String::from_utf8(pre.stdout).unwrap();
    assert_eq!(
        format!(
            "{prefix}{}",
            suffix.split_inclusive('\n').skip(5).collect::<String>()
        ),
        String::from_utf8(alt.stdout).unwrap()
    );
    assert!(suffix.lines().any(|r| r.starts_with("1000\t1500\t2\t")));
    let rejected = run(&["reciprocal-wall-resume"], Some(&file), &alternate);
    assert!(!rejected.status.success() && rejected.stdout.is_empty());
    let changed_prefix = alternate.replacen(pre_phase, "1000\t1.0\t0\t0\t0\n", 1);
    let rejected = run(&["reciprocal-wall-branch"], Some(&file), &changed_prefix);
    assert!(!rejected.status.success() && rejected.stdout.is_empty());
    assert_eq!(fs::read(&file).unwrap(), before);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_refined_operator_commits_only_agreement_at_exact_phase_boundaries() {
    use std::{io::Write, process::Stdio};
    let program = concat!(
        "p01-reciprocal-program-v1\n",
        "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
        "1024\t0\t0\t0\t0\n512\t1\t0\t0\t2\n"
    );
    let run = |options: [&str; 4]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
            .arg("reciprocal-wall-refined-run")
            .args(options)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(program.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let got = run(["16", "0.02", "0.8", "0.02"]);
    assert!(
        got.status.success(),
        "{}",
        String::from_utf8_lossy(&got.stderr)
    );
    let out = String::from_utf8(got.stdout).unwrap();
    let rows = out.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[1], "model=authored-refined-reciprocal-wall");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let columns = rows[6..]
        .iter()
        .map(|r| {
            r.split('\t')
                .map(|s| s.parse::<f64>().unwrap())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert_eq!(&columns[0][..3], &[0.0, 1024.0, 2.0]);
    assert_eq!(&columns[1][..2], &[1024.0, 1536.0]);
    assert!(columns[1][2] > 2.0);
    assert!((columns[1][12] - 1.024).abs() <= 1e-12);
    assert!((columns[0][5] - columns[1][5] - columns[1][13]).abs() <= 1e-12);
    for v in columns {
        assert_eq!(v.len(), 14);
        assert!(v[7] <= 0.02 && v[8] <= 0.02 && v[9] <= 0.8 && v[10] <= 0.02);
        assert!((v[11] - v[12] - v[13]).abs() <= 1e-12);
    }
    let got = run(["1", "1e-12", "1e-12", "1e-12"]);
    assert!(!got.status.success() && got.stdout.is_empty());
    assert!(String::from_utf8_lossy(&got.stderr).contains("Exhausted"));
}

#[test]
fn the_steady_circulation_mixes_inert_amount_without_changing_liquid_stores() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("steady-inert-circulation")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 7);
    assert_eq!(rows[1], "model=steady-circulating-inert-tracer");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let expected = [
        [2400.0, 120.0, 80.0, 0.0, 48.0 * LN_2, 80.0, 20.0, 20.0],
        [4800.0, 120.0, 80.0, 0.0, 48.0 * LN_2, 70.0, 30.0, 10.0],
    ];
    for (row, want) in rows[5..].iter().zip(expected) {
        let v = row
            .split('\t')
            .map(|s| s.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(v.len(), want.len());
        for (observed, expected) in v.iter().zip(want) {
            assert!(
                (observed - expected).abs() <= 1e-12,
                "{observed} vs {expected}"
            );
        }
    }
}

#[test]
fn the_transient_connection_loads_the_new_donor_after_flow_reversal() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("transient-inert-advection")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 7);
    assert_eq!(rows[1], "model=transient-advective-inert-tracer");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let expected = [
        [1000.0, 98.0, 102.0, 2.0, 98.0, 2.0, 2.0],
        [
            2000.0,
            101.0,
            99.0,
            -3.0,
            98.0 + 1.0 / 17.0,
            2.0 - 1.0 / 17.0,
            -1.0 / 17.0,
        ],
    ];
    for (row, want) in rows[5..].iter().zip(expected) {
        let v = row
            .split('\t')
            .map(|s| s.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(v.len(), want.len());
        assert!((v[1] + v[2] - 200.0).abs() <= 1e-12 && (v[4] + v[5] - 100.0).abs() <= 1e-12);
        for (observed, expected) in v.iter().zip(want) {
            assert!(
                (observed - expected).abs() <= 1e-12,
                "{observed} vs {expected}"
            );
        }
    }
}

#[test]
fn the_directional_trace_does_not_hide_reversed_passive_flow_in_its_net() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("directional-inert-advection")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 7);
    assert_eq!(rows[1], "model=directional-inert-advection");
    assert_eq!(rows[3], "clinical_use=unsupported");
    let v = rows[6]
        .split('\t')
        .map(|s| s.parse::<f64>().unwrap())
        .collect::<Vec<_>>();
    let fwd = 2.0 / std::f64::consts::E - LN_2;
    let rev = 1.0 - LN_2;
    let liquid_a = 101.0 - 2.0 / std::f64::consts::E;
    let expected = [
        1000.0,
        liquid_a,
        200.0 - liquid_a,
        fwd,
        rev,
        1.0,
        99.0 - liquid_a,
        fwd,
        0.0,
        99.0 - fwd,
        fwd,
    ];
    assert_eq!(v.len(), expected.len());
    assert!(v[3] > 0.0 && v[4] > 0.0 && v[6] < 0.0);
    for (observed, expected) in v.iter().zip(expected) {
        assert!(
            (observed - expected).abs() <= 1e-12,
            "{observed} vs {expected}"
        );
    }
}

#[test]
fn reciprocal_gate_fixture_exercises_memory_and_matching_baseline() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("reciprocal-volume-gate-fixture")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = std::str::from_utf8(&output.stdout).unwrap();
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines[3], "clinical_use=unsupported");
    assert_eq!(lines.len(), 18);
    let records: Vec<Vec<_>> = lines[6..]
        .iter()
        .map(|line| line.split('\t').collect())
        .collect();
    assert_eq!(
        records[..6].iter().map(|r| r[5]).collect::<Vec<_>>(),
        ["idle"; 6]
    );
    assert_eq!(
        records[6..].iter().map(|r| r[5]).collect::<Vec<_>>(),
        ["idle", "engaged", "engaged", "idle", "engaged", "engaged"]
    );
    assert_eq!(&records[0][1..], &records[6][1..]);
    for branch in records.chunks_exact(6) {
        for pair in branch.windows(2) {
            assert_eq!(pair[0][2], pair[1][1]);
            assert_eq!(pair[0][8], pair[1][3]);
            assert_eq!(pair[0][5], pair[1][4]);
        }
    }
    let final_total =
        |row: &[&str]| row[9].parse::<f64>().unwrap() + row[10].parse::<f64>().unwrap();
    assert!((final_total(&records[5]) - 200.0).abs() <= 1e-12);
    assert!((final_total(&records[11]) - 200.0).abs() <= 1e-12);
}
