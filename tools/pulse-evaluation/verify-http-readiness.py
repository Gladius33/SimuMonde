#!/usr/bin/env python3
"""Verify local native identity discovery and no simulation on unavailable peer."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from http.client import HTTPConnection
import json
from pathlib import Path
import secrets
from shlex import quote
import subprocess
from tempfile import TemporaryDirectory

CONTENT = "application/vnd.simumonde.scenario+tsv"
BASIC = (b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\n"
         b"request\texercise\t0.15\t10000\n")


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


@contextmanager
def serve(rust, pulse, data, bio, work, budget, timeout=12):
    token = secrets.token_hex(16)
    args = [rust, "serve-local-both", "0", str(budget), pulse, data, bio, work]
    with subprocess.Popen(args, cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as process:
        try:
            process.stdin.write(token.encode("ascii") + b"\n")
            process.stdin.close()
            with ThreadPoolExecutor(max_workers=1) as pool:
                line = pool.submit(process.stdout.readline)
                try:
                    label, address = line.result(timeout=5).decode("ascii").strip().split("\t")
                except Exception:
                    process.kill()
                    raise
            host, port = address.split(":")
            need((label, host) == ("simumonde-local-http-v1", "127.0.0.1"), "wrong bound host")

            def request(route, payload=None):
                headers = {"Host": address, "Authorization": "Bearer " + token}
                if payload is not None:
                    headers["Content-Type"] = CONTENT
                connection = HTTPConnection(host, int(port), timeout=timeout)
                try:
                    connection.request("GET" if payload is None else "POST",
                                       "/v1/synthetic/" + route, body=payload, headers=headers)
                    reply = connection.getresponse()
                    return reply.status, reply.read(16385)
                finally:
                    connection.close()

            yield request
            need(process.wait(timeout=5) == 0 and not process.stderr.read(), "unclean exit")
        finally:
            if process.poll() is None:
                process.kill()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    with TemporaryDirectory() as work:
        with serve(rust, pulse, data, bio, work, 3) as request:
            for provider, paths, prefix in (
                ("pulse-4.4.0", [pulse, data], []),
                ("biogears-8.2.0", [bio, work], ["biogears"])
            ):
                expected = subprocess.run([rust, *prefix, "probe-info", *paths],
                                          cwd=work, capture_output=True, timeout=10,
                                          check=True).stdout
                need(request(provider + "/native-info") == (200, expected), "identity mismatch")
            status, value = request("readiness")
            need(status == 200 and value.decode("ascii").splitlines() == [
                "simumonde-native-readiness-v1\tno-model-executed",
                "provider\tpulse-4.4.0\tidentity-verified\t4.4.0\t5e29e5b\tdata-layout-checked",
                "provider\tbiogears-8.2.0\tidentity-verified\t8.2.0+1\t4195c28b\twork-root-checked",
            ], "invalid two-provider readiness receipt")

    with TemporaryDirectory() as work:
        directory = Path(work)
        journal = directory / "operations"
        tracked = directory / "trusted-wrapper"
        tracked.write_text(
            "#!/bin/sh\n"
            "if [ \"$1\" = --probe-info ]; then op=inspect; else op=simulate; fi\n"
            f"printf '%s\\n' \"$op\" >> {quote(str(journal))}\n"
            f"exec {quote(pulse)} \"$@\"\n", encoding="ascii"
        )
        tracked.chmod(0o700)
        missing = str(directory / "missing-bio-probe")
        with serve(rust, str(tracked), data, missing, work, 2) as request:
            status, body = request("readiness")
            need(status == 200 and b"pulse-4.4.0\tidentity-verified" in body
                 and b"biogears-8.2.0\tnative-unavailable" in body and missing.encode() not in body,
                 "unavailable identity not distinguished safely")
            need(request("independent/run", BASIC) ==
                 (502, b"simumonde-request-error-v1\tnative-failure\n"),
                 "unavailable peer did not block both simulations")
        need(journal.read_text(encoding="ascii").splitlines() == ["inspect", "inspect"],
             "Pulse entered a simulation before the other installation was ready")
    print(json.dumps({"scope": "simumonde-native-readiness-local-http-v1",
                      "verified_native_identities": 2, "mixed_readiness_reported": True,
                      "unavailable_peer_blocked_all_simulations": True,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
