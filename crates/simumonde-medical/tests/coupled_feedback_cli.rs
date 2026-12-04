use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-medical"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn coupled_branches_share_the_first_state_and_publish_exact_budgets() {
    let output = run(&["coupled-feedback"]);
    assert!(output.status.success());
    assert_eq!(output.stdout, run(&["coupled-feedback"]).stdout);
    let s = String::from_utf8(output.stdout).unwrap();
    let lines = s.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 15);
    assert_eq!(lines[2], "intended_use=fictional-simulation");
    let rows = lines[5..]
        .iter()
        .map(|row| row.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(rows[0][1..], rows[1][1..]);
    for (index, pair) in rows.chunks_exact(2).enumerate() {
        assert_eq!(pair[0][0], "open");
        assert_eq!(pair[1][0], "corrected");
        for row in pair {
            assert_eq!(row[1].parse::<usize>().unwrap(), 1000 * (index + 1));
            let (air, fluid) = (
                row[7].parse::<u64>().unwrap(),
                row[8].parse::<u64>().unwrap(),
            );
            assert_eq!(air + fluid, 100);
            assert_eq!(row[9], "100");
        }
    }
    assert!(rows.chunks_exact(2).skip(1).any(|p| p[0][6] != p[1][6]));
}

#[test]
fn the_fixture_has_no_external_control_parameters() {
    let result = run(&["coupled-feedback", "1.25"]);
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
}
