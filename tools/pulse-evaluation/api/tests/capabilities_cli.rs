use std::process::Command;

#[test]
fn capability_report_is_versioned_machine_readable_and_does_not_run_provider() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .env_clear()
        .arg("capabilities")
        .output()
        .expect("run standalone binary");
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert_eq!(
        std::str::from_utf8(&output.stdout)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        [
            "simumonde-provider-capabilities-v1\tpulse-4.4.0\tsynthetic-technical-only\tinstallation-unchecked",
            "input\tage\tyear\t18\t65",
            "input\theight\tm\t1\t2.5",
            "input\tweight\tkg\t30\t200",
            "input\tduration\tms\t100\t10000",
            "action\tnone\tnormalized\t0\t0",
            "action\texercise\tnormalized\t0\t0.3",
            "action\tacute-stress\tnormalized\t0\t0.3",
            "observation\ttime\ts",
            "observation\theart-rate\t1/min",
            "observation\trespiration-rate\t1/min",
            "unsupported\tdisease",
            "unsupported\ttreatment",
            "unsupported\tclinical-validation",
            "unsupported\texact-restart",
        ]
    );
}
