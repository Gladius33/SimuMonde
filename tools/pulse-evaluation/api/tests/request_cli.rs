use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

const BASIC: &[u8] =
    b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\nrequest\texercise\t0\t2000\n";
const CONDITIONED: &[u8] = b"simumonde-synthetic-conditioned-program-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.2\ncontrol\texercise\nevent\t0\t0.2\nsample\t2000\n";

fn request(args: &[&str], payload: &[u8]) -> Output {
    invoke("request-stdin", args, payload)
}

fn invoke(command: &str, args: &[&str], payload: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg(command)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(payload).unwrap();
    child.wait_with_output().unwrap()
}

fn error(output: Output, code: &str) {
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        output.stderr,
        format!("simumonde-request-error-v1\t{code}\n").as_bytes()
    );
}

#[test]
fn public_process_contract_distinguishes_preflight_and_native_failure() {
    let ok = request(&["check", "pulse-4.4.0"], BASIC);
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert_eq!(
        ok.stdout,
        b"simumonde-request-check-v1\tpulse-4.4.0\tbasic\tcontract-only\tnot-executed\n"
    );
    error(
        request(&["run", "pulse-4.4.0", "never-an-executable", "."], BASIC),
        "native-failure",
    );
}

#[test]
fn support_window_stdio_declares_unavailable_without_partial_trajectory() {
    let source = b"simumonde-synthetic-copd-support-window-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-shape\t0.10\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nsupport-window\t2000\t4000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t4000\nsample\t8000\n";
    assert!(request(&["check", "pulse-4.4.0"], source).status.success());
    error(
        request(&["run", "pulse-4.4.0", "never-an-executable", "."], source),
        "native-window-unavailable",
    );
}

#[test]
fn parallel_window_stdio_requires_operator_roots_and_refuses_other_models_first() {
    let command = "request-window-parallel-stdin";
    let args = ["never-an-executable", "root-a", "root-b", "root-c"];
    // Bad argument count is rejected without waiting for stdin. Supplying a
    // body here races the child closing its pipe; test the argument error alone.
    error(invoke(command, &args[..3], b""), "bad-invocation");
    error(invoke(command, &args, BASIC), "unsupported-request");
    error(
        invoke(command, &args, b"private-unknown-data\n"),
        "invalid-document",
    );
    let source = b"simumonde-synthetic-copd-support-window-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-shape\t0.10\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nsupport-window\t2000\t4000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t4000\nsample\t8000\n";
    error(invoke(command, &args, source), "native-window-unavailable");
}

#[test]
fn rejected_input_is_not_echoed_and_precedes_native_configuration() {
    let bio = ["run", "biogears-8.2.0", "never-an-executable", "."];
    error(request(&bio, CONDITIONED), "unsupported-request");
    error(
        request(&bio, b"this input should not enter output\n"),
        "invalid-document",
    );
    error(request(&bio, &vec![b'x'; 4097]), "input-too-large");
}

#[test]
fn paired_controls_share_one_versioned_request_and_reject_equivalent_schedules() {
    let example = b"simumonde-synthetic-conditioned-comparison-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.15\ncontrol\texercise\nreference\t0\t0\nreference\t1000\t0.1\nalternate\t0\t0\nalternate\t1000\t0.2\nsample\t1000\nsample\t2000\n";
    let ok = request(&["check", "pulse-4.4.0"], example);
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert_eq!(ok.stdout, b"simumonde-request-check-v1\tpulse-4.4.0\tconditioned-comparison\tcontract-only\tnot-executed\n");
    error(
        request(&["check", "biogears-8.2.0"], example),
        "unsupported-request",
    );
    let equivalent = String::from_utf8_lossy(example).replace("1000\t0.2", "1000\t0.1");
    error(
        request(
            &["run", "pulse-4.4.0", "never-an-executable", "."],
            equivalent.as_bytes(),
        ),
        "unsupported-request",
    );
}

#[cfg(unix)]
#[test]
fn invalid_os_argument_is_rejected_without_echoing_its_bytes() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let raw = OsString::from_vec(b"invalid-path-\xff".to_vec());
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .args(["request-stdin", "run", "pulse-4.4.0"])
        .arg(raw)
        .arg(".")
        .output()
        .unwrap();
    error(output, "bad-invocation");
}

#[test]
fn explicit_observation_request_declares_selected_ids_and_units_without_native_execution() {
    let source = b"simumonde-synthetic-observations-v1\nprofile\tmale\t35\t1.78\t75\nrequest\texercise\t0.15\t10000\nobserve\ttidal-volume\nobserve\tmean-arterial-pressure\n";
    for provider in ["pulse-4.4.0", "biogears-8.2.0"] {
        let reply = request(&["check", provider], source);
        assert!(reply.status.success() && reply.stderr.is_empty());
        assert_eq!(
            reply.stdout,
            format!("simumonde-request-check-v1\t{provider}\tobservations\tcontract-only\tnot-executed\nselected\ttidal-volume\tmL\nselected\tmean-arterial-pressure\tmmHg\n").as_bytes(),
        );
    }
    let unknown = std::str::from_utf8(source)
        .unwrap()
        .replace("tidal-volume", "oxygen-saturation");
    error(
        request(
            &["run", "pulse-4.4.0", "not-a-provider", "."],
            unknown.as_bytes(),
        ),
        "invalid-document",
    );
}

#[test]
fn an_audited_control_is_declared_explicitly_without_running_a_fixture() {
    let source = b"simumonde-synthetic-conditioned-audit-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.15\ncontrol\texercise\nevent\t0\t0\nevent\t1000\t0.15\nsample\t1000\nsample\t2000\n";
    let ok = request(&["check", "pulse-4.4.0"], source);
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert_eq!(ok.stdout, b"simumonde-request-check-v1\tpulse-4.4.0\tconditioned-control-audit\tcontract-only\tnot-executed\n");
    error(
        request(&["run", "biogears-8.2.0", "not-a-probe", "."], source),
        "unsupported-request",
    );
}

#[test]
fn the_stateless_witness_plan_preflights_without_choosing_an_executable() {
    let source = b"simumonde-synthetic-conditioned-witness-request-v1\noperation\tcapture\t2\nsimumonde-synthetic-conditioned-program-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.15\ncontrol\texercise\nevent\t0\t0\nevent\t400\t0.15\nsample\t200\nsample\t400\nsample\t1000\n";
    let ok = request(&["check", "pulse-4.4.0"], source);
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert_eq!(ok.stdout, b"simumonde-request-check-v1\tpulse-4.4.0\tconditioned-witness-capture\tcontract-only\tnot-executed\n");
    error(
        request(&["check", "biogears-8.2.0"], source),
        "unsupported-request",
    );
}

