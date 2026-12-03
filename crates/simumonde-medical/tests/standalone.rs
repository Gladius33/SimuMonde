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
