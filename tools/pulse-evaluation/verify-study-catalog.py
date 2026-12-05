#!/usr/bin/env python3
"""Verify declared and actual study drivers without executing any simulation."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
from tempfile import TemporaryDirectory

serve = runpy.run_path(str(Path(__file__).with_name("verify-http-readiness.py")))["serve"]


def require(ok, message):
    if not ok:
        raise ValueError(message)


def execute(cmd, work):
    process = subprocess.run(cmd, cwd=work, capture_output=True, timeout=20)
    require(process.returncode == 0 and not process.stderr, "unexpected contract probe failure")
    return process.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("rust", "plain", "showcase", "old_probe", "data", "biogears"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    rust, plain, showcase, old, data, bio = (str(p.resolve(strict=True)) for p in vars(args).values())
    with TemporaryDirectory() as work:
        declared = execute([rust, "study-catalog", "declared"], work)
        require(b"declared-only\tno-simulation\tclinical-use-unsupported" in declared
                and b"native-contract\t" not in declared, "declaration claims installed proof")
        out = {}
        for label, probe, option in (
            ("plain", plain, b"not-installed-in-probe"),
            ("showcase", showcase, b"installed-contract-verified"),
        ):
            native = execute([probe, "--study-contract"], work)
            cli = execute([rust, "study-catalog", "configured", probe, data], work)
            require(cli.startswith(declared)
                    and b"native-contract\t4.4.0\t5e29e5b\tno-simulation\n" in cli
                    and b"native-optional-preset\tpulse-showcase-inhaled-training-v1\t" + option + b"\n" in cli,
                    "bad configured contract")
            require((native.endswith(b"showcase-compiled\n")) == (label == "showcase"),
                    "bad native option declaration")
            with serve(rust, probe, data, bio, work, 2) as request:
                require(request("pulse-4.4.0/study-catalog") == (200, cli), "transport mismatch")
                require(request("biogears-8.2.0/study-catalog") ==
                        (422, b"simumonde-request-error-v1\tunsupported-request\n"),
                        "unrelated engine was presented as supporting studies")
            out[label] = hashlib.sha256(cli).hexdigest()
        # A provider from the same upstream revision is insufficient without this driver.
        proc = subprocess.run([rust, "study-catalog", "configured", old, data],
                              cwd=work, capture_output=True, timeout=10)
        require(proc.returncode == 2 and not proc.stdout and b"native-failure" in proc.stderr,
                "old native driver was treated as installed")
    print(json.dumps({"scope": "fictional-study-contract-only", "http_equals_cli": True,
                      "old_driver_rejected": True, "model_executed": False, "receipts": out}, sort_keys=True))


if __name__ == "__main__":
    main()