#[test]
fn the_warm_plan_checks_a_single_forward_clock_and_does_not_assume_an_installation() {
    let source = b"simumonde-synthetic-warm-plan-v1\nprofile\tmale\t35\t1.78\t75\nstep\t1000\t0.15\nstep\t2000\t0\n";
    let ok = request(&["check", "pulse-4.4.0"], source);
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert_eq!(
        ok.stdout,
        b"simumonde-request-check-v1\tpulse-4.4.0\twarm-plan\tcontract-only\tnot-executed\n"
    );
    error(
        request(&["check", "biogears-8.2.0"], source),
        "unsupported-request",
    );
    let invalid = String::from_utf8_lossy(source).replace("step\t2000", "step\t1000");
    error(
        request(
            &["run", "pulse-4.4.0", "not-a-probe", "."],
            invalid.as_bytes(),
        ),
        "invalid-document",
    );
}

#[test]
fn respiratory_preflight_exposes_only_declared_model_parameters_and_units() {
    let source=b"simumonde-synthetic-respiratory-baseline-v1\nprofile\tfemale\t42\t1.67\t68\nduration-ms\t2000\ncondition\tchronic-obstructive-pulmonary-disease\nparameter\tright-emphysema\t0.3\nparameter\tbronchitis\t0.2\nparameter\tleft-emphysema\t0.1\n";
    let p = request(&["check", "pulse-4.4.0"], source);
    assert!(p.status.success());
    assert!(p.stderr.is_empty());
    let body = String::from_utf8(p.stdout).unwrap();
    assert!(body.starts_with("simumonde-request-check-v1\tpulse-4.4.0\trespiratory-baseline\tcontract-only\tnot-executed\n"));
    assert!(body.contains("selected-model\tchronic-obstructive-pulmonary-disease\tinitial-only\n"));
    assert!(body.contains("parameter\tleft-emphysema\tmodel-normalized\t0\t0.35\n"));
    assert!(body.contains("selected\tpulmonary-ventilation\tL/min\n"));
    assert!(!body.contains("profile") && !body.contains("0.3\n"));
    error(
        request(&["run", "biogears-8.2.0", "missing", "missing"], source),
        "unsupported-request",
    );
}

#[test]
fn airway_transition_preflight_declares_event_order_and_real_provider_scope() {
    let doc = b"simumonde-synthetic-airway-transition-v1\nprofile\tfemale\t41\t1.66\t62\nevent\tpulse-airway-obstruction-v1\t1020\t0.2\nsample\t0\nsample\t1020\nsample\t2200\n";
    let ok = request(&["check", "pulse-4.4.0"], doc);
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert_eq!(
        ok.stdout,
        b"simumonde-request-check-v1\tpulse-4.4.0\tairway-transition\tcontract-only\tnot-executed\nevent-model\tpulse-airway-obstruction-v1\t1020\tmodel-normalized\tboundary-observed-before-event\nselected\tmodeled-blood-oxygen-saturation\tfraction\nselected\theart-rate\tper-min\nselected\trespiratory-rate\tper-min\nselected\ttidal-volume\tmL\n"
    );
    error(
        request(&["check", "biogears-8.2.0"], doc),
        "unsupported-request",
    );
    error(
        request(&["run", "pulse-4.4.0", "not-a-probe", "."], doc),
        "native-failure",
    );
    let incompatible = String::from_utf8_lossy(doc).replace("1020\t0.2", "1021\t0.2");
    error(
        request(
            &["run", "pulse-4.4.0", "not-a-probe", "."],
            incompatible.as_bytes(),
        ),
        "invalid-document",
    );
}

#[test]
fn airway_support_preflight_names_a_model_action_but_refuses_care_settings() {
    let doc = b"simumonde-synthetic-airway-support-comparison-v1\nprofile\tfemale\t41\t1.66\t62\nevent\tpulse-airway-obstruction-v1\t1020\t0.2\nsupport\tpulse-default-virtual-support-v1\t2200\nsample\t0\nsample\t1020\nsample\t2200\nsample\t4000\n";
    let ok = request(&["check", "pulse-4.4.0"], doc);
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert_eq!(
        ok.stdout,
        b"simumonde-request-check-v1\tpulse-4.4.0\tairway-support-comparison\tcontract-only\tnot-executed\nsupport-model\tpulse-default-virtual-support-v1\t1020\t2200\tno-care-settings\tboundary-observed-before-event\nselected\tmodeled-blood-oxygen-saturation\tfraction\nselected\theart-rate\tper-min\nselected\trespiratory-rate\tper-min\nselected\ttidal-volume\tmL\n"
    );
    error(
        request(&["check", "biogears-8.2.0"], doc),
        "unsupported-request",
    );
    error(
        request(&["run", "pulse-4.4.0", "not-a-probe", "."], doc),
        "native-failure",
    );
    let alternate = String::from_utf8_lossy(doc).replace(
        "pulse-default-virtual-support-v1",
        "pulse-alternate-virtual-support-v1",
    );
    let receipt = request(&["check", "pulse-4.4.0"], alternate.as_bytes());
    assert!(receipt.status.success() && receipt.stderr.is_empty());
    assert!(String::from_utf8_lossy(&receipt.stdout).contains(
        "support-model\tpulse-alternate-virtual-support-v1\t1020\t2200\tno-care-settings"
    ));
    let extra = String::from_utf8_lossy(doc).replace("2200\nsample\t0", "2200\tsetting\nsample\t0");
    error(
        request(
            &["run", "pulse-4.4.0", "not-a-probe", "."],
            extra.as_bytes(),
        ),
        "invalid-document",
    );
}

#[test]
fn resolver_never_breaks_a_tie_or_claims_to_have_loaded_an_engine() {
    let doc =
        b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\nrequest\tnone\t0\t2000\n";
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg("resolve-stdin")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), doc).unwrap();
    drop(child.stdin.take());
    let resolved = child.wait_with_output().unwrap();
    assert!(resolved.status.success() && resolved.stderr.is_empty());
    assert_eq!(
        resolved.stdout,
        b"simumonde-provider-resolution-v1\tambiguous\t2\tdeclared-only\tnot-executed\ncandidate\tpulse-4.4.0\tbasic\ncandidate\tbiogears-8.2.0\tbasic\n"
    );
}

#[test]
fn configured_process_preflight_only_considers_explicit_provider_ids() {
    let run = |ids: &[&str], payload: &[u8]| invoke("resolve-configured-stdin", ids, payload);
    let pulse = "pulse-4.4.0";
    let bio = "biogears-8.2.0";
    let only = run(&[pulse], BASIC);
    assert!(only.status.success() && only.stderr.is_empty());
    assert_eq!(only.stdout,
        b"simumonde-provider-resolution-v1\tunique\t1\tdeclared-only\tnot-executed\ncandidate\tpulse-4.4.0\tbasic\n");
    let both = run(&[pulse, bio], BASIC);
    assert!(both.status.success() && both.stderr.is_empty());
    assert_eq!(both.stdout, run(&[bio, pulse], BASIC).stdout);
    assert!(
        both.stdout
            .starts_with(b"simumonde-provider-resolution-v1\tambiguous\t2\t")
    );
    let unavailable = run(&[bio], CONDITIONED);
    assert!(unavailable.status.success() && unavailable.stderr.is_empty());
    assert_eq!(
        unavailable.stdout,
        b"simumonde-provider-resolution-v1\tno-match\t0\tdeclared-only\tnot-executed\n"
    );
    error(run(&[], b""), "bad-invocation");
    error(run(&[pulse, bio, pulse], b""), "bad-invocation");
    error(run(&[pulse, pulse], BASIC), "invalid-catalog");
    error(run(&["not-a-provider"], b""), "unsupported-provider");
    error(run(&[pulse], b"unrecognized\n"), "invalid-document");
}

