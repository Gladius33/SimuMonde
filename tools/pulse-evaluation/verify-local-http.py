#!/usr/bin/env python3
"""Compare the loopback API and local stream interface with native providers."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
import json
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

CONTENT = "application/vnd.simumonde.scenario+tsv"
RECEIPT = "application/vnd.simumonde.result+tsv"
BASIC = (b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\n"
         b"request\texercise\t0.15\t10000\n")


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def verify(provider, bin_path, root, rust, work):
    token = secrets.token_hex(16)
    args = [rust, "serve-local", provider, "0", "4", bin_path, root]
    with subprocess.Popen(args, cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as server:
        try:
            server.stdin.write(token.encode("ascii") + b"\n")
            server.stdin.close()
            with ThreadPoolExecutor(max_workers=1) as pool:
                startup = pool.submit(server.stdout.readline)
                try:
                    line = startup.result(timeout=5).decode("ascii").strip()
                except Exception:
                    server.kill()
                    raise
            label, address = line.split("\t")
            host, port = address.split(":")
            require((label, host) == ("simumonde-local-http-v1", "127.0.0.1"), "wrong address")

            def request(method, route, payload=None, authenticated=True):
                headers = {"Host": address}
                if payload is not None:
                    headers["Content-Type"] = CONTENT
                if authenticated:
                    headers["Authorization"] = "Bearer " + token
                client = HTTPConnection(host, int(port), timeout=145)
                try:
                    client.request(method, route, body=payload, headers=headers)
                    answer = client.getresponse()
                    data = answer.read(16385)
                    require(answer.getheader("Content-Type") == RECEIPT, "wrong media")
                    require(answer.getheader("Cache-Control") == "no-store", "wrong cache policy")
                    require(answer.getheader("Connection") == "close", "connection must close")
                    require(token.encode("ascii") not in data and len(data) <= 16384, "wrong body")
                    return answer.status, data
                finally:
                    client.close()

            contract = subprocess.run([rust, "capabilities", provider], cwd=work,
                                      capture_output=True, timeout=5, check=True).stdout
            require(request("GET", "/v1/synthetic/contract") == (200, contract), "contract mismatch")
            require(request("POST", "/v1/synthetic/run", BASIC, False) ==
                    (403, b"simumonde-request-error-v1\ttoken-required\n"), "auth mismatch")
            check = request("POST", "/v1/synthetic/check", BASIC)
            expected = f"simumonde-request-check-v1\t{provider}\tbasic\tcontract-only\tnot-executed\n"
            require(check == (200, expected.encode("ascii")), "wrong preflight receipt")
            with ThreadPoolExecutor(max_workers=2) as pool:
                http = pool.submit(request, "POST", "/v1/synthetic/run", BASIC)
                stdio = pool.submit(
                    subprocess.run, [rust, "request-stdin", "run", provider, bin_path, root],
                    cwd=work, input=BASIC, capture_output=True, timeout=145, check=True
                )
                status, received = http.result()
                expected = stdio.result().stdout
            require(status == 200 and received == expected, "native response mismatch")
            first = received.decode("ascii").split("\t")
            require(first[0] == provider and len(first) == 11 and float(first[4]) > float(first[1]),
                    "native clock did not progress")
            require(server.wait(timeout=5) == 0 and not server.stderr.read(), "unclean exit")
            return provider
        finally:
            if server.poll() is None:
                server.kill()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    with TemporaryDirectory() as bio_work, TemporaryDirectory() as pulse_work:
        with ThreadPoolExecutor(max_workers=2) as pool:
            p = pool.submit(verify, "pulse-4.4.0", pulse, data, rust, pulse_work)
            b = pool.submit(verify, "biogears-8.2.0", bio, bio_work, rust, bio_work)
            matched = [p.result(), b.result()]
    print(json.dumps({"scope": "simumonde-loopback-native-v1",
                      "stdio_and_http_native_results_identical": matched,
                      "authenticated_contract_equal": True, "clock_progressed": True,
                      "no_remote_deployment": True, "clinical_validation": False},
                     sort_keys=True))


if __name__ == "__main__":
    main()
