"""Measure one trusted Linux API subprocess in a fresh Python process."""
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import time

# Keep discovery and pure data validation importable by all CI platforms.
if sys.platform == "linux":
    import resource
else:
    resource = None

SAMPLE_KEY = "simumonde-native-study-metric-v1"
LIMIT = 16384
TIMEOUT = 500


def require(ok, message):
    if not ok:
        raise ValueError(message)


def summarize(before, after, spent_ns, expected_hash, measured):
    require(before.ru_maxrss == 0, "fresh sampling process required for independent RSS")
    require(spent_ns > 0 and after.ru_maxrss > 0, "no native usage measurement")
    user, system = (after.ru_utime-before.ru_utime), (after.ru_stime-before.ru_stime)
    require(all(math.isfinite(x) and x >= 0 for x in (user, system)), "invalid child CPU accounting")
    hash_value = hashlib.sha256(measured).hexdigest()
    require(0 < len(measured) <= LIMIT and hash_value == expected_hash,
            "measured result does not match the previously verified receipt")
    return {"schema": SAMPLE_KEY, "wall_ns": spent_ns, "child_cpu_user_s": user,
            "child_cpu_system_s": system, "largest_waited_process_rss_kib": after.ru_maxrss,
            "result_sha256": hash_value}


def one_process(command, request, expected_hash, work):
    require(sys.platform == "linux" and resource is not None, "native sampling requires Linux")
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    require(before.ru_maxrss == 0, "fresh sampling process required for independent RSS")
    start = time.monotonic_ns()
    run = subprocess.run(
        command, input=request, cwd=work, capture_output=True, timeout=TIMEOUT,
        env={"PATH": os.defpath, "LC_ALL": "C", "HOME": str(work), "TMPDIR": str(work)},
    )
    spent = time.monotonic_ns() - start
    require(run.returncode == 0 and not run.stderr, "measured runtime did not complete successfully")
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    return summarize(before, after, spent, expected_hash, run.stdout)


def main():
    # This internal worker starts only from the locally measured operator
    # script. CLI paths are private verified copies, never receipt-supplied.
    if len(sys.argv) != 6:
        raise SystemExit(2)
    api, pulse, data, work, expected_hash = sys.argv[1:]
    work = Path(work)
    body = sys.stdin.buffer.read(32769)
    require(0 < len(body) <= 32768, "bounded request required")
    result = one_process([api, "request-stdin", "run", "pulse-4.4.0", pulse, data], body, expected_hash, work)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
