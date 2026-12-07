use simumonde_pulse_api_probe::physipkpd_handoff::{ENGINE, SCHEMA, parse, verify};
use std::fmt::Write as _;
use std::io::Write as _;
use std::process::{Command, Output, Stdio};

fn invoke(mode: &str, body: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let sent = child.stdin.take().unwrap().write_all(body.as_bytes());
    let out = child.wait_with_output().unwrap();
    assert!(sent.is_ok() || !out.status.success());
    out
}

fn raw() -> String {
    format!("{SCHEMA}\ninitial\t8\nretention-ppm\t875000\nhandoff-tick\t4\n")
}

#[test]
fn shared_physipkpd_route_is_explicitly_cell_free_and_has_no_provider_fallback() {
    let body = format!(
        "simumonde-fictional-study-router-v1\nengine\t{ENGINE}\n\n{}",
        raw()
    );
    let valid = invoke("local-study-check-stdin", &body);
    assert!(valid.status.success(), "{:?}", valid.stderr);
    let response = String::from_utf8(valid.stdout).unwrap();
    assert!(response.contains("contract-only-not-executed"));
    assert!(response.contains("no-fallback-explicit-numerical-handoff"));
    assert!(response.contains("handoff-tick\t4"));
    for bad in [
        body.replace(ENGINE, "physicell-1.14.2"),
        body.replace("initial", "model"),
        format!("{body}disease\tfictional\n"),
    ] {
        let refused = invoke("local-study-check-stdin", &bad);
        assert!(refused.stdout.is_empty() && !refused.status.success());
    }
    let missing = invoke("local-study-run-stdin", &body);
    assert!(missing.stdout.is_empty() && !missing.status.success());
}

fn mathematical_fixture(damaged: bool) -> String {
    let mut out = "simumonde-physipkpd-biofvm-native-v1\t1.14.2\t23e121a16d19\tno-events\ninitial\t8\nretention-ppm\t875000\nhandoff-tick\t4\nscope\tone-moving-quarter\tvoxel-2\tinterval-before-move\tunitless\n".to_owned();
    let mut ref_source = 8.0;
    let mut src = 8.0;
    let mut old = [0.0; 8];
    for tick in 0..=8 {
        if tick > 0 {
            src *= 0.875;
            ref_source *= 0.875;
        }
        let mut current = old;
        // A solver-independent, convergent Jacobi iteration for a fixture.
        for _ in 0..40 {
            let previous = current;
            for i in 0_usize..8 {
                let (neighbors, level) = if i == 0 {
                    (previous[1], 1.0)
                } else if i == 7 {
                    (previous[6], 1.0)
                } else {
                    (previous[i - 1] + previous[i + 1], 2.0)
                };
                current[i] = (old[i] + neighbors / 32.0) / (1.0 + level / 32.0);
            }
        }
        let moved = if tick == 4 { src / 4.0 } else { 0.0 };
        current[2] += moved;
        write!(
            out,
            "sample\t{tick}\t{ref_source}\t{src}\t{}\t{moved}",
            src - moved
        )
        .unwrap();
        src -= moved;
        old = current;
        if damaged && tick == 7 {
            // Same total, wrong spatial state: mass alone must not pass.
            current[2] -= 0.0001;
            current[3] += 0.0001;
        }
        for v in current.into_iter().chain([0.0; 8]) {
            write!(out, "\t{v:.17e}").unwrap();
        }
        out.push('\n');
    }
    out.push_str("complete\t9\t8\tno-cells-no-clinical-inference\n");
    out
}

#[test]
fn rust_handoff_verifier_refuses_conserved_but_spatially_inconsistent_and_late_damaged_traces() {
    let plan = parse(raw().as_bytes()).unwrap();
    let ok = mathematical_fixture(false);
    assert_eq!(verify(plan, ok.as_bytes()).unwrap().numerical_values, 180);
    let changed = mathematical_fixture(true);
    assert!(verify(plan, changed.as_bytes()).is_none());
    let late = ok.replace("sample\t8", "sample\t7");
    assert!(verify(plan, late.as_bytes()).is_none());
}
