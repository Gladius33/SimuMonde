#!/usr/bin/env python3
"""Exercise the study tool from a fresh directory against a real local Pulse build."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from study_inputs import MANIFEST, MAX_ASSET, digest, native_identity, read_regular, require

PLAN = b"""simumonde-synthetic-airway-support-set-v1
profile	male	39	1.76	72
event	pulse-airway-obstruction-v1	1000	0.35
support-set	10000	pulse-showcase-inhaled-training-v1	pulse-default-virtual-support-v1
sample	0
sample	1000
sample	10000
sample	30000
sample	60000
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("rust", "pulse", "data"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    rust, pulse, data = (p.resolve(strict=True) for p in (args.rust, args.pulse, args.data))
    tool = Path(__file__).with_name("p01-study.py").resolve()
    identity = native_identity(rust, pulse)
    manifest = digest(read_regular(data / MANIFEST, MAX_ASSET))
    config = ["--rust", str(rust), "--pulse", str(pulse), "--data", str(data),
              "--rust-sha", identity["rust_api_sha256"], "--pulse-sha", identity["pulse_probe_sha256"],
              "--manifest-sha", manifest]
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        request, output = root / "request.tsv", root / "receipt.json"
        request.write_bytes(PLAN)

        def invoke(action, settings, expected_exit=0):
            p = subprocess.run([sys.executable, "-B", str(tool), action, str(output), *settings],
                               cwd=root, capture_output=True, timeout=520)
            require(p.returncode == expected_exit, f"unexpected {action} exit: {p.stderr!r}")
            if expected_exit == 0:
                require(not p.stderr, f"unexpected {action} diagnostic")
                return json.loads(p.stdout)

        captured = invoke("capture", [*config, "--request", str(request)])
        raw = output.read_bytes()
        inspected = invoke("verify", [])
        replayed = invoke("replay", config)
        require(captured["status"] == "captured" and inspected["status"] == "receipt-integrity-only"
                and replayed["status"] == "exact-replay" and output.read_bytes() == raw
                and len({r["result_sha256"] for r in (captured, inspected, replayed)}) == 1,
                "study capture/replay mismatch")
        invoke("capture", [*config, "--request", str(request)], 2)
        require(output.read_bytes() == raw, "capture clobbered an existing receipt")
        invoke("replay", [*config[:-1], "0" * 64], 2)
        output.write_bytes(raw.replace(b"fictional-training-only", b"clinical-use-asserted"))
        invoke("verify", [], 2)
    print(json.dumps({"scope": "fictional-training-only", "exact_replay": True,
                      "integrity_check_is_not_replay": True, "non_clobber": True, "tamper_rejected": True,
                      "clinical_validation": False, "result_sha256": replayed["result_sha256"],
                      "receipt_sha256": digest(raw)}, sort_keys=True))


if __name__ == "__main__":
    main()
