#!/usr/bin/env python3
"""Verify chosen observations over file and real dual-provider loopback routes."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import math
from pathlib import Path
import runpy
import subprocess
from tempfile import TemporaryDirectory

serve = runpy.run_path(str(Path(__file__).with_name("verify-http-readiness.py")))["serve"]
PROVIDERS = ("pulse-4.4.0", "biogears-8.2.0")
OBSERVATIONS = (("tidal-volume", "mL"), ("mean-arterial-pressure", "mmHg"), ("heart-rate", "1/min"))
SOURCE = (
    "simumonde-synthetic-observations-v1\nprofile\tmale\t35\t1.78\t75\n"
    "request\texercise\t0.15\t10000\n"
    + "".join(f"observe\t{name}\n" for name, _ in OBSERVATIONS)
).encode("ascii")


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def separate(data):
    header, rest = data.split(b"\n", 1)
    require(header == b"simumonde-independent-local-http-v1\t2\tnot-combined", "wrong envelope")
    for provider in PROVIDERS:
        metadata, rest = rest.split(b"\n", 1)
        fields = metadata.decode("ascii").split("\t")
        require(len(fields) == 3 and fields[:2] == ["provider", provider], "wrong provider")
        count = int(fields[-1])
        require(0 < count <= len(rest), "wrong body length")
        yield rest[:count]
        rest = rest[count:]
    require(not rest, "trailing bytes in response")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    with TemporaryDirectory() as work:
        source_path = Path(work, "observations.tsv")
        source_path.write_bytes(SOURCE)
        with serve(rust, pulse, data, bio, work, 4, timeout=260) as request:
            for provider in PROVIDERS:
                expected = (
                    f"simumonde-request-check-v1\t{provider}\tobservations\tcontract-only\tnot-executed\n"
                    + "".join(f"selected\t{name}\t{unit}\n" for name, unit in OBSERVATIONS)
                ).encode("ascii")
                require(request(provider + "/check", SOURCE) == (200, expected), "wrong preflight order")
            denied = SOURCE.replace(b"tidal-volume", b"oxygen-saturation")
            require(request("independent/run", denied) ==
                    (400, b"simumonde-request-error-v1\tinvalid-document\n"),
                    "missing measurement was not rejected")
            with ThreadPoolExecutor(max_workers=3) as pool:
                wire = pool.submit(request, "independent/run", SOURCE)
                direct = [pool.submit(subprocess.run, [rust, *prefix, "observe-scenario", native,
                         root, str(source_path)], cwd=work, capture_output=True, timeout=145,
                         check=True)
                         for prefix, native, root in (([], pulse, data), (["biogears"], bio, work))]
                status, response = wire.result()
                require(status == 200, "independent HTTP run failed")
                results = list(separate(response))
                require(results == [f.result().stdout for f in direct], "file and HTTP values differ")
            for provider, block in zip(PROVIDERS, results):
                rows = [line.split("\t") for line in block.decode("ascii").splitlines()]
                require(len(rows) == len(OBSERVATIONS), "wrong observation count")
                for row, (name, unit) in zip(rows, OBSERVATIONS):
                    require(len(row) == 10 and row[:2] ==
                            ["simumonde-selected-observation-v1", provider] and row[4:6] == [name, unit],
                            "wrong provider, observation ID or units")
                    before, after, first, last = map(float, row[6:])
                    require(math.isclose(after - before, 10.0, rel_tol=0.0, abs_tol=1e-8)
                            and all(map(math.isfinite, (first, last))), "invalid clock or measurement")
        require(source_path.read_bytes() == SOURCE, "input changed during evaluation")
    print(json.dumps({"scope": "simumonde-selected-observations-local-http-v1",
                      "matching_provider_rows": 6, "providers": list(PROVIDERS),
                      "units_and_clock_checked": True, "undeclared_signal_refused": True,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