#[test]
fn process_run_refuses_ambiguity_and_never_switches_after_a_native_error() {
    let run = |entries: &[&str], payload: &[u8]| invoke("resolve-run-stdin", entries, payload);
    let pulse = "pulse-4.4.0";
    let bio = "biogears-8.2.0";
    let paths = [
        pulse,
        "must-not-execute-a",
        ".",
        bio,
        "must-not-execute-b",
        ".",
    ];
    error(run(&paths, BASIC), "ambiguous-provider");
    error(
        run(&[bio, "must-not-execute-b", "."], CONDITIONED),
        "no-provider-match",
    );
    error(run(&paths, CONDITIONED), "native-failure");
    error(run(&paths, b"not-a-scenario\n"), "invalid-document");
    error(
        run(&[pulse, ".", ".", pulse, ".", "."], BASIC),
        "invalid-catalog",
    );
    error(run(&[pulse, "."], b""), "bad-invocation");
    error(
        run(&[pulse, ".", ".", bio, ".", ".", "."], b""),
        "bad-invocation",
    );
}

#[test]
fn fluid_course_check_declares_pulse_only_and_never_admits_an_action() {
    let doc = b"simumonde-synthetic-fluid-course-v1\nprofile\tmale\t39\t1.76\t72\ninitial-state\tpulse-hydration-initial-state-v1\t0.1\nsample\t0\nsample\t1000\nsample\t60000\n";
    let ok = request(&["check", "pulse-4.4.0"], doc);
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert_eq!(
        ok.stdout, b"simumonde-request-check-v1\tpulse-4.4.0\tfluid-course\tcontract-only\tnot-executed\nfluid-model\tpulse-hydration-initial-state-v1\tinitial-state-only\tno-runtime-actions\nselected\tcore-temperature\tdegC\nselected\ttotal-fluid\tL\nselected\theart-rate\tper-min\n"
    );
    error(
        request(&["check", "biogears-8.2.0"], doc),
        "unsupported-request",
    );
    let mut action = doc.to_vec();
    action.extend(b"action\tnone\n");
    error(
        request(&["check", "pulse-4.4.0"], &action),
        "invalid-document",
    );
}

#[test]
fn airway_support_set_preflights_ordered_branches_and_declares_the_native_dependency() {
    let document = b"simumonde-synthetic-airway-support-set-v1\nprofile\tmale\t39\t1.76\t72\nevent\tpulse-airway-obstruction-v1\t1000\t0.3\nsupport-set\t4000\tpulse-showcase-inhaled-training-v1\tpulse-default-virtual-support-v1\nsample\t0\nsample\t1000\nsample\t4000\nsample\t30000\n";
    let ok = request(&["check", "pulse-4.4.0"], document);
    assert!(ok.status.success() && ok.stderr.is_empty());
    let receipt = String::from_utf8(ok.stdout).unwrap();
    assert!(receipt.contains("airway-support-set\tcontract-only\tnot-executed\n"));
    assert!(receipt.contains(
        "support-model\tpulse-showcase-inhaled-training-v1\nsupport-model\tpulse-default-virtual-support-v1\nrequires\tmatching-native-build-with-pinned-upstream-showcase\n"
    ));
    error(
        request(&["check", "biogears-8.2.0"], document),
        "unsupported-request",
    );
}

#[test]
fn study_catalog_cli_separates_declared_from_missing_native_installation() {
    let binary = env!("CARGO_BIN_EXE_simumonde-pulse-api-probe");
    let declared = std::process::Command::new(binary)
        .args(["study-catalog", "declared"])
        .output()
        .unwrap();
    assert!(declared.status.success() && declared.stderr.is_empty());
    let body = String::from_utf8(declared.stdout).unwrap();
    assert!(body.starts_with("simumonde-p01-study-catalog-v1\tpulse-4.4.0\tdeclared-only"));
    assert!(!body.contains("native-contract\t"));
    let absent = std::process::Command::new(binary)
        .args(["study-catalog", "configured", "not-a-probe", "."])
        .output()
        .unwrap();
    error(absent, "native-failure");
}

#[test]
fn renal_course_preflight_explicitly_declares_both_units_and_requires_pulse() {
    let doc = b"simumonde-synthetic-renal-course-v1\nprofile\tfemale\t41\t1.66\t62\ninitial-state\tnone\t0\nsample\t0\nsample\t1000\nsample\t2000\n";
    let ok = request(&["check", "pulse-4.4.0"], doc);
    assert!(ok.status.success() && ok.stderr.is_empty());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("\trenal-course\tcontract-only\tnot-executed\n"));
    assert!(receipt.ends_with(
        "selected\tglomerular-filtration\tmL/min\nselected\turine-production\tmL/min\n"
    ));
    error(
        request(&["check", "biogears-8.2.0"], doc),
        "unsupported-request",
    );
}

#[test]
fn stenosis_preflight_preserves_laterality_and_declares_renal_flow() {
    let doc = b"simumonde-synthetic-renal-stenosis-v1\nprofile\tfemale\t41\t1.66\t62\ninitial-state\tpulse-renal-stenosis-initial-v1\t0.25\t0.1\nsample\t0\nsample\t1000\nsample\t2000\n";
    let ok = request(&["check", "pulse-4.4.0"], doc);
    assert!(ok.status.success() && ok.stderr.is_empty());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("\trenal-stenosis\tcontract-only\tnot-executed\n"));
    assert!(receipt.contains("renal-model-parameters\t0.25\t0.1\tmodel-normalized\n"));
    assert!(receipt.ends_with("selected\trenal-blood-flow\tmL/min\n"));
    error(
        request(&["check", "biogears-8.2.0"], doc),
        "unsupported-request",
    );
}

#[test]
fn digestive_intake_preflight_declares_one_paired_causal_input() {
    let doc = b"simumonde-synthetic-digestive-intake-v1\nprofile\tmale\t39\t1.76\t72\ninitial-state\tnone\t0\nwater-input\t1000\t35\nsample\t0\nsample\t1000\nsample\t2000\n";
    let ok = request(&["check", "pulse-4.4.0"], doc);
    assert!(ok.status.success() && ok.stderr.is_empty());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("\tdigestive-intake-pair\tcontract-only\tnot-executed\n"));
    assert!(receipt.contains("\t1000\t35\tmL\tboundary-observed-before-input\n"));
    assert!(receipt.ends_with("selected\tstomach-water\tmL\n"));
    error(
        request(&["check", "biogears-8.2.0"], doc),
        "unsupported-request",
    );
}

