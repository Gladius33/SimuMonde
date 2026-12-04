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
            "selectable-observation\theart-rate\t1/min",
            "selectable-observation\trespiration-rate\t1/min",
            "selectable-observation\tmean-arterial-pressure\tmmHg",
            "selectable-observation\ttidal-volume\tmL",
            "synthetic-initial-condition\tchronic-anemia\tnative-model-parameter\t0.01\t0.2",
            "capability\texact-clock-series",
            "capability\tconditioned-program",
            "capability\tconditioned-control-audit",
            "capability\twarm-plan",
            "capability\tconditioned-warm-session",
            "scheduled-channel\texercise",
            "unsupported\tdisease",
            "unsupported\ttreatment",
            "unsupported\tclinical-validation",
            "unsupported\texact-restart",
        ]
    );
}

#[test]
fn biogears_cli_has_no_pulse_only_action_or_invented_restart() {
    let binary = env!("CARGO_BIN_EXE_simumonde-pulse-api-probe");
    let info = Command::new(binary)
        .args(["capabilities", "biogears-8.2.0"])
        .output()
        .unwrap();
    assert!(info.status.success());
    let rows = std::str::from_utf8(&info.stdout).unwrap();
    assert!(rows.starts_with("simumonde-provider-capabilities-v1\tbiogears-8.2.0\t"));
    assert!(rows.contains("action\texercise\t"));
    assert!(rows.contains("unsupported\texact-restart"));
    assert!(rows.contains("unsupported\tconditioned-control-audit"));
    assert!(rows.contains("unsupported\twarm-plan"));
    assert!(rows.contains("unsupported\tconditioned-warm-session"));
    assert!(!rows.contains("acute-stress"));
    assert!(rows.contains("synthetic-initial-condition\tchronic-anemia"));
    let unavailable = Command::new(binary)
        .args(["capabilities", "another-provider"])
        .output()
        .unwrap();
    assert!(!unavailable.status.success());
    assert!(unavailable.stdout.is_empty());

    let refused = Command::new(binary)
        .args(["biogears", binary])
        .arg(std::env::temp_dir())
        .args(["male", "30", "1.78", "75", "acute-stress", "0.15", "1000"])
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(refused.stdout.is_empty());
    assert!(
        std::str::from_utf8(&refused.stderr)
            .unwrap()
            .contains("UnsupportedAction")
    );
}
