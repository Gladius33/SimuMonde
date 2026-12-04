use std::{collections::BTreeMap, process::Command};

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn actual_subprocess_exposes_current_scope_without_breaking_the_old_probe() {
    let old = run(&["capabilities"]);
    assert!(old.status.success());
    assert_eq!(
        old.stdout,
        b"schema=1\nproduct=simumonde-medical\nintended_use=fictional-simulation\nphysiological_models=none\n"
    );

    let new = run(&["model-capabilities"]);
    assert!(new.status.success());
    assert_eq!(new.stdout, run(&["model-capabilities"]).stdout);
    let output = String::from_utf8(new.stdout).unwrap();
    let entries = output.lines().collect::<Vec<_>>();
    let fields = entries
        .iter()
        .map(|line| line.split_once('=').unwrap())
        .collect::<BTreeMap<_, _>>();
    assert_eq!(fields.len(), entries.len());
    assert_eq!(fields["schema"], "1");
    assert_eq!(fields["product"], "simumonde-medical");
    assert_eq!(fields["clinical_use"], "unsupported");
    assert_eq!(fields["unavailable_outputs"], "oxygen-saturation");
    assert_eq!(fields["max_authored_steps"], "128");
    assert!(
        fields["features"]
            .split(',')
            .any(|feature| feature == "authored-single-trigger-restart")
    );
    let invalid = run(&["model-capabilities", "extra"]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
}