#[test]
fn digestive_set_preflight_preserves_named_order_and_requires_native_driver() {
    let doc = b"simumonde-synthetic-digestive-intake-set-v1\nprofile\tmale\t39\t1.76\t72\ninitial-state\tnone\t0\narm\tearly\t1000\t30\narm\tlater\t2000\t35\nsample\t0\nsample\t1000\nsample\t2000\nsample\t10000\n";
    let ok = request(&["check", "pulse-4.4.0"], doc);
    assert!(ok.status.success() && ok.stderr.is_empty());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("\tdigestive-intake-set\tcontract-only\tnot-executed\n"));
    assert!(receipt.ends_with("required-native-driver\tdigestive-intake-pair\nreference\tno-input\nintake-arm\tearly\t1000\t30\tmL\tboundary-observed-before-input\nintake-arm\tlater\t2000\t35\tmL\tboundary-observed-before-input\n"));
    error(
        request(&["check", "biogears-8.2.0"], doc),
        "unsupported-request",
    );
}

#[test]
fn exercise_course_preflight_declares_biogears_and_both_chronological_controls() {
    let doc = b"simumonde-synthetic-exercise-course-v1\nprofile\tmale\t39\t1.76\t72\nexercise\t1000\t5000\t0.15\nsample\t0\nsample\t1000\nsample\t2000\nsample\t5000\nsample\t10000\n";
    let ok = request(&["check", "biogears-8.2.0"], doc);
    assert!(ok.status.success() && ok.stderr.is_empty());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("\texercise-course\tcontract-only\tnot-executed\n"));
    assert!(receipt.contains(
        "exercise-window\t1000\t5000\t0.15\tmodel-normalized\tboundary-observed-before-control\n"
    ));
    assert!(receipt.ends_with("selected\tmean-arterial-pressure\tmmHg\n"));
    error(
        request(&["check", "pulse-4.4.0"], doc),
        "unsupported-request",
    );
}

#[test]
fn same_exercise_model_course_preflights_explicitly_for_each_native_provider() {
    let doc = b"simumonde-synthetic-exercise-model-course-v1\nprofile\tmale\t39\t1.76\t72\nexercise\t1000\t5000\t0.15\nsample\t0\nsample\t1000\nsample\t2000\nsample\t5000\nsample\t10000\n";
    for provider in ["pulse-4.4.0", "biogears-8.2.0"] {
        let ok = request(&["check", provider], doc);
        assert!(ok.status.success() && ok.stderr.is_empty());
        let receipt = std::str::from_utf8(&ok.stdout).unwrap();
        assert!(receipt.contains(&format!(
            "\t{provider}\texercise-model-course\tcontract-only\tnot-executed\n"
        )));
        assert!(receipt.ends_with("selected\tmean-arterial-pressure\tmmHg\n"));
    }
}

#[test]
fn carbohydrate_course_preflight_declares_gastric_and_blood_units_separately() {
    let doc = b"simumonde-synthetic-carbohydrate-course-v1\nprofile\tmale\t39\t1.76\t72\ninitial-state\tnone\t0\ncarbohydrate-input\t1000\t12\nsample\t0\nsample\t1000\nsample\t120000\n";
    let ok = request(&["check", "pulse-4.4.0"], doc);
    assert!(ok.status.success() && ok.stderr.is_empty());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("\tcarbohydrate-course\tcontract-only\tnot-executed\n"));
    assert!(
        receipt.ends_with("selected\tgastric-carbohydrate\tg\nselected\tblood-glucose\tmg/dL\n")
    );
    error(
        request(&["check", "biogears-8.2.0"], doc),
        "unsupported-request",
    );
}

#[test]
fn neutral_experiment_dispatches_an_explicit_model_without_implicit_fallback() {
    let neutral = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tdigestive-water-v1\nparameter\twater-ml\t18\nparameter\tat-ms\t1000\nparameter\tinitial-hydration\t0\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\n";
    let legacy = b"simumonde-synthetic-digestive-intake-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-state\tnone\t0\nwater-input\t1000\t18\nsample\t0\nsample\t1000\nsample\t2000\n";
    let explicit = ["check", "pulse-4.4.0"];
    let result = request(&explicit, neutral);
    assert!(result.status.success());
    assert_eq!(result.stdout, request(&explicit, legacy).stdout);
    let resolve = ["pulse-4.4.0", "biogears-8.2.0"];
    let resolution = invoke("resolve-configured-stdin", &resolve, neutral);
    assert!(resolution.status.success());
    assert_eq!(
        resolution.stdout,
        invoke("resolve-configured-stdin", &resolve, legacy).stdout
    );
    let unknown = std::str::from_utf8(neutral)
        .unwrap()
        .replace("digestive-water-v1", "undeclared-model-v1");
    error(
        request(
            &["run", "pulse-4.4.0", "never-an-executable", "."],
            unknown.as_bytes(),
        ),
        "unsupported-model",
    );
    error(
        request(&["check", "biogears-8.2.0"], neutral),
        "unsupported-request",
    );
}

#[test]
fn fictional_copd_preflight_preserves_boundary_units_and_refuses_unmatched_provider() {
    let neutral = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tcopd-exacerbation-v1\nparameter\tinitial-bronchitis\t0.1\nparameter\tinitial-left\t0.08\nparameter\tinitial-right\t0.06\nparameter\tat-ms\t1000\nparameter\tevent-bronchitis\t0.35\nparameter\tevent-left\t0.22\nparameter\tevent-right\t0.18\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\n";
    let ok = request(&["check", "pulse-4.4.0"], neutral);
    assert!(ok.status.success());
    assert_eq!(ok.stdout, b"simumonde-request-check-v1\tpulse-4.4.0\tcopd-course\tcontract-only\tnot-executed\nevent-boundary\t1000\tsample-before-exacerbation\nrequired-native-driver\tcopd-course\nreference\tinitial-condition-no-exacerbation\nselected\theart-rate\tper-min\nselected\trespiratory-rate\tper-min\nselected\ttidal-volume\tmL\nselected\texpiratory-resistance\tcmH2O.s/L\n");
    error(
        request(
            &["run", "biogears-8.2.0", "never-an-executable", "."],
            neutral,
        ),
        "unsupported-request",
    );
}

#[test]
fn roundtrip_preflight_exposes_only_a_sampled_native_memory_checkpoint() {
    let request_body = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tcopd-roundtrip-audit-v1\nparameter\tinitial-bronchitis\t0.1\nparameter\tinitial-left\t0.08\nparameter\tinitial-right\t0.06\nparameter\tat-ms\t1000\nparameter\tevent-bronchitis\t0.35\nparameter\tevent-left\t0.22\nparameter\tevent-right\t0.18\nparameter\tcheckpoint-ms\t2000\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t30000\n";
    let receipt = request(&["check", "pulse-4.4.0"], request_body);
    assert!(receipt.status.success());
    let receipt = std::str::from_utf8(&receipt.stdout).unwrap();
    assert!(receipt.contains("\tcopd-roundtrip\tcontract-only\tnot-executed\n"));
    assert!(receipt.contains("\ncheckpoint-boundary\t2000\tnative-memory-only\tno-state-export\n"));
    assert!(receipt.contains("\nreference\tcontinuous-event-arm\n"));
    error(
        request(
            &["run", "biogears-8.2.0", "never-an-executable", "."],
            request_body,
        ),
        "unsupported-request",
    );
    let bad = std::str::from_utf8(request_body)
        .unwrap()
        .replace("checkpoint-ms\t2000", "checkpoint-ms\t30000");
    error(
        request(
            &["run", "pulse-4.4.0", "never-an-executable", "."],
            bad.as_bytes(),
        ),
        "invalid-document",
    );
}

