use std::process::Command;

#[test]
fn emits_only_versioned_fictional_capabilities() {
    let result = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("capabilities")
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    assert_eq!(
        result.stdout,
        b"schema=1\nproduct=simumonde-medical\nintended_use=fictional-simulation\nphysiological_models=none\n"
    );
}

#[test]
fn refuses_unsupported_model_commands_without_output() {
    for args in [&["simulate"][..], &["capabilities", "unexpected"], &[]] {
        let result = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
        assert!(!result.stderr.is_empty());
    }
}

#[test]
fn emits_the_stable_built_in_fixture_without_physiological_data() {
    let result = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .arg("fixture")
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    assert_eq!(
        result.stdout,
        b"schema=1\nsubject=sim-adult-demo-01\nkind=fictional-adult\n"
    );
}

#[test]
fn arithmetic_demos_run_independently_on_the_real_binary() {
    for (command, output) in [
        (
            "demo-circulation",
            "schema=1\nmodel=fictional-circulation-arithmetic\nunits=arbitrary\nelapsed_ms=1000\na=6.000000000\nb=2.000000000\n",
        ),
        (
            "demo-ventilation",
            "schema=1\nmodel=fictional-ventilation-arithmetic\nunits=arbitrary\nelapsed_ms=1000\nscalar=6.000000000\nnet_exchange=4.000000000\n",
        ),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
            .arg(command)
            .output()
            .unwrap();
        assert!(result.status.success());
        assert!(result.stderr.is_empty());
        assert_eq!(result.stdout, output.as_bytes());
    }
}

#[test]
fn passive_models_emit_independent_identifiable_traces() {
    for command in ["passive-respiration", "arterial-reservoir"] {
        let result = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
            .arg(command)
            .output()
            .unwrap();
        assert!(result.status.success());
        assert!(result.stderr.is_empty());
        let output = String::from_utf8(result.stdout).unwrap();
        assert!(output.starts_with(&format!(
            "schema=1\nfixture={command}\nintended_use=fictional-simulation\n"
        )));
        assert_eq!(output.lines().count(), 6);
    }
}
