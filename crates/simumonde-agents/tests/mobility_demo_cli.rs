#![cfg(feature = "navigation")]

use std::process::{Command, Output};

fn demo(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .args(args)
        .output()
        .unwrap()
}

fn successful(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn executable_trajectory_moves_an_agent_out_of_home_and_restores_mid_trip() {
    let output = successful(demo(&["run", "24"]));
    assert_eq!(output, successful(demo(&["resume", "24", "8"])));
    let mut lines = output.lines();
    assert_eq!(
        lines.next().unwrap(),
        "tick\tsim_time_s\tagent_0_x\tagent_0_y\tmoving\tat_goal\thome_occupants"
    );
    let rows: Vec<_> = lines
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .collect();
    assert_eq!(rows.len(), 25);
    for (tick, fields) in rows.iter().enumerate() {
        assert_eq!(fields.len(), 7);
        assert_eq!(fields[0].parse::<usize>().unwrap(), tick);
        assert_eq!(
            fields[1].parse::<f64>().unwrap(),
            28_800.0 + tick as f64 * 1.5
        );
    }
    let initial = rows[0][2].parse::<f32>().unwrap();
    let middle = rows[8][2].parse::<f32>().unwrap();
    let final_x = rows[24][2].parse::<f32>().unwrap();
    assert_eq!(rows[0][6], "1");
    assert_eq!(&rows[8][4..], ["true", "false", "0"]);
    assert_eq!(&rows[24][4..], ["false", "true", "0"]);
    assert!(initial < middle && middle < final_x);
    assert!((final_x - initial - 30.0).abs() < 0.001);
    assert_eq!(rows[0][3], rows[24][3]);
}

#[test]
fn invalid_split_or_tick_bound_never_emit_a_partial_trajectory() {
    for args in [
        vec!["run", "0"],
        vec!["run", "1001"],
        vec!["resume", "24", "24"],
    ] {
        let output = demo(&args);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}