#[test]
fn fictional_copd_support_preflights_two_different_mechanisms_without_native_execution() {
    let payload = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tcopd-support-comparison-v1\nparameter\tinitial-bronchitis\t0.1\nparameter\tinitial-left\t0.08\nparameter\tinitial-right\t0.06\nparameter\tat-ms\t1000\nparameter\tevent-bronchitis\t0.35\nparameter\tevent-left\t0.22\nparameter\tevent-right\t0.18\nparameter\tsupport-ms\t2000\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t30000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("\tcopd-support-comparison\tcontract-only\tnot-executed\n"));
    assert!(receipt.contains("boundaries\t1000\t2000\tobserved-before-actions\n"));
    for preset in [
        "no-support",
        "pulse-default-virtual-support-v1",
        "pulse-showcase-inhaled-training-v1",
    ] {
        assert!(receipt.contains(&format!("support-model\t{preset}\n")));
    }
    error(
        request(
            &["run", "biogears-8.2.0", "never-an-executable", "."],
            payload,
        ),
        "unsupported-request",
    );
}

#[test]
fn one_fictional_asthma_payload_checks_both_providers_without_fallback() {
    let payload = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tasthma-grid-v1\nparameter\tonset-ms\t1000\nparameter\twithdrawal-ms\t20000\nparameter\tmodel-coefficient\t0.33\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t20000\nsample-ms\t60000\n";
    for provider in ["pulse-4.4.0", "biogears-8.2.0"] {
        let ok = request(&["check", provider], payload);
        assert!(ok.status.success());
        let receipt = std::str::from_utf8(&ok.stdout).unwrap();
        assert!(receipt.contains(&format!(
            "\t{provider}\tasthma-grid\tcontract-only\tnot-executed\n"
        )));
        assert!(receipt.contains("reference\tindependent-same-provider-no-event\n"));
    }
    let out = invoke("resolve-stdin", &[], payload);
    assert!(
        std::str::from_utf8(&out.stdout)
            .unwrap()
            .starts_with("simumonde-provider-resolution-v1\tambiguous\t2\t")
    );
    let bad = std::str::from_utf8(payload)
        .unwrap()
        .replace("withdrawal-ms\t20000", "withdrawal-ms\t21000");
    error(
        request(
            &["run", "pulse-4.4.0", "never-an-executable", "."],
            bad.as_bytes(),
        ),
        "invalid-document",
    );
}

#[test]
fn ambient_course_neutral_input_preflights_only_the_matching_thermal_provider() {
    let payload = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tambient-temperature-course-v1\nparameter\tonset-ms\t1000\nparameter\treturn-ms\t30000\nparameter\tambient-delta-degc\t-3\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t30000\nsample-ms\t60000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("\tambient-course\tcontract-only\tnot-executed\n"));
    assert!(
        receipt.contains("ambient-window\t1000\t30000\t-3\tdegC\tsample-before-ambient-change\n")
    );
    assert!(receipt.contains("selected\tconvective-heat-loss\tW\n"));
    error(
        request(
            &["run", "biogears-8.2.0", "never-an-executable", "."],
            payload,
        ),
        "unsupported-request",
    );
}

#[test]
fn study_readiness_does_not_promote_a_declared_driver_to_installed() {
    let input=b"simumonde-synthetic-asthma-grid-v1\nprofile\tfemale\t43\t1.68\t65\nasthma-window\t1000\t20000\t0.3\nsample\t0\nsample\t1000\nsample\t20000\nsample\t60000\n";
    for id in ["pulse-4.4.0", "biogears-8.2.0"] {
        let out = invoke("study-check-stdin", &[id], input);
        assert!(out.status.success());
        assert_eq!(out.stdout,format!("simumonde-native-study-readiness-v1\t{id}\tasthma-grid\tasthma-grid\tnative-disabled\tno-model-executed\n").as_bytes());
        let missing = invoke(
            "study-check-stdin",
            &[id, "never-an-executable", "."],
            input,
        );
        assert!(missing.status.success());
        assert!(
            missing
                .stdout
                .ends_with(b"\tnative-unavailable\tno-model-executed\n")
        );
    }
}

#[test]
fn shunt_preflight_lists_partial_pressures_separately_and_requires_pulse() {
    let payload = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tpulmonary-shunt-window-v1\nparameter\tonset-ms\t1000\nparameter\twithdrawal-ms\t30000\nparameter\tmodel-coefficient\t0.38\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t30000\nsample-ms\t60000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("model-coefficient-not-shunt-fraction\n"));
    for key in [
        "arterial-oxygen-partial-pressure",
        "venous-oxygen-partial-pressure",
        "arterial-carbon-dioxide-partial-pressure",
    ] {
        assert!(receipt.contains(&format!("selected\t{key}\tmmHg\n")));
    }
    assert!(receipt.contains("selected\tcardiac-output\tL/min\n"));
    let unconfigured = invoke("study-check-stdin", &["pulse-4.4.0"], payload);
    assert!(unconfigured.status.success());
    assert!(
        unconfigured
            .stdout
            .ends_with(b"\tshunt-course\tshunt-course\tnative-disabled\tno-model-executed\n")
    );
    error(
        request(
            &["run", "biogears-8.2.0", "never-an-executable", "."],
            payload,
        ),
        "unsupported-request",
    );
}

#[test]
fn inhaled_exposure_preflight_requires_pinned_native_asset_and_refuses_dose_fields() {
    let payload=b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tinhaled-exposure-study-v1\nparameter\tfixture-ms\t1000\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t10000\nsample-ms\t180000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("requires\tmatching-native-build-with-pinned-upstream-showcase\n"));
    assert!(receipt.contains("selected\tplasma-concentration\tug/L\n"));
    assert!(receipt.contains("unavailable\tnot-zero\n"));
    let bad = std::str::from_utf8(payload)
        .unwrap()
        .replace("sample-ms\t0", "parameter\tdose\t1\nsample-ms\t0");
    error(
        request(
            &["run", "pulse-4.4.0", "never-an-executable", "."],
            bad.as_bytes(),
        ),
        "invalid-document",
    );
}

#[test]
fn fibrosis_preflight_requires_pulse_and_disallows_clinical_stage_as_input() {
    let payload = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tfibrosis-exercise-factors-v1\nparameter\tinitial-fibrosis\t0.3\nparameter\tonset-ms\t1000\nparameter\twithdrawal-ms\t30000\nparameter\texercise-level\t0.23\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t30000\nsample-ms\t60000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("reference\tindependent-rest-per-condition\n"));
    assert!(receipt.contains("model-coefficient-not-clinical-stage\n"));
    assert!(receipt.contains("selected\tpulmonary-ventilation\tL/min\n"));
    let disabled = invoke("study-check-stdin", &["pulse-4.4.0"], payload);
    assert!(disabled.status.success());
    assert!(disabled.stdout.ends_with(
        b"\tfibrosis-exercise\tfibrosis-exercise\tnative-disabled\tno-model-executed\n"
    ));
    assert!(
        !request(&["check", "biogears-8.2.0"], payload)
            .status
            .success()
    );
    let bad = std::str::from_utf8(payload)
        .unwrap()
        .replace("parameter\tinitial-fibrosis", "parameter\tclinical-stage");
    assert!(
        !request(&["check", "pulse-4.4.0"], bad.as_bytes())
            .status
            .success()
    );
}

