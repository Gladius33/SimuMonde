#!/usr/bin/env python3
"""Compare the neutral standard API to the independently verified native workflow."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from http.client import HTTPConnection
from pathlib import Path
import json
import runpy
import secrets
import subprocess
from tempfile import TemporaryDirectory

from study_inputs import digest, require, snapshot_data

helper = runpy.run_path(str(Path(__file__).with_name("verify-cardio-renal-pulmonary.py")))
CASES, MANIFEST, stage, run, compare = (helper[name] for name in ("CASES", "MANIFEST", "stage", "run", "compare"))
MODEL = "cardio-renal-pulmonary-v1"
CONTENT = "application/vnd.simumonde.scenario+tsv"


def neutral(case):
    profile, coefficients, schedule, grid = case
    keys = ("pulmonary-coefficient", "left-renal-coefficient", "right-renal-coefficient",
            "onset-ms", "withdrawal-ms", "exercise-level")
    return "\n".join(("simumonde-fictional-experiment-v1", "\t".join(("profile", *profile)),
                      f"model\t{MODEL}", *(f"parameter\t{k}\t{v}" for k, v in
                      zip(keys, (*coefficients, *schedule), strict=True)),
                      *(f"sample-ms\t{i}" for i in grid), "")).encode("ascii")


@contextmanager
def serve(api, probe, data, root):
    token = secrets.token_hex(16)
    args = [api, "serve-local", "pulse-4.4.0", "0", "4", probe, data]
    with subprocess.Popen(args, cwd=root, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as proc:
        try:
            proc.stdin.write((token + "\n").encode())
            proc.stdin.close()
            with ThreadPoolExecutor(max_workers=1) as pool:
                waiting = pool.submit(proc.stdout.readline)
                try:
                    first = waiting.result(timeout=5).decode("ascii").strip()
                except Exception:
                    proc.kill()
                    raise
            label, address = first.split("\t")
            host, port = address.split(":")
            require(label == "simumonde-local-http-v1" and host == "127.0.0.1",
                    "unexpected listener")

            def send(operation, body):
                headers = {"Host": address, "Authorization": "Bearer " + token, "Content-Type": CONTENT}
                connection = HTTPConnection(host, int(port), timeout=420)
                try:
                    connection.request("POST", f"/v1/synthetic/pulse-4.4.0/{operation}",
                                       body=body, headers=headers)
                    reply = connection.getresponse()
                    payload = reply.read(32769)
                    require(len(payload) <= 32768 and reply.getheader("Connection") == "close",
                            "unbounded response")
                    return reply.status, payload
                finally:
                    connection.close()

            yield send
            require(proc.wait(timeout=5) == 0 and not proc.stderr.read(), "unclean connector exit")
        finally:
            if proc.poll() is None:
                proc.kill()


def check(case, transport, api, probe, data, root):
    author = neutral(case)
    with ThreadPoolExecutor(max_workers=1) as executor:
        reference = executor.submit(compare, case, api, probe, data, root)
        if transport == "http":
            with serve(api, probe, data, root) as send:
                status, declared = send("check", author)
                require(status == 200 and b"contract-only\tnot-executed" in declared,
                        "declaration does not identify its scope")
                status, ready = send("study-check", author)
                require(status == 200 and b"native-contract-verified\tno-model-executed" in ready,
                        "no separately checked installed driver")
                unknown = author.replace(b"pulmonary-coefficient", b"tumor-stage")
                status, not_run = send("run", unknown)
                require(status == 400 and b"observed\t" not in not_run, "unexpected model input accepted")
                status, actual = send("run", author)
                require(status == 200, f"standard native route failed: {status}")
        else:
            declared = run([api, "request-stdin", "check", "pulse-4.4.0"], root, author)
            require(b"contract-only\tnot-executed" in declared, "missing preflight scope")
            wrong = subprocess.run([api, "request-stdin", "check", "biogears-8.2.0"], cwd=root,
                                   input=author, capture_output=True, timeout=5)
            require(wrong.returncode != 0 and not wrong.stdout and b"unsupported-request" in wrong.stderr,
                    "different provider was not refused")
            actual = run([api, "request-stdin", "run", "pulse-4.4.0", probe, data], root,
                         author, limit=32768)
        exact = reference.result()
    require(digest(actual) == exact["stdout_sha256"],
            "neutral result differs from the direct-native verified dedicated API")
    return {**exact, "transport": transport, "neutral_input": True, "exact_same_output": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("api", "probe", "data"):
        parser.add_argument("--" + name, type=Path, required=True)
    for name in ("api", "probe"):
        parser.add_argument("--" + name + "-sha256", required=True)
    args = parser.parse_args()
    with TemporaryDirectory(prefix="simumonde-cardiorenal-standard-") as work:
        root = Path(work)
        api = stage(args.api, root / "api", args.api_sha256)
        probe = stage(args.probe, root / "probe", args.probe_sha256)
        data = root / "assets"
        actual, _ = snapshot_data(args.data, data)
        require(actual == MANIFEST, "native asset identity was not verified")
        with ThreadPoolExecutor(max_workers=2) as pool:
            cases = list(pool.map(lambda p: check(*p, api, probe, data, root),
                                  zip(CASES, ("http", "stdio"), strict=True)))
    print(json.dumps({"scope": "bounded-fictional-multi-condition-standard-api",
                      "api_sha256": args.api_sha256, "probe_sha256": args.probe_sha256,
                      "manifest_sha256": actual, "clinical_validation": False,
                      "unsupported_provider_refused": True, "installed_runtime_check_did_not_execute": True,
                      "cases": cases}, sort_keys=True))


if __name__ == "__main__":
    main()
