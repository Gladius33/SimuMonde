use std::io::Write;
use std::process::{Command, Output, Stdio};

fn observe(input: &[u8]) -> Output {
    let mut run = Command::new(env!("CARGO_BIN_EXE_simumonde-clock"))
        .args(["inspect-absolute", "100", "3", "1000", "1200"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stream = run.stdin.take().unwrap();
    stream.write_all(input).unwrap();
    drop(stream);
    run.wait_with_output().unwrap()
}

#[test]
fn absolute_clock_observes_bounded_backlog_and_pause_without_saving() {
    let result = observe(
        b"advance\t0\nadvance\t5000\nadvance\t5025\npause\t11000\nfreeze\t11001\nadvance\t11101\n",
    );
    assert!(result.status.success(), "{:?}", result.stderr);
    assert_eq!(
        String::from_utf8(result.stdout).unwrap(),
        concat!(
            "schema=simumonde-clock-absolute-v1\n",
            "op\tnow_ms\tbatch\tticks\tlast_batch\tdebt_ms\toverdue_ms\tdropped_ms\tgap_events\tcatch_up_events\n",
            "advance\t0\t0\t0\t0\t0\t0\t0\t0\t0\n",
            "advance\t5000\t3\t3\t3\t700\t600\t4000\t1\t1\n",
            "advance\t5025\t3\t6\t3\t425\t325\t4000\t1\t2\n",
            "pause\t11000\t0\t6\t0\t0\t0\t4000\t1\t2\n",
            "freeze\t11001\t0\t6\t0\t0\t0\t4000\t1\t2\n",
            "advance\t11101\t1\t7\t1\t0\t0\t4000\t1\t2\n",
        )
    );
}

#[test]
fn a_later_invalid_row_refuses_the_whole_diagnostic_output() {
    let result = observe(b"advance\t0\nadvance\t100\nfreeze\t-0\n");
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8(result.stderr).unwrap().contains("row 3"));
}
