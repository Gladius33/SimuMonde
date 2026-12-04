use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn native_paired_run_changes_inert_exchange_with_conserved_liquid_and_tracer() {
    let output = run(&["named-inert-exchange"]);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = stdout.lines().collect::<Vec<_>>();
    assert_eq!(
        &rows[..4],
        [
            "schema=1",
            "model=named-inert-exchange",
            "intended_use=fictional-simulation",
            "clinical_use=unsupported",
        ]
    );
    assert!(rows[4..6].contains(&"exchange_edge=air-store->liquid-drive-store"));
    assert!(rows[4..6].contains(&"exchange_edge=liquid-drive-store->air-store"));
    assert_eq!(rows.len(), 9);
    for (line, expected) in rows[7..].iter().zip([
        ("held", [0.0, 80.0, 1.0], [70, 53, 12]),
        ("redistributed", [40.0, 40.0, 2.0], [62, 61, 20]),
    ]) {
        let v = line.split('\t').collect::<Vec<_>>();
        let (label, amounts, tracer) = expected;
        assert_eq!(v.len(), 9);
        assert_eq!(v[0], label);
        assert_eq!(v[1], "1000");
        for (field, amount) in v[2..5].iter().zip(amounts) {
            assert!((field.parse::<f64>().unwrap() - amount).abs() <= 1e-12);
        }
        assert_eq!(v[7], "air-store");
        let read = [v[5], v[6], v[8]].map(|field| field.parse::<u64>().unwrap());
        assert_eq!(read, tracer);
        assert_eq!(read[0] + read[1], 123);
    }
    let invalid = run(&["named-inert-exchange", "extra"]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
}