#[test]
fn fibrosis_support_preflight_lists_fixed_arms_and_refuses_prescription_parameters() {
    let payload = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tfibrosis-support-study-v1\nparameter\tinitial-fibrosis\t0.3\nparameter\tsupport-ms\t1000\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t30000\nsample-ms\t60000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert_eq!(receipt.matches("comparison-arm\t").count(), 3);
    assert!(receipt.contains("requires\tmatching-native-build-with-pinned-upstream-showcase\n"));
    let disabled = invoke("study-check-stdin", &["pulse-4.4.0"], payload);
    assert!(disabled.status.success());
    assert!(
        disabled.stdout.ends_with(
            b"\tfibrosis-support\tfibrosis-support\tnative-disabled\tno-model-executed\n"
        )
    );
    assert!(
        !request(&["check", "biogears-8.2.0"], payload)
            .status
            .success()
    );
    let bad = std::str::from_utf8(payload)
        .unwrap()
        .replace("sample-ms\t0", "parameter\tdose\t1\nsample-ms\t0");
    assert!(
        !request(&["check", "pulse-4.4.0"], bad.as_bytes())
            .status
            .success()
    );
}

#[test]
fn fibrosis_restore_preflight_exposes_only_an_in_memory_deviation_audit() {
    let payload = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tfibrosis-support-restore-audit-v1\nparameter\tinitial-fibrosis\t0.3\nparameter\tsupport-ms\t1000\nparameter\tcheckpoint-ms\t10000\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t10000\nsample-ms\t60000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(
        receipt.contains("checkpoint-audit\t1000\t10000\tnative-memory-only\tno-state-export\n")
    );
    assert!(receipt.contains("no-tolerance-or-equivalence-assumed\n"));
    let disabled = invoke("study-check-stdin", &["pulse-4.4.0"], payload);
    assert!(disabled.status.success());
    assert!(disabled.stdout.ends_with(b"\tfibrosis-support-restore\tfibrosis-support-restore\tnative-disabled\tno-model-executed\n"));
    assert!(
        !request(&["check", "biogears-8.2.0"], payload)
            .status
            .success()
    );
}

#[test]
fn fibrosis_workload_preflight_refuses_unmatched_external_comparison() {
    let payload = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tfibrosis-exercise-workload-v1\nparameter\tinitial-fibrosis\t0.3\nparameter\tonset-ms\t1000\nparameter\twithdrawal-ms\t30000\nparameter\texercise-level\t0.23\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t30000\nsample-ms\t60000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("required-native-driver\tfibrosis-workload\n"));
    assert!(receipt.contains(
        "external-cohort-comparison\tnot-qualified\texternal-mechanical-workload-not-established\n"
    ));
    assert!(receipt.contains("selected\tmetabolic-power\tW\n"));
    let disabled = invoke("study-check-stdin", &["pulse-4.4.0"], payload);
    assert!(disabled.stdout.ends_with(
        b"\tfibrosis-workload\tfibrosis-workload\tnative-disabled\tno-model-executed\n"
    ));
    let bad = std::str::from_utf8(payload)
        .unwrap()
        .replace("sample-ms\t0", "parameter\tcohort-watts\t60\nsample-ms\t0");
    assert!(
        !request(&["check", "pulse-4.4.0"], bad.as_bytes())
            .status
            .success()
    );
}

#[test]
fn fibrosis_process_restore_rejects_external_state_and_does_not_claim_equivalence() {
    let payload = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tfibrosis-process-restore-audit-v1\nparameter\tinitial-fibrosis\t0.3\nparameter\tsupport-ms\t1000\nparameter\tcheckpoint-ms\t2000\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t3000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("required-native-driver\tfibrosis-process-restore\n"));
    assert!(receipt.contains("private-native-process-pipe\tno-state-export\n"));
    assert!(receipt.contains("no-tolerance-or-equivalence-assumed\n"));
    let disabled = invoke("study-check-stdin", &["pulse-4.4.0"], payload);
    assert!(disabled.stdout.ends_with(b"\tfibrosis-process-restore\tfibrosis-process-restore\tnative-disabled\tno-model-executed\n"));
    for field in ["checkpoint-path", "state-bytes"] {
        let bad = std::str::from_utf8(payload).unwrap().replace(
            "sample-ms\t0",
            &format!("parameter\t{field}\t123\nsample-ms\t0"),
        );
        assert!(
            !request(&["check", "pulse-4.4.0"], bad.as_bytes())
                .status
                .success()
        );
    }
}

#[test]
fn rhythm_preflight_accepts_only_fixed_simulation_commands_not_ecg_or_treatment() {
    let payload = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tsinus-rhythm-transition-v1\nparameter\tonset-ms\t30000\nparameter\treset-ms\t150000\nsample-ms\t0\nsample-ms\t30000\nsample-ms\t150000\nsample-ms\t390000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("reference\tindependent-native-no-command\n"));
    assert!(receipt.contains("selected\treported-rhythm\tmodel-category\n"));
    assert!(receipt.contains("commands-are-not-observations\tno-ecg-or-treatment\n"));
    assert!(
        !request(&["check", "biogears-8.2.0"], payload)
            .status
            .success()
    );
    for name in ["shock", "drug", "ecg"] {
        let bad = std::str::from_utf8(payload).unwrap().replace(
            "sample-ms\t0",
            &format!("parameter\t{name}\t123\nsample-ms\t0"),
        );
        assert!(
            !request(&["check", "pulse-4.4.0"], bad.as_bytes())
                .status
                .success()
        );
    }
}

#[test]
fn workload_support_preflight_refuses_device_and_preserves_a_sampled_control() {
    let payload = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tfibrosis-workload-support-v1\nparameter\tinitial-fibrosis\t0.3\nparameter\tonset-ms\t1000\nparameter\tsupport-ms\t20000\nparameter\twithdrawal-ms\t50000\nparameter\texercise-level\t0.23\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t20000\nsample-ms\t50000\nsample-ms\t90000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("reference\tindependent-same-exercise-no-support\n"));
    assert!(receipt.contains("exercise-withdrawal\tdoes-not-withdraw-support\n"));
    assert!(receipt.contains("external-mechanical-workload-not-established\n"));
    assert!(
        !request(&["check", "biogears-8.2.0"], payload)
            .status
            .success()
    );
    let bad = std::str::from_utf8(payload).unwrap().replace(
        "sample-ms\t0",
        "parameter\tdevice-flow-lpm\t2\nsample-ms\t0",
    );
    assert!(
        !request(&["check", "pulse-4.4.0"], bad.as_bytes())
            .status
            .success()
    );
}

