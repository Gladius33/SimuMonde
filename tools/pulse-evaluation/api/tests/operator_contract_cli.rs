use std::collections::BTreeSet;
use std::process::{Command, Output, Stdio};

fn cli(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .args(arguments)
        .env_clear()
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn accepted(arguments: &[&str]) -> String {
    let output = cli(arguments);
    assert!(output.status.success() && output.stderr.is_empty());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn operator_contract_summaries_match_every_declared_route_and_slot() {
    let catalog = accepted(&["local-study-catalog"]);
    let mut engines = BTreeSet::new();
    let declared_bindings = [2, 2, 5, 4, 4, 5, 5, 4, 5, 5, 4, 5, 3, 7, 14, 9, 6];
    for (number, row) in catalog
        .lines()
        .filter(|row| row.starts_with("engine\t"))
        .enumerate()
    {
        let parts: Vec<_> = row.split('\t').collect();
        assert_eq!(parts.len(), 5);
        let id = parts[1];
        assert!(engines.insert(id));
        let body = accepted(&["local-study-operator-contract", id]);
        let mut lines = body
            .lines()
            .map(|line| line.split('\t').collect::<Vec<_>>());
        assert_eq!(
            lines.next().unwrap(),
            [
                "simumonde-fictional-operator-contract-v1",
                id,
                parts[3],
                parts[4],
                "declared-only",
                "no-model-executed",
                "clinical-use-unsupported",
            ]
        );
        let mut roles = BTreeSet::new();
        let mut count = 0;
        for (index, fields) in lines.enumerate() {
            assert_eq!(fields.len(), 5);
            assert_eq!(fields[0], "binding");
            assert_eq!(fields[1].parse::<usize>().unwrap(), index + 1);
            assert!(matches!(fields[2], "runtime" | "source" | "target"));
            assert!(roles.insert((fields[2], fields[3])));
            assert!(matches!(
                fields[4],
                "configured-file" | "configured-directory" | "trusted-sha256"
            ));
            count += 1;
        }
        assert_eq!(count, parts[4].parse::<usize>().unwrap());
        assert_eq!(count, declared_bindings[number]);
    }
    assert_eq!(engines.len(), 17);
}

#[test]
fn operator_contract_distinguishes_digests_and_refuses_paths_or_extra_fields() {
    use simumonde_pulse_api_probe::{cellml_feedforward, cross_provider_volume, physipkpd_handoff};
    let inert = accepted(&["local-study-operator-contract", physipkpd_handoff::ENGINE]);
    assert!(inert.contains("binding\t4\truntime\tnative-binary-pin\ttrusted-sha256\n"));
    let paired = accepted(&[
        "local-study-operator-contract",
        cellml_feedforward::ROUTE_ID,
    ]);
    assert!(paired.contains("binding\t6\tsource\treviewed-profile-pin\ttrusted-sha256\n"));
    assert!(paired.contains("binding\t13\ttarget\treviewed-profile-pin\ttrusted-sha256\n"));
    let mixed = accepted(&[
        "local-study-operator-contract",
        cross_provider_volume::ROUTE_ID,
    ]);
    assert!(mixed.contains("binding\t2\tsource\tnative-data-root\tconfigured-directory\n"));
    assert!(mixed.contains("binding\t8\ttarget\treviewed-profile-pin\ttrusted-sha256\n"));

    for (arguments, expected) in [
        (
            vec!["local-study-operator-contract"],
            "operator-contract-takes-one-engine-id",
        ),
        (
            vec!["local-study-operator-contract", "pulse-4.4.0", "ignored"],
            "operator-contract-takes-one-engine-id",
        ),
        (
            vec!["local-study-operator-contract", "/not-a-study"],
            "unknown-explicit-study-engine",
        ),
    ] {
        let result = cli(&arguments);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
        assert_eq!(
            String::from_utf8(result.stderr).unwrap(),
            format!("simumonde-fictional-study-router-error-v1\t{expected}\n")
        );
    }
}
