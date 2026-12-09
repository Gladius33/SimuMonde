use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const BASIC: &[u8] = b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\nrequest\texercise\t0.15\t2000\n";
const CONTENT: &str = "application/vnd.simumonde.scenario+tsv";
const TOKEN: &str = "a236b1f02f36b2106d049b556f7d3211";

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn visit(address: SocketAddr, head: &str, body: &[u8]) -> (u16, Vec<u8>) {
    let dur = Duration::from_secs(5);
    let mut conn = TcpStream::connect_timeout(&address, dur).unwrap();
    conn.set_read_timeout(Some(dur)).unwrap();
    conn.set_write_timeout(Some(dur)).unwrap();
    conn.write_all(head.as_bytes()).unwrap();
    conn.write_all(body).unwrap();
    let mut result = Vec::new();
    conn.read_to_end(&mut result).unwrap();
    let i = result.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let header = std::str::from_utf8(&result[..i]).unwrap();
    assert!(header.contains("\r\nConnection: close"));
    assert!(header.contains("\r\nCache-Control: no-store"));
    assert!(!header.contains("Access-Control-Allow-Origin"));
    let status: u16 = header.split_whitespace().nth(1).unwrap().parse().unwrap();
    let stated: usize = header
        .lines()
        .find_map(|r| r.strip_prefix("Content-Length: "))
        .unwrap()
        .parse()
        .unwrap();
    let output = result.split_off(i + 4);
    assert_eq!(output.len(), stated);
    assert!(!output.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes()));
    (status, output)
}

fn start(args: &[&str]) -> (Server, SocketAddr) {
    let mut server = Server(
        Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    writeln!(server.0.stdin.take().unwrap(), "{TOKEN}").unwrap();
    let mut out = BufReader::new(server.0.stdout.take().unwrap());
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let _ = send.send(line);
    });
    let started = receive.recv_timeout(Duration::from_secs(5)).unwrap();
    let address: SocketAddr = started
        .trim()
        .strip_prefix("simumonde-local-http-v1\t")
        .unwrap()
        .parse()
        .unwrap();
    assert!(address.ip().is_loopback() && address.is_ipv4());
    (server, address)
}

