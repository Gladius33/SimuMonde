use std::process::Command;

fn run(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(arguments)
        .output()
        .unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 1e-12, "{actual} != {expected}");
}

fn value(lines: &[&str], key: &str) -> f64 {
    lines
        .iter()
        .find_map(|line| line.strip_prefix(key))
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn actual_subprocess_matches_exact_binary_fraction_recurrences_and_areas() {
    let output = run(&["synthetic-feedback"]);
    assert!(output.status.success());
    assert_eq!(output.stdout, run(&["synthetic-feedback"]).stdout);
    let document = String::from_utf8(output.stdout).unwrap();
    let lines = document.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 14);
    assert_eq!(
        lines[..4],
        [
            "schema=1",
            "fixture=synthetic-feedback",
            "intended_use=fictional-simulation",
            "release_ms=1000"
        ]
    );
    close(value(&lines, "open_peak_l="), 0.5);
    close(value(&lines, "corrected_peak_l="), 0.5);
    // Closed form, fixed one-second bins, 0.5 and 0.25 contraction.
    close(value(&lines, "open_area_l_s="), 0.703125);
    close(value(&lines, "corrected_area_l_s="), 0.4150390625);
    for (index, line) in lines[9..].iter().enumerate() {
        let c = line.split('\t').collect::<Vec<_>>();
        assert_eq!(c.len(), 6);
        assert_eq!(c[0].parse::<usize>().unwrap(), 1000 * (index + 1));
        let expected_open = 0.5_f64.powi(index as i32 + 1);
        let expected_corrected = 0.5 * 0.25_f64.powi(index as i32);
        let expected_command = if index == 0 {
            1.0
        } else {
            -0.25_f64.powi(index as i32)
        };
        close(c[3].parse().unwrap(), expected_command);
        close(c[4].parse().unwrap(), expected_open);
        close(c[5].parse().unwrap(), expected_corrected);
    }
}

#[test]
fn arguments_are_not_an_interface_for_tuning_or_clinical_inputs() {
    let result = run(&["synthetic-feedback", "1.25"]);
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
}
