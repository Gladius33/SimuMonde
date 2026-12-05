#!/usr/bin/env python3
"""Profile repeated offline execution of a previously verified fictional P01 receipt."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import runpy
import statistics
import subprocess
import sys
import tempfile

from native_study_metrics import SAMPLE_KEY, TIMEOUT
from study_inputs import RECEIPT_LIMIT, SHA_RE, native_identity, read_regular, require, snapshot_data, snapshot_native

SCOPE = "fictional-exact-native-study-recomputation"
OUTPUT = "simumonde-native-study-benchmark-v1"
LIMITS = {
    "wall_ns": "elapsed startup, native initialization, simulation and receipt",
    "child_cpu_user_s": "waited child CPU user seconds",
    "child_cpu_system_s": "waited child CPU system seconds",
    "largest_waited_process_rss_kib": "largest waited process peak, not simultaneous process-tree memory",
}


def summarize(samples, expected):
    require(2 <= len(samples) <= 5, "benchmark needs two to five independent samples")
    for item in samples:
        require(set(item) == {"schema", "result_sha256", *LIMITS}
                and item["schema"] == SAMPLE_KEY and item["result_sha256"] == expected,
                "unexpected native benchmark sample")
        for field in ("wall_ns", "largest_waited_process_rss_kib"):
            require(type(item[field]) is int and item[field] > 0, "invalid native duration or memory peak")
        for field in ("child_cpu_user_s", "child_cpu_system_s"):
            require(type(item[field]) in (int, float) and math.isfinite(item[field]) and item[field] >= 0,
                    "invalid native CPU seconds")
    return {key: {"min": min(values), "median": statistics.median(values), "max": max(values)}
            for key, values in ((k,[item[k] for item in samples]) for k in LIMITS)}


def checked_receipt(path, expected, work):
    raw = read_regular(path, RECEIPT_LIMIT)
    require(hashlib.sha256(raw).hexdigest() == expected, "trusted receipt digest does not match")
    copied = work / "receipt.json"
    with copied.open("xb") as file:
        file.write(raw)
    tool = runpy.run_path(str(Path(__file__).with_name("p01-study.py")))
    return tool["read_receipt"](copied)


def sample_in_isolation(request, meta, api, pulse, data, work):
    expected = meta["identity"]
    native = {k:v for k,v in expected.items() if k != "technical_manifest_sha256"}
    api, pulse = snapshot_native(api, pulse, work / "runtime", native)
    root = work / "data"
    manifest, _ = snapshot_data(data, root)
    require(manifest == expected["technical_manifest_sha256"], "unexpected native technical manifest")
    worker = Path(__file__).with_name("native_study_metrics.py").resolve(strict=True)
    env = {"PATH": os.defpath, "LC_ALL": "C", "PYTHONDONTWRITEBYTECODE": "1"}
    result = subprocess.run(
        [sys.executable, "-B", str(worker), str(api), str(pulse), str(root), str(work), meta["result_sha256"]],
        input=request, capture_output=True, timeout=TIMEOUT+10, cwd=work, env=env,
    )
    require(result.returncode == 0 and not result.stderr and 0 < len(result.stdout) <= 4096,
            "trusted native study did not measure or reproduce exactly")
    require(native_identity(api, pulse) == native, "measured binary snapshot changed")
    return json.loads(result.stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipt", type=Path)
    parser.add_argument("--receipt-sha256", required=True)
    for name in ("api", "pulse", "data"):
        parser.add_argument("--"+name, type=Path, required=True)
    parser.add_argument("--samples", type=int, default=3)
    args = parser.parse_args()
    try:
        require(sys.platform == "linux", "benchmark accounting is supported on Linux only")
        require(2 <= args.samples <= 5 and SHA_RE.fullmatch(args.receipt_sha256),
                "two to five samples and a trusted receipt digest are required")
        api, pulse, data = (Path(os.path.abspath(p)) for p in (args.api,args.pulse,args.data))
        samples = []
        with tempfile.TemporaryDirectory(prefix="simumonde-native-profile-") as directory:
            work = Path(directory)
            meta, request, _ = checked_receipt(args.receipt, args.receipt_sha256, work)
            for i in range(args.samples):
                loc = work / f"sample-{i}"
                loc.mkdir(mode=0o700)
                samples.append(sample_in_isolation(request, meta, api, pulse, data, loc))
        report = {"schema": OUTPUT, "scope": SCOPE, "limits": LIMITS,
                  "host": {"release": platform.release(), "machine": platform.machine(),
                           "available_logical_cpus": len(os.sched_getaffinity(0))},
                  "reading_snapshot_is_outside_wall_interval": True,
                  "receipt_sha256": args.receipt_sha256, "identity": meta["identity"],
                  "request_sha256": meta["request_sha256"], "result_sha256": meta["result_sha256"],
                  "samples": samples, "summary": summarize(samples, meta["result_sha256"]),
                  "clinical_validation": False, "checkpoint_equivalence_claimed": False}
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(2, f"native benchmark refused: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