#[test]
fn two_wire_transports_return_identical_contracts_and_no_fake_execution() {
    let (mut server, address) = start(&["serve-local", "pulse-4.4.0", "0", "10"]);
    let caps = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .args(["capabilities", "pulse-4.4.0"])
        .output()
        .unwrap();
    assert!(caps.status.success());
    let contract = format!(
        "GET /v1/synthetic/contract HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\n\r\n"
    );
    assert_eq!(visit(address, &contract, b""), (200, caps.stdout));
    let inspection = contract.replace("/contract", "/pulse-4.4.0/native-info");
    assert_eq!(
        visit(address, &inspection, b""),
        (
            503,
            b"simumonde-request-error-v1\tnative-disabled\n".to_vec()
        )
    );
    let listing = format!(
        "GET /v1/synthetic/providers HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\n\r\n"
    );
    assert_eq!(visit(address, &listing, b""), (
        200, b"simumonde-provider-catalog-v1\tinstallation-unchecked\nprovider\tpulse-4.4.0\tnative-disabled\n".to_vec()
    ));
    let absent = contract.replace("/contract", "/biogears-8.2.0/contract");
    assert_eq!(
        visit(address, &absent, b""),
        (
            404,
            b"simumonde-request-error-v1\troute-unavailable\n".to_vec()
        )
    );
    let post = |path, n, extra: &str| {
        format!(
            "POST /v1/synthetic/{path} HTTP/1.1\r\nHost: {address}\r\nContent-Type: {CONTENT}\r\nContent-Length: {n}\r\n{extra}\r\n"
        )
    };
    let auth = format!("Authorization: Bearer {TOKEN}\r\n");
    let failing = |code: &str| format!("simumonde-request-error-v1\t{code}\n").into_bytes();
    assert_eq!(
        visit(address, &post("check", BASIC.len(), &auth), BASIC),
        (
            200,
            b"simumonde-request-check-v1\tpulse-4.4.0\tbasic\tcontract-only\tnot-executed\n"
                .to_vec()
        )
    );
    assert_eq!(
        visit(address, &post("check", BASIC.len(), ""), BASIC),
        (403, failing("token-required"))
    );
    assert_eq!(
        visit(address, &post("run", BASIC.len(), &auth), BASIC),
        (503, failing("native-disabled"))
    );
    assert_eq!(
        visit(address, &post("check", 4097, &auth), b""),
        (413, failing("input-too-large"))
    );
    assert_eq!(
        visit(
            address,
            &post("check", 1, &format!("{auth}Content-Length: 1\r\n")),
            b" "
        ),
        (400, failing("bad-http-request"))
    );
    assert_eq!(
        visit(
            address,
            &post(
                "check",
                1,
                &format!("{auth}Origin: https://unrelated.invalid\r\n")
            ),
            b" "
        ),
        (400, failing("bad-http-request"))
    );
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = server.0.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(Instant::now() < until);
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_dual_installation_requires_an_explicit_provider_for_single_runs() {
    let (_server, address) = start(&[
        "serve-local-both",
        "0",
        "5",
        "unused-pulse",
        ".",
        "unused-bio",
        ".",
    ]);
    let get = |path: &str| {
        format!(
            "GET /v1/synthetic/{path} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\n\r\n"
        )
    };
    assert_eq!(visit(address, &get("providers"), b""), (
        200, b"simumonde-provider-catalog-v1\tinstallation-unchecked\nprovider\tpulse-4.4.0\tnative-paths-supplied\nprovider\tbiogears-8.2.0\tnative-paths-supplied\n".to_vec()
    ));
    assert_eq!(
        visit(address, &get("contract"), b""),
        (
            409,
            b"simumonde-request-error-v1\texplicit-provider-required\n".to_vec()
        )
    );
    assert_eq!(visit(address, &get("readiness"), b""), (
        200, b"simumonde-native-readiness-v1\tno-model-executed\nprovider\tpulse-4.4.0\tnative-unavailable\t-\t-\t-\nprovider\tbiogears-8.2.0\tnative-unavailable\t-\t-\t-\n".to_vec()
    ));
    for provider in ["pulse-4.4.0", "biogears-8.2.0"] {
        let expected = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
            .args(["capabilities", provider])
            .output()
            .unwrap();
        assert!(expected.status.success());
        assert_eq!(
            visit(address, &get(format!("{provider}/contract").as_str()), b""),
            (200, expected.stdout)
        );
    }
}

#[test]
fn the_independent_route_checks_both_contracts_before_attempting_native_runs() {
    let (_server, address) = start(&[
        "serve-local-both",
        "0",
        "2",
        "unused-pulse",
        ".",
        "unused-bio",
        ".",
    ]);
    let pulse_only = b"simumonde-synthetic-conditioned-program-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.15\ncontrol\texercise\nevent\t0\t0.15\nsample\t2000\n";
    let header = |n| {
        format!(
            "POST /v1/synthetic/independent/run HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\nContent-Type: {CONTENT}\r\nContent-Length: {n}\r\n\r\n"
        )
    };
    assert_eq!(
        visit(address, &header(pulse_only.len()), pulse_only),
        (
            422,
            b"simumonde-request-error-v1\tunsupported-request\n".to_vec()
        )
    );
    assert_eq!(
        visit(address, &header(BASIC.len()), BASIC),
        (
            502,
            b"simumonde-request-error-v1\tnative-failure\n".to_vec()
        )
    );
}

#[test]
fn leased_api_requires_a_declared_provider_and_a_live_cursor() {
    let (_server, address) = start(&[
        "serve-local-both",
        "0",
        "2",
        "unused-pulse",
        ".",
        "unused-bio",
        ".",
    ]);
    let step = b"simumonde-synthetic-warm-step-v1\ncursor\t1\t0\nstep\t1000\t0.15\n";
    for (provider, status, code) in [
        ("pulse-4.4.0", 409, "warm-session-absent"),
        ("biogears-8.2.0", 422, "unsupported-request"),
    ] {
        let head = format!(
            "POST /v1/synthetic/{provider}/warm/step HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\nContent-Type: {CONTENT}\r\nContent-Length: {}\r\n\r\n",
            step.len()
        );
        assert_eq!(
            visit(address, &head, step),
            (
                status,
                format!("simumonde-request-error-v1\t{code}\n").into_bytes()
            )
        );
    }
}

#[test]
fn explicit_status_and_close_do_not_invent_a_native_session() {
    let (_server, address) = start(&[
        "serve-local-both",
        "0",
        "2",
        "unused-pulse",
        ".",
        "unused-bio",
        ".",
    ]);
    let status = format!(
        "GET /v1/synthetic/pulse-4.4.0/warm/status HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\n\r\n"
    );
    let payload = b"simumonde-synthetic-warm-close-v1\ncursor\t1\t0\n";
    let close = format!(
        "POST /v1/synthetic/pulse-4.4.0/warm/close HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\nContent-Type: {CONTENT}\r\nContent-Length: {}\r\n\r\n",
        payload.len()
    );
    let absent = || {
        (
            409,
            b"simumonde-request-error-v1\twarm-session-absent\n".to_vec(),
        )
    };
    assert_eq!(visit(address, &status, b""), absent());
    assert_eq!(visit(address, &close, payload), absent());
}

#[test]
fn resolver_routes_only_a_unique_declaration_and_never_uses_an_unconfigured_engine() {
    const UNIQUE: &[u8] = b"simumonde-synthetic-airway-transition-v1\nprofile\tfemale\t41\t1.66\t62\nevent\tpulse-airway-obstruction-v1\t1020\t0.2\nsample\t0\nsample\t1020\nsample\t2200\n";
    let post = |address, path, body: &[u8], authenticated| {
        let auth = if authenticated {
            format!("Authorization: Bearer {TOKEN}\r\n")
        } else {
            String::new()
        };
        let wire = format!(
            "POST /v1/synthetic/resolve/{path} HTTP/1.1\r\nHost: {address}\r\nContent-Type: {CONTENT}\r\nContent-Length: {}\r\n{auth}\r\n",
            body.len(),
        );
        visit(address, &wire, body)
    };
    let (mut pair, address) = start(&[
        "serve-local-both",
        "0",
        "4",
        "missing-pulse",
        ".",
        "missing-biogears",
        ".",
    ]);
    assert_eq!(
        post(address, "run", BASIC, true),
        (
            409,
            b"simumonde-request-error-v1\tambiguous-provider\n".to_vec()
        )
    );
    assert_eq!(
        post(address, "run", UNIQUE, false),
        (
            403,
            b"simumonde-request-error-v1\ttoken-required\n".to_vec()
        )
    );
    assert_eq!(
        post(address, "check", UNIQUE, true),
        (200, b"simumonde-provider-resolution-v1\tunique\t1\tdeclared-only\tnot-executed\ncandidate\tpulse-4.4.0\tairway-transition\n".to_vec())
    );
    assert_eq!(
        post(address, "run", UNIQUE, true),
        (
            502,
            b"simumonde-request-error-v1\tnative-failure\n".to_vec()
        )
    );
    assert!(pair.0.wait().unwrap().success());
    let (mut none, address) = start(&["serve-local", "biogears-8.2.0", "0", "2"]);
    assert_eq!(
        post(address, "check", UNIQUE, true),
        (
            200,
            b"simumonde-provider-resolution-v1\tno-match\t0\tdeclared-only\tnot-executed\n"
                .to_vec()
        )
    );
    assert_eq!(
        post(address, "run", UNIQUE, true),
        (
            422,
            b"simumonde-request-error-v1\tno-provider-match\n".to_vec()
        )
    );
    assert!(none.0.wait().unwrap().success());
    let (mut disabled, address) = start(&["serve-local", "pulse-4.4.0", "0", "2"]);
    assert_eq!(
        post(address, "run", UNIQUE, true),
        (
            503,
            b"simumonde-request-error-v1\tnative-disabled\n".to_vec()
        )
    );
    assert_eq!(
        post(address, "run", b"malformed\n", true),
        (
            400,
            b"simumonde-request-error-v1\tinvalid-document\n".to_vec()
        )
    );
    assert!(disabled.0.wait().unwrap().success());
}

#[test]
fn neutral_experiment_http_reports_unknown_model_without_echoing_input() {
    let (_server, address) = start(&["serve-local", "pulse-4.4.0", "0", "2"]);
    let send = |body: &[u8]| {
        let header = format!(
            "POST /v1/synthetic/pulse-4.4.0/check HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\nContent-Type: {CONTENT}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        visit(address, &header, body)
    };
    let valid = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tfluid-balance-v1\nparameter\tinitial-hydration\t0\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\n";
    assert_eq!(send(valid).0, 200);
    let bad = std::str::from_utf8(valid)
        .unwrap()
        .replace("fluid-balance-v1", "unlisted-physiology-v1");
    assert_eq!(
        send(bad.as_bytes()),
        (
            422,
            b"simumonde-request-error-v1\tunsupported-model\n".to_vec()
        )
    );
}

#[test]
fn neutral_experiment_contract_is_authenticated_and_identical_without_a_native_provider() {
    let (mut server, address) = start(&["serve-local", "pulse-4.4.0", "0", "4"]);
    let cli = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg("experiment-contract")
        .output()
        .unwrap();
    assert!(cli.status.success() && cli.stderr.is_empty());
    assert!(
        cli.stdout
            .starts_with(b"simumonde-fictional-experiment-contract-v1\t")
    );
    let plain =
        format!("GET /v1/synthetic/experiment-contract HTTP/1.1\r\nHost: {address}\r\n\r\n");
    assert_eq!(visit(address, &plain, b"").0, 403);
    let secure = format!(
        "GET /v1/synthetic/experiment-contract HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\n\r\n"
    );
    assert_eq!(visit(address, &secure, b""), (200, cli.stdout));
    let native = secure.replace("experiment-contract", "pulse-4.4.0/native-info");
    assert_eq!(visit(address, &native, b"").0, 503);
    let scoped = secure.replace("experiment-contract", "pulse-4.4.0/experiment-contract");
    assert_eq!(visit(address, &scoped, b"").0, 404);
    assert!(server.0.wait().unwrap().success());
}

#[test]
fn single_experiment_contract_has_only_its_parameters_and_refuses_unknown_model() {
    let (mut server, address) = start(&["serve-local", "biogears-8.2.0", "0", "2"]);
    let exe = env!("CARGO_BIN_EXE_simumonde-pulse-api-probe");
    let known = "fibrosis-workload-support-v1";
    let cli = Command::new(exe)
        .args(["experiment-contract", known])
        .output()
        .unwrap();
    assert!(cli.status.success());
    let doc = std::str::from_utf8(&cli.stdout).unwrap();
    assert_eq!(
        doc.lines()
            .filter(|line| line.starts_with("model\t"))
            .count(),
        1
    );
    assert!(doc.contains(&format!("required-parameter\t{known}\tsupport-ms\t")));
    assert!(!doc.contains("sinus-rhythm-transition-v1"));
    assert!(doc.contains("installation-unchecked"));
    let auth = format!(
        "GET /v1/synthetic/experiment-contract/{known} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\n\r\n"
    );
    assert_eq!(visit(address, &auth, b""), (200, cli.stdout));
    let unknown = "unregistered-therapy";
    let missing = auth.replace(known, unknown);
    assert_eq!(visit(address, &missing, b"").0, 404);
    assert!(server.0.wait().unwrap().success());
    let wrong = Command::new(exe)
        .args(["experiment-contract", unknown])
        .output()
        .unwrap();
    assert_eq!(wrong.status.code(), Some(2));
    assert!(wrong.stdout.is_empty());
    assert_eq!(
        wrong.stderr,
        b"simumonde-request-error-v1\tunsupported-model\n"
    );
}

const QUIET_PAIR: &[u8] = b"simumonde-fictional-experiment-v1\nprofile\tfemale\t38\t1.68\t62\nmodel\tquiet-respiratory-grid-v1\nposture\tunspecified\nsample-ms\t0\nsample-ms\t20\nsample-ms\t1000\n";

fn post_quiet_pair(address: SocketAddr, mode: &str, body: &[u8]) -> (u16, Vec<u8>) {
    visit(
        address,
        &format!(
            "POST /v1/synthetic/independent/{mode} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\nContent-Type: {CONTENT}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        ),
        body,
    )
}

#[test]
fn paired_study_readiness_reports_missing_installations_without_running_models() {
    let (_server, address) = start(&[
        "serve-local-both",
        "0",
        "4",
        "unused-pulse",
        ".",
        "unused-bio",
        ".",
    ]);
    let (status, body) = post_quiet_pair(address, "study-check", QUIET_PAIR);
    assert_eq!(status, 200);
    let mut expected =
        String::from("simumonde-independent-local-study-readiness-v1\t2\tno-model-executed\n");
    for id in ["pulse-4.4.0", "biogears-8.2.0"] {
        let line = format!(
            "simumonde-native-study-readiness-v1\t{id}\tquiet-respiratory-grid\tquiet-respiratory-grid\tnative-unavailable\tno-model-executed\n"
        );
        expected.push_str(&format!("provider\t{id}\t{}\n{line}", line.len()));
    }
    assert_eq!(body, expected.as_bytes());
    assert_eq!(
        post_quiet_pair(address, "study-check", BASIC),
        (
            422,
            b"simumonde-request-error-v1\tunsupported-request\n".to_vec()
        )
    );
}

#[cfg(unix)]
#[test]
fn independent_quiet_pair_never_starts_first_model_if_second_driver_is_missing() {
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};
    struct Work(PathBuf);
    impl Drop for Work {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let work = Work(std::env::temp_dir().join(format!(
        "simumonde-quiet-pair-no-start-{}",
        std::process::id()
    )));
    fs::create_dir(&work.0).unwrap();
    let data = work.0.join("data");
    let bio_root = work.0.join("bio-work");
    fs::create_dir(&bio_root).unwrap();
    for file in [
        "technical-data-manifest.json",
        "patients/StandardMale.json",
        "patients/StandardFemale.json",
        "environments/Standard.json",
        "substances/Oxygen.json",
        "substances/CarbonDioxide.json",
        "substances/Nitrogen.json",
    ] {
        let target = data.join(file);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, b"{ }").unwrap();
    }
    let pulse = work.0.join("pulse-probe");
    let bio = work.0.join("biogears-probe");
    fs::write(
        &pulse,
        concat!(
            "#!/bin/sh\ncase \"$1\" in\n",
            "--probe-info) printf '%s\\n' 'simumonde-native-probe-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\trun,series,program,observe,condition-baseline,condition-program' ;;\n",
            "--respiratory-quiet-contract) printf '%s\\n' 'simumonde-native-quiet-respiratory-contract-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tposture-unspecified\t120000\t13\t20' ;;\n",
            "--respiratory-quiet-grid) printf 'started\\n' > model-started; exit 9 ;;\n",
            "*) exit 2 ;;\nesac\n"
        ),
    )
    .unwrap();
    fs::write(
        &bio,
        concat!(
            "#!/bin/sh\ncase \"$1\" in\n",
            "--probe-info) printf '%s\\n' 'simumonde-native-probe-v1\tbiogears-8.2.0\t8.2.0+1\t4195c28b\trun,observe,condition-baseline' ;;\n",
            "*) exit 2 ;;\nesac\n"
        ),
    )
    .unwrap();
    for path in [&pulse, &bio] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let (_server, address) = start(&[
        "serve-local-both",
        "0",
        "4",
        pulse.to_str().unwrap(),
        data.to_str().unwrap(),
        bio.to_str().unwrap(),
        bio_root.to_str().unwrap(),
    ]);
    let (status, body) = post_quiet_pair(address, "study-check", QUIET_PAIR);
    assert_eq!(status, 200);
    let out = String::from_utf8(body).unwrap();
    assert!(out.contains(
        "pulse-4.4.0\tquiet-respiratory-grid\tquiet-respiratory-grid\tnative-contract-verified"
    ));
    assert!(out.contains(
        "biogears-8.2.0\tquiet-respiratory-grid\tquiet-respiratory-grid\tnative-driver-unavailable"
    ));
    assert_eq!(
        post_quiet_pair(address, "run", QUIET_PAIR),
        (
            503,
            b"simumonde-request-error-v1\tnative-driver-unavailable\n".to_vec()
        )
    );
    assert!(!data.join("model-started").exists());
    assert!(fs::read_dir(&bio_root).unwrap().next().is_none());
}

#[test]
fn neutral_operator_catalog_and_every_contract_match_cli_without_native_setup() {
    let exe = env!("CARGO_BIN_EXE_simumonde-pulse-api-probe");
    let cli = |args: &[&str]| {
        let out = Command::new(exe).args(args).env_clear().output().unwrap();
        assert!(out.status.success() && out.stderr.is_empty());
        out.stdout
    };
    let catalog = cli(&["local-study-catalog"]);
    let ids: Vec<_> = std::str::from_utf8(&catalog)
        .unwrap()
        .lines()
        .filter_map(|line| {
            line.strip_prefix("engine\t")
                .and_then(|r| r.split('\t').next())
        })
        .collect();
    assert_eq!(ids.len(), 17);
    assert!(ids.contains(&"osp-gim-author-paired-12.4.5"));
    let budget = (ids.len() + 1).to_string();
    let (mut server, address) = start(&["serve-local", "pulse-4.4.0", "0", &budget]);
    let request = |route: &str| {
        let head = format!(
            "GET /v1/synthetic/{route} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\n\r\n"
        );
        visit(address, &head, b"")
    };
    assert_eq!(request("local-study-catalog"), (200, catalog.clone()));
    for id in ids {
        let route = format!("local-study-operator-contract/{id}");
        let expected = cli(&["local-study-operator-contract", id]);
        let (status, received) = request(&route);
        assert_eq!(status, 200);
        assert_eq!(received, expected);
        assert!(received.windows(17).any(|s| s == b"no-model-executed"));
    }
    assert!(server.0.wait().unwrap().success());
}

#[test]
fn neutral_operator_http_rejects_bad_token_body_origin_and_unknown_exact_id() {
    let (mut server, address) = start(&["serve-local", "biogears-8.2.0", "0", "8"]);
    let route = "local-study-operator-contract/pulse-4.4.0";
    let header = |method: &str, path: &str| {
        format!("{method} /v1/synthetic/{path} HTTP/1.1\r\nHost: {address}\r\n")
    };
    let auth = format!("Authorization: Bearer {TOKEN}\r\n");
    let check = |method, path, extra: &str, status, marker: &[u8]| {
        let request = format!("{}{extra}\r\n", header(method, path));
        let (code, body) = visit(address, &request, b"");
        assert_eq!(code, status);
        assert!(body.windows(marker.len()).any(|bytes| bytes == marker));
        assert!(!body.windows(8).any(|bytes| bytes == b"binding\t"));
    };
    check("GET", "local-study-catalog", "", 403, b"token-required");
    check("GET", route, "", 403, b"token-required");
    check(
        "GET",
        route,
        "Authorization: Bearer invalid\r\n",
        403,
        b"token-required",
    );
    check(
        "GET",
        route,
        &format!("{auth}Content-Length: 1\r\n"),
        400,
        b"bad-http-request",
    );
    check(
        "GET",
        route,
        &format!("{auth}Origin: https://example.invalid\r\n"),
        400,
        b"bad-http-request",
    );
    check("POST", route, &auth, 404, b"route-unavailable");
    check(
        "GET",
        "local-study-operator-contract/not-a-route-private",
        &auth,
        404,
        b"route-unavailable",
    );
    check(
        "GET",
        "local-study-operator-contract/pulse-4.4.0?unused",
        &auth,
        404,
        b"route-unavailable",
    );
    assert!(server.0.wait().unwrap().success());
}

#[test]
fn neutral_study_http_preflight_matches_terminal_without_operator_configuration() {
    use simumonde_pulse_api_probe::{
        local_study_router::ROUTER_SCHEMA, osp_gim_author_paired as pair,
    };
    let mut request = format!("{ROUTER_SCHEMA}\nengine\t{}\n\n", pair::ENGINE).into_bytes();
    request.extend_from_slice(pair::REQUEST);
    let mut terminal = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg("local-study-check-stdin")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    terminal.stdin.take().unwrap().write_all(&request).unwrap();
    let terminal = terminal.wait_with_output().unwrap();
    assert!(terminal.status.success() && terminal.stderr.is_empty());
    let body = std::str::from_utf8(&terminal.stdout).unwrap();
    assert!(body.contains("contract-only-not-executed"));
    assert!(body.contains("grids\t1001\t351\tminute\n"));
    assert!(!body.contains("private-receipt"));
    let (mut server, address) = start(&["serve-local", "biogears-8.2.0", "0", "1"]);
    let head = format!(
        "POST /v1/synthetic/local-study/check HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\nContent-Type: {CONTENT}\r\nContent-Length: {}\r\n\r\n",
        request.len()
    );
    assert_eq!(visit(address, &head, &request), (200, terminal.stdout));
    assert!(server.0.wait().unwrap().success());
}

#[test]
fn neutral_study_http_refuses_malformed_unsupported_untrusted_and_oversized_inputs() {
    use simumonde_pulse_api_probe::{
        local_study_router::{MAX_DOCUMENT, ROUTER_SCHEMA},
        osp_gim_author_paired as pair,
    };
    let (mut server, address) = start(&["serve-local", "pulse-4.4.0", "0", "8"]);
    let post = |path: &str, media: &str, len: usize, authorized: bool, body: &[u8]| {
        let auth = if authorized {
            format!("Authorization: Bearer {TOKEN}\r\n")
        } else {
            String::new()
        };
        let request = format!(
            "POST /v1/synthetic/{path} HTTP/1.1\r\nHost: {address}\r\n{auth}Content-Type: {media}\r\nContent-Length: {len}\r\n\r\n"
        );
        visit(address, &request, body)
    };
    let check = "local-study/check";
    assert_eq!(post(check, CONTENT, 1, false, b"").0, 403);
    assert_eq!(post(check, "text/plain", 1, true, b"").0, 415);
    assert_eq!(post(check, CONTENT, MAX_DOCUMENT + 1, true, b"").0, 413);
    assert_eq!(post("check", CONTENT, MAX_DOCUMENT, true, b"").0, 413);
    assert_eq!(post(check, CONTENT, 1, true, b"x").0, 400);
    let mut unknown = format!("{ROUTER_SCHEMA}\nengine\tnot-a-route-private\n\n").into_bytes();
    unknown.extend_from_slice(pair::REQUEST);
    let (status, error) = post(check, CONTENT, unknown.len(), true, &unknown);
    assert_eq!(status, 422);
    assert_eq!(
        error,
        b"simumonde-request-error-v1\tunknown-explicit-study-engine\n"
    );
    let mut request = format!("{ROUTER_SCHEMA}\nengine\t{}\n\n", pair::ENGINE).into_bytes();
    request.extend_from_slice(pair::REQUEST);
    let unapproved_execution = "local-study/run";
    assert_eq!(
        post(unapproved_execution, CONTENT, request.len(), true, b"").0,
        404
    );
    request.extend_from_slice(b"profile\tnot-supported\n");
    let (status, error) = post(check, CONTENT, request.len(), true, &request);
    assert_eq!(status, 400);
    assert_eq!(
        error,
        b"simumonde-request-error-v1\tinvalid-study-input-for-selected-engine\n"
    );
    assert!(server.0.wait().unwrap().success());
}

#[test]
fn authored_local_execution_is_opt_in_authenticated_and_rejects_unmodeled_arms() {
    use simumonde_pulse_api_probe::{
        local_study_router::ROUTER_SCHEMA, osp_gim_author_paired as pair,
    };
    let mut request = format!("{ROUTER_SCHEMA}\nengine\t{}\n\n", pair::ENGINE).into_bytes();
    request.extend_from_slice(pair::REQUEST);
    let send = |address, body: &[u8], authenticated| {
        let auth = if authenticated {
            format!("Authorization: Bearer {TOKEN}\r\n")
        } else {
            String::new()
        };
        let request = format!(
            "POST /v1/synthetic/local-study/run-authored-gim HTTP/1.1\r\nHost: {address}\r\n{auth}Content-Type: {CONTENT}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        visit(address, &request, body)
    };
    let (mut ordinary, address) = start(&["serve-local", "pulse-4.4.0", "0", "1"]);
    assert_eq!(send(address, &request, true).0, 404);
    assert!(ordinary.0.wait().unwrap().success());
    let args = [
        "serve-local-authored-gim",
        "0",
        "not-an-absolute-path",
        "helper",
        "runtime",
        "model",
        "table",
        "author",
    ];
    let (mut unauth, address) = start(&args);
    assert_eq!(send(address, &request, false).0, 403);
    assert!(unauth.0.wait().unwrap().success());
    let (mut wrong, address) = start(&args);
    let mut modified = request.clone();
    modified.extend_from_slice(b"profile\tnot-supported\n");
    assert_eq!(
        send(address, &modified, true),
        (
            400,
            b"simumonde-request-error-v1\tinvalid-study-input-for-selected-engine\n".to_vec()
        )
    );
    assert!(wrong.0.wait().unwrap().success());
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        let (mut normal, address) = start(&args);
        assert_eq!(
            send(address, &request, true),
            (
                400,
                b"simumonde-request-error-v1\tabsolute-operator-path-required\n".to_vec()
            )
        );
        assert!(normal.0.wait().unwrap().success());
    }
}

#[test]
fn authored_local_execution_refuses_a_different_valid_engine_before_operator_inputs() {
    use simumonde_pulse_api_probe::{
        local_study_router::ROUTER_SCHEMA, osp_gim_profile_events as other,
    };
    let mut body = format!("{ROUTER_SCHEMA}\nengine\t{}\n\n", other::ENGINE).into_bytes();
    body.extend_from_slice(other::REQUEST.as_bytes());
    let args = [
        "serve-local-authored-gim",
        "0",
        "not-an-absolute-path",
        "helper",
        "runtime",
        "model",
        "table",
        "author",
    ];
    let (mut server, address) = start(&args);
    let head = format!(
        "POST /v1/synthetic/local-study/run-authored-gim HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {TOKEN}\r\nContent-Type: {CONTENT}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    assert_eq!(
        visit(address, &head, &body),
        (
            422,
            b"simumonde-request-error-v1\tserver-engine-mismatch\n".to_vec()
        )
    );
    assert!(server.0.wait().unwrap().success());
}