#[test]
fn fictional_timeline_api_preflight_accepts_authored_order_and_refuses_unmodeled_control() {
    let payload = b"simumonde-fictional-native-timeline-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-fibrosis\t0.3\ncommand\t1000\texercise-level\t0.23\ncommand\t2000\tshunt-model-coefficient\t0.2\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t3000\n";
    let ok = request(&["check", "pulse-4.4.0"], payload);
    assert!(ok.status.success());
    let receipt = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(receipt.contains("reference\tindependent-native-no-command\n"));
    assert!(receipt.contains("comparison\tmixed-program-not-isolated-effect\n"));
    assert!(receipt.contains("scheduled-command\t2000\tshunt-model-coefficient\t0.2\n"));
    assert!(
        !request(&["check", "biogears-8.2.0"], payload)
            .status
            .success()
    );
    let unavailable = invoke("study-check-stdin", &["pulse-4.4.0"], payload);
    assert!(unavailable.stdout.ends_with(b"\tfictional-native-timeline\tfictional-native-timeline\tnative-disabled\tno-model-executed\n"));
    let bad = std::str::from_utf8(payload)
        .unwrap()
        .replace("shunt-model-coefficient", "oxygen-flow");
    assert!(
        !request(&["check", "pulse-4.4.0"], bad.as_bytes())
            .status
            .success()
    );
}

#[test]
fn shared_factorial_route_declares_pulse_arms_and_refuses_other_models_and_providers() {
    let source = "simumonde-fictional-native-shunt-factorial-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-fibrosis\t0.19\ncommand\t2000\tshunt-model-coefficient\t0.29\ncommand\t18000\tfixed-virtual-support\t-\ncommand\t50000\tshunt-model-coefficient\t0\nsample-ms\t0\nsample-ms\t2000\nsample-ms\t12000\nsample-ms\t18000\nsample-ms\t30000\nsample-ms\t50000\nsample-ms\t65000\nsample-ms\t90000\n";
    let ok = request(&["check", "pulse-4.4.0"], source.as_bytes());
    assert!(ok.status.success());
    let text = std::str::from_utf8(&ok.stdout).unwrap();
    assert!(text.contains("fictional-shunt-factorial\tcontract-only\tnot-executed"));
    assert!(text.contains("primary-factor\tshunt\t2000\t0.29\tmodel-only\n"));
    assert!(text.contains("primary-withdrawal\t50000\tsupport-command-not-withdrawn\n"));
    assert!(text.contains("comparison\tfour-independent-arms\twithin-model-only\n"));
    assert!(text.contains("comparison-arm\tshunt-only\n"));
    assert!(!text.contains("comparison-arm\texercise-only"));
    let disabled = invoke("study-check-stdin", &["pulse-4.4.0"], source.as_bytes());
    assert!(disabled.status.success());
    assert!(disabled.stdout.ends_with(b"\tfictional-shunt-factorial\tfictional-native-timeline\tnative-disabled\tno-model-executed\n"));
    for (provider, text) in [
        ("biogears-8.2.0", source.to_string()),
        (
            "pulse-4.4.0",
            source.replace("shunt-model-coefficient", "dose-mg"),
        ),
        (
            "pulse-4.4.0",
            source.replace("fixed-virtual-support\t-", "fixed-virtual-support\t1"),
        ),
    ] {
        let out = request(
            &["run", provider, "/absent-binary", "/absent-assets"],
            text.as_bytes(),
        );
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(
            !std::str::from_utf8(&out.stderr)
                .unwrap()
                .contains("native-failure")
        );
    }
}

#[test]
fn neutral_shunt_factorial_preserves_explicit_case_order_and_rejects_unsupported_inputs() {
    let source = "simumonde-fictional-experiment-v1\nprofile\tmale\t39\t1.76\t72\nmodel\tpulmonary-shunt-support-factors-v1\nparameter\tshunt-withdrawal-ms\t52000\nparameter\tshunt-onset-ms\t10000\nparameter\tshunt-model-coefficient\t0.27\nparameter\tsupport-ms\t3000\nparameter\tinitial-fibrosis\t0.24\nsample-ms\t0\nsample-ms\t3000\nsample-ms\t6000\nsample-ms\t10000\nsample-ms\t28000\nsample-ms\t52000\nsample-ms\t68000\nsample-ms\t92000\n";
    let out = request(&["check", "pulse-4.4.0"], source.as_bytes());
    assert!(out.status.success());
    let text = std::str::from_utf8(&out.stdout).unwrap();
    assert!(text.contains("fictional-shunt-factorial\tcontract-only\tnot-executed"));
    assert!(text.contains("primary-factor\tshunt\t10000\t0.27\tmodel-only\n"));
    assert!(text.contains("fixed-virtual-support\t3000\tno-dose-or-device-input\n"));
    for nonmodel in [
        source.replace("shunt-model-coefficient", "cancer-stage"),
        source.replace("shunt-withdrawal-ms", "drug-dose"),
        source.replace("support-ms\t3000", "support-ms\t10000"),
        source.replace("support-ms\t3000", "support-ms\t3e3"),
        source.replace("shunt-withdrawal-ms\t52000", "shunt-withdrawal-ms\t6000"),
    ] {
        let out = request(
            &["run", "pulse-4.4.0", "/absent-binary", "/absent-assets"],
            nonmodel.as_bytes(),
        );
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(
            !std::str::from_utf8(&out.stderr)
                .unwrap()
                .contains("native-failure")
        );
    }
}

#[test]
fn shared_local_router_refuses_cross_family_and_wrong_engine_before_opening_paths() {
    let source = b"simumonde-fictional-study-router-v1\nengine\tphysicell-1.14.2\n\nsimumonde-fictional-tissue-assay-v1\nseed-left\t17\nseed-right\t29\nhorizon-min\t120\n";
    let ok = invoke("local-study-check-stdin", &[], source);
    assert!(ok.status.success());
    assert!(ok.stdout.starts_with(b"simumonde-fictional-study-route-v1\tphysicell-1.14.2\tseed-sensitivity-only-not-treatment\tcontract-only-not-executed\tno-fallback-no-coupling\n"));
    let text = std::str::from_utf8(source).unwrap();
    for bad in [
        text.replace("physicell-1.14.2", "pulse-4.4.0"),
        text.replace("physicell-1.14.2", "automatic"),
        text.replace("seed-right", "treatment-mg"),
    ] {
        let out = invoke("local-study-run-stdin", &["/absent"], bad.as_bytes());
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(
            !std::str::from_utf8(&out.stderr)
                .unwrap()
                .contains("operator-path")
        );
    }
    let missing = invoke("local-study-run-stdin", &[], source);
    assert!(!missing.status.success() && missing.stdout.is_empty());
    assert!(
        std::str::from_utf8(&missing.stderr)
            .unwrap()
            .contains("wrong-runtime-arguments-for-selected-engine")
    );
}

