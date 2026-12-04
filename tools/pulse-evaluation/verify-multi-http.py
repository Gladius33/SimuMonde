#!/usr/bin/env python3
"""Verify two independently routed native results from the same local API."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
import json
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory

CONTENT = "application/vnd.simumonde.scenario+tsv"
BASIC = (b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\n"
         b"request\texercise\t0.15\t10000\n")
PULSE_ONLY = (b"simumonde-synthetic-conditioned-program-v1\nprofile\tmale\t35\t1.78\t75\n"
              b"condition\tchronic-anemia\t0.15\ncontrol\texercise\nevent\t0\t0.15\nsample\t2000\n")
PROVIDERS = ("pulse-4.4.0", "biogears-8.2.0")


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


def split_results(payload):
    label, remaining = payload.split(b"\n", 1)
    need(label == b"simumonde-independent-local-http-v1\t2\tnot-combined", "wrong envelope")
    chunks = []
    for provider in PROVIDERS:
        header, remaining = remaining.split(b"\n", 1)
        fields = header.split(b"\t")
        need(len(fields) == 3 and fields[:2] == [b"provider", provider.encode("ascii")],
             "wrong declared provider identity")
        count = int(fields[-1])
        need(0 < count <= len(remaining), "invalid result length")
        data, remaining = remaining[:count], remaining[count:]
        need(data.startswith(provider.encode("ascii") + b"\t") and data.endswith(b"\n"),
             "wrong run identity")
        chunks.append(data)
    need(not remaining, "trailing bytes in result envelope")
    return chunks


def verify(pulse, data, bio, rust, work):
    token = secrets.token_hex(16)
    args = [rust, "serve-local-both", "0", "7", pulse, data, bio, work]
    with subprocess.Popen(args, cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as process:
        try:
            process.stdin.write(token.encode("ascii") + b"\n")
            process.stdin.close()
            with ThreadPoolExecutor(max_workers=1) as pool:
                pending = pool.submit(process.stdout.readline)
                try:
                    line = pending.result(timeout=5).decode("ascii").strip()
                except Exception:
                    process.kill()
                    raise
            label, address = line.split("\t")
            host, port = address.split(":")
            need((label, host) == ("simumonde-local-http-v1", "127.0.0.1"), "wrong bound host")

            def request(path, payload=None):
                headers = {"Host": address, "Authorization": "Bearer " + token}
                if payload is not None:
                    headers["Content-Type"] = CONTENT
                connection = HTTPConnection(host, int(port), timeout=260)
                try:
                    connection.request("GET" if payload is None else "POST",
                                       "/v1/synthetic/" + path, body=payload, headers=headers)
                    reply = connection.getresponse()
                    result = reply.read(16385)
                    need(len(result) <= 16384 and reply.getheader("Connection") == "close",
                         "unexpected response shape")
                    need(reply.getheader("Content-Type") == "application/vnd.simumonde.result+tsv"
                         and token.encode("ascii") not in result, "unexpected result format")
                    return reply.status, result
                finally:
                    connection.close()

            status, catalog = request("providers")
            need(status == 200 and catalog.splitlines()[1:] ==
                 [f"provider\t{p}\tnative-paths-supplied".encode("ascii") for p in PROVIDERS],
                 "wrong catalog")
            need(request("contract") ==
                 (409, b"simumonde-request-error-v1\texplicit-provider-required\n"),
                 "unexpected default provider")
            for provider in PROVIDERS:
                status, text = request(provider + "/contract")
                need(status == 200 and text.splitlines()[0].split(b"\t")[1] ==
                     provider.encode("ascii"), "incorrect selected contract")
            need(request("independent/run", PULSE_ONLY) ==
                 (422, b"simumonde-request-error-v1\tunsupported-request\n"),
                 "did not reject asymmetric capability")
            status, payload = request("independent/run", BASIC)
            need(status == 200, "independent execution refused")
            separate = split_results(payload)
            # One request via the named Pulse route and the BioGears low-level
            # process route is enough to check both independently.
            status, named = request("pulse-4.4.0/run", BASIC)
            expected = subprocess.run([rust, "request-stdin", "run", "biogears-8.2.0", bio, work],
                                      cwd=work, input=BASIC, capture_output=True, timeout=145,
                                      check=True).stdout
            need(status == 200 and [named, expected] == separate,
                 "one independently routed result differs")
            for raw in separate:
                fields = raw.split(b"\t")
                need(len(fields) == 11 and float(fields[4]) > float(fields[1]),
                     "actual run clock did not progress")
            need(process.wait(timeout=5) == 0 and not process.stderr.read(), "unclean exit")
            need(not list(Path(work).iterdir()), "unexpected files in operator workdir")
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
        verify(pulse, data, bio, rust, work)
    print(json.dumps({"scope": "simumonde-multi-provider-local-http-v1",
                      "matching_independent_results": list(PROVIDERS),
                      "provider_default_refused": True, "asymmetric_capability_refused": True,
                      "states_combined": False, "clinical_validation": False},
                     sort_keys=True))


if __name__ == "__main__":
    main()
