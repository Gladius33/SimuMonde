#!/usr/bin/env python3
"""Prove the data-only scenario route on both configured native providers."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from verify import output, verify_data

PROFILE = ("female", "53", "1.70", "66")
REQUEST = ("exercise", "0.15", "10000")
PAYLOAD = ("simumonde-synthetic-scenario-v1\n" + "\t".join(("profile", *PROFILE)) + "\n"
           + "\t".join(("request", *REQUEST)) + "\n").encode("ascii")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pulse_probe", type=Path)
    parser.add_argument("pulse_data_root", type=Path)
    parser.add_argument("biogears_probe", type=Path)
    parser.add_argument("rust_probe", type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in
                              (args.pulse_probe, args.pulse_data_root, args.biogears_probe, args.rust_probe)]
    pin = verify_data(Path(data))
    with TemporaryDirectory() as work, TemporaryDirectory() as second:
        scenario = Path(work) / "scenario.tsv"
        scenario.write_bytes(PAYLOAD)
        check = output([rust, "validate-scenario", str(scenario), "pulse-4.4.0", "biogears-8.2.0"], work, 4)
        assert [x[1] for x in check] == ["pulse-4.4.0", "biogears-8.2.0"]
        assert all(x[2:] == ["contract-only", "native-installation-unchecked", "not-executed"] for x in check)
        with ThreadPoolExecutor(max_workers=2) as pool:
            incoming = pool.submit(output, [rust, "compare-scenario", pulse, data, bio, work, str(scenario)], work, 270)
            direct = pool.submit(output, [rust, "compare-providers", pulse, data, bio, second, *PROFILE, *REQUEST], second, 270)
            actual, expected = incoming.result(), direct.result()
        assert len(actual) == 2 and actual == expected
        assert scenario.read_bytes() == PAYLOAD
        bad = Path(work)/"bad.tsv"
        bad.write_bytes(PAYLOAD + b"executable\t/forbidden/not-evaluated\n")
        rejected = subprocess.run([rust, "compare-scenario", "not-an-executable", data, bio, work, str(bad)],
                                  cwd=work, capture_output=True, timeout=4)
        assert rejected.returncode and not rejected.stdout and b"BadSchema" in rejected.stderr
    print(json.dumps({"scope": "simumonde-scenario-file-transport-v1",
                      "matching_provider_results": 2, "input_bytes_unchanged": True,
                      "path_override_refused": True, "validation_without_execution": True,
                      "manifest_sha256": pin, "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
