#!/usr/bin/env python3
"""Exercise declaration-only routing and the exact local native execution path."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
from tempfile import TemporaryDirectory

serve = runpy.run_path(str(Path(__file__).with_name("verify-http-readiness.py")))["serve"]
COMMON = b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\nrequest\tnone\t0\t2000\n"
UNIQUE = (
    b"simumonde-synthetic-airway-transition-v1\nprofile\tmale\t39\t1.76\t72\n"
    b"event\tpulse-airway-obstruction-v1\t1000\t0.35\n"
    b"sample\t0\nsample\t1000\nsample\t2000\nsample\t5000\nsample\t10000\nsample\t20000\n"
)
AMBIGUOUS = (
    b"simumonde-provider-resolution-v1\tambiguous\t2\tdeclared-only\tnot-executed\n"
    b"candidate\tpulse-4.4.0\tbasic\ncandidate\tbiogears-8.2.0\tbasic\n"
)
SOLE_MATCH = (
    b"simumonde-provider-resolution-v1\tunique\t1\tdeclared-only\tnot-executed\n"
    b"candidate\tpulse-4.4.0\tairway-transition\n"
)


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


def check_cli(args, cwd, payload):
    result = subprocess.run(args, cwd=cwd, input=payload, capture_output=True, check=True, timeout=165)
    need(not result.stderr, "unexpected CLI diagnostic")
    return result.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pulse, root, bio, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=1) as pool:
        native = pool.submit(
            check_cli, [rust, "request-stdin", "run", "pulse-4.4.0", pulse, root], work, UNIQUE)
        need(check_cli([rust, "resolve-stdin"], work, COMMON) == AMBIGUOUS, "wrong dry result")
        need(check_cli([rust, "resolve-stdin"], work, UNIQUE) == SOLE_MATCH, "wrong unique declaration")
        with serve(rust, pulse, root, bio, work, 5, timeout=165) as request:
            need(request("resolve/check", COMMON) == (200, AMBIGUOUS), "ambiguous preflight differed")
            need(request("resolve/run", COMMON) ==
                 (409, b"simumonde-request-error-v1\tambiguous-provider\n"),
                 "routing silently chose a compatible provider")
            need(request("resolve/check", UNIQUE) == (200, SOLE_MATCH), "HTTP dry result differed")
            need(request("resolve/run", b"malformed\n") ==
                 (400, b"simumonde-request-error-v1\tinvalid-document\n"), "invalid input admitted")
            status, received = request("resolve/run", UNIQUE)
        selected = [rust, "resolve-configured-stdin", "pulse-4.4.0", "biogears-8.2.0"]
        need(check_cli(selected, work, UNIQUE) == SOLE_MATCH, "scoped process declaration differed")
        runners = [rust, "resolve-run-stdin", "pulse-4.4.0", pulse, root,
                   "biogears-8.2.0", bio, work]
        network_free = check_cli(runners, work, UNIQUE)
        need(network_free == received, "stdin and HTTP unique execution differed")
        for options, payload, failure in (
            (runners, COMMON, b"ambiguous-provider"),
            ([rust, "resolve-run-stdin", "biogears-8.2.0", bio, work],
             UNIQUE, b"no-provider-match"),
            ([*runners[:3], str(Path(work) / "missing-pulse"), *runners[4:]],
             UNIQUE, b"native-failure"),
        ):
            denied = subprocess.run(options, cwd=work, input=payload, capture_output=True, timeout=165)
            need(denied.returncode == 2 and not denied.stdout and
                 denied.stderr == b"simumonde-request-error-v1\t" + failure + b"\n",
                 "network-free resolver guessed a provider or emitted partial output")
        expected = native.result()
        header = (
            f"simumonde-provider-resolution-run-v1\tpulse-4.4.0\tairway-transition\t{len(expected)}"
            "\tunique-declared-match\n"
        ).encode("ascii")
        need(status == 200 and received == header + expected, "resolved execution differed")
    digest = hashlib.sha256(expected).hexdigest()
    need(digest == "e0268639dcaf72395a5558708f79c41ff4f310360fcf18c498a80a634b88ef2d",
         "pinned native trajectory changed")
    print(json.dumps({"scope": "simumonde-synthetic-native-unique-provider-v1",
                      "selected_provider": "pulse-4.4.0", "ambiguous_run_refused": True,
                      "invalid_document_refused": True, "matched_observation_rows": 6,
                      "configured_stdin_equals_http": True, "native_fallback_permitted": False,
                      "explicit_native_trace_sha256": digest, "clinical_validation": False},
                     sort_keys=True))


if __name__ == "__main__":
    main()