#[test]
fn shared_cellml_router_preflights_without_a_vendor_or_implicit_fallback() {
    let request = concat!(
        "simumonde-fictional-study-router-v1\nengine\tlibopencor-1.20261113.0\n\n",
        "simumonde-cellml-passive-request-v1\nexchange\treversible\n",
        "initial-permille\t940\t60\nrate-permille-per-second\t400\t325\ngrid\t500\t8\n"
    );
    let ok = invoke("local-study-check-stdin", &[], request.as_bytes());
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert_eq!(
        ok.stdout,
        concat!(
            "simumonde-fictional-study-route-v1\tlibopencor-1.20261113.0\t",
            "dimensionless-conservative-mathematics-only\tcontract-only-not-executed\tno-fallback-no-coupling\n",
            "simumonde-cellml-passive-preflight-v1\t1.20261113.0\t",
            "dimensionless-conservative-mathematics-only\treversible\t500\t8\tnot-executed\n"
        ).as_bytes()
    );
    for malformed in [
        request.replace("libopencor-1.20261113.0", "auto"),
        request.replace("libopencor-1.20261113.0", "pulse-4.4.0"),
        request.replace("initial-permille", "patient-mass"),
        format!("{request}source\tmodel.cellml\n"),
    ] {
        let decline = invoke(
            "local-study-run-stdin",
            &["/absent", "/absent", "/absent"],
            malformed.as_bytes(),
        );
        assert!(!decline.status.success() && decline.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&decline.stderr).contains("operator-path"));
    }
    let missing = invoke("local-study-run-stdin", &[], request.as_bytes());
    assert!(!missing.status.success() && missing.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&missing.stderr)
            .contains("wrong-runtime-arguments-for-selected-engine")
    );
}

#[test]
fn shared_reviewed_cellml_router_exposes_an_opt_in_observation_study_and_rejects_mismatched_pin_before_worker()
 {
    let pin = "a".repeat(64);
    let alternative = "b".repeat(64);
    let request = format!(
        "simumonde-fictional-study-router-v1\nengine\tlibopencor-reviewed-series-1.20261113.0\n\nsimumonde-cellml-reviewed-series-request-v1\nreviewed-profile-sha256\t{pin}\ngrid-ms\t50\t4\nobserve\taortic-pressure\tpa\n"
    );
    let ready = invoke("local-study-check-stdin", &[], request.as_bytes());
    assert!(ready.status.success() && ready.stderr.is_empty());
    let response = String::from_utf8(ready.stdout).unwrap();
    assert!(response.contains("contract-only-not-executed\tno-fallback-no-coupling"));
    assert!(response.contains("profile-not-loaded\tno-model-executed"));
    assert!(response.ends_with("grid-ms\t50\t4\nobserve\taortic-pressure\tpa\n"));
    let arguments = [
        "/absent",
        "/absent",
        "/absent",
        "/absent",
        "/absent",
        &alternative,
        "/absent",
    ];
    let mismatched = invoke("local-study-run-stdin", &arguments, request.as_bytes());
    assert!(!mismatched.status.success() && mismatched.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&mismatched.stderr)
            .contains("operator-reviewed-cellml-profile-pin-mismatch")
    );
    let mut excess = arguments.to_vec();
    excess.push("must-not-be-ignored");
    let wrong = invoke("local-study-run-stdin", &excess, request.as_bytes());
    assert!(!wrong.status.success() && wrong.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&wrong.stderr)
            .contains("wrong-runtime-arguments-for-selected-engine")
    );
    for rejected in [
        request.replace(
            "libopencor-reviewed-series-1.20261113.0",
            "libopencor-1.20261113.0",
        ),
        request.replace("aortic-pressure\tpa", "aortic-pressure\tmmhg"),
        format!("{request}condition\tclinical\n"),
    ] {
        let q = invoke("local-study-check-stdin", &[], rejected.as_bytes());
        assert!(!q.status.success() && q.stdout.is_empty());
    }
}

#[test]
fn shared_reviewed_cellml_router_exposes_explicit_time_zero_settings_without_applying_them_in_preflight()
 {
    let pin = "a".repeat(64);
    let req = format!(
        "simumonde-fictional-study-router-v1\nengine\tlibopencor-reviewed-series-1.20261113.0\n\nsimumonde-cellml-reviewed-initial-series-request-v1\nreviewed-profile-sha256\t{pin}\ngrid-ms\t100\t1\ninitial-micro\ta-source\tdimensionless\t125000\nobserve\taortic-pressure\tpa\n"
    );
    let ready = invoke("local-study-check-stdin", &[], req.as_bytes());
    assert!(ready.status.success() && ready.stderr.is_empty());
    let reply = String::from_utf8(ready.stdout).unwrap();
    assert!(reply.contains("profile-not-loaded\tno-model-executed"));
    assert!(reply.contains("initial-micro\ta-source\tdimensionless\t125000"));
    assert!(!reply.contains("applied-initial-micro"));
    for malformed in [
        req.replace(
            "simumonde-cellml-reviewed-initial-series-request-v1",
            "simumonde-cellml-reviewed-series-request-v1",
        ),
        req.replace("125000", "-0"),
        req.replace("initial-micro", "setting-after-tick"),
        req.replace(
            "libopencor-reviewed-series-1.20261113.0",
            "libopencor-1.20261113.0",
        ),
    ] {
        let q = invoke("local-study-check-stdin", &[], malformed.as_bytes());
        assert!(!q.status.success() && q.stdout.is_empty());
    }
}

#[test]
fn shared_reviewed_cellml_router_exposes_nonzero_clock_without_reset_checkpoint_or_fallback() {
    let pin = "a".repeat(64);
    let req = format!(
        "simumonde-fictional-study-router-v1\nengine\tlibopencor-reviewed-series-1.20261113.0\n\nsimumonde-cellml-reviewed-offset-segment-request-v1\nreviewed-profile-sha256\t{pin}\nsegment-start-ms\t1000\ngrid-ms\t100\t1\ninitial-micro\ta-source\tdimensionless\t900000\nobserve\taortic-pressure\tpa\n"
    );
    let ready = invoke("local-study-check-stdin", &[], req.as_bytes());
    assert!(ready.status.success() && ready.stderr.is_empty());
    let reply = String::from_utf8(ready.stdout).unwrap();
    assert!(reply.contains("profile-not-loaded\tno-model-executed"));
    assert!(reply.contains("segment-start-ms\t1000\ngrid-ms\t100\t1"));
    assert!(!reply.contains("applied-initial-micro"));
    let catalog = invoke("local-study-catalog", &[], b"");
    assert!(catalog.status.success());
    assert!(
        String::from_utf8(catalog.stdout)
            .unwrap()
            .contains("operator-reviewed-absolute-clock-fresh-segment")
    );
    for malformed in [
        req.replace("segment-start-ms\t1000", "segment-start-ms\t0"),
        req.replace("segment-start-ms\t1000", "segment-start-ms\t60100"),
        req.replace("segment-start-ms", "restore-checkpoint"),
        req.replace(
            "simumonde-cellml-reviewed-offset-segment-request-v1",
            "simumonde-cellml-reviewed-initial-series-request-v1",
        ),
        req.replace(
            "libopencor-reviewed-series-1.20261113.0",
            "libopencor-1.20261113.0",
        ),
    ] {
        let q = invoke("local-study-check-stdin", &[], malformed.as_bytes());
        assert!(!q.status.success() && q.stdout.is_empty());
    }
}
