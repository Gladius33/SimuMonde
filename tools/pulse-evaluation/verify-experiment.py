#!/usr/bin/env python3
"""Compare a neutral envelope with the same explicitly authored native study."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import runpy
import sys
from tempfile import TemporaryDirectory

helpers = runpy.run_path(str(Path(__file__).with_name("verify-fluid-course.py")))
serve, execute, need = (helpers[k] for k in ("serve", "execute", "need"))


def body(*rows):
    return ("\n".join(rows) + "\n").encode("ascii")


def check(pulse, root, bio, rust, profile, carbohydrate):
    model = "digestive-carbohydrate-v1" if carbohydrate else "digestive-water-v1"
    output = "carbohydrate-course" if carbohydrate else "digestive-intake"
    amount = "9" if carbohydrate else "22"
    hydration = "0.1" if carbohydrate else "0"
    initial = "pulse-hydration-initial-state-v1" if carbohydrate else "none"
    unit_field = "carbohydrate-g" if carbohydrate else "water-ml"
    action = "carbohydrate-input" if carbohydrate else "water-input"
    timeline = ("0", "1000", "2000", "10000", "30000")
    if carbohydrate:
        timeline += ("60000",)
    neutral = body(
        "simumonde-fictional-experiment-v1", profile, f"model\t{model}",
        f"parameter\t{unit_field}\t{amount}", "parameter\tat-ms\t1000",
        f"parameter\tinitial-hydration\t{hydration}", *(f"sample-ms\t{t}" for t in timeline),
    )
    original = body(
        f"simumonde-synthetic-{output}-v1", profile, f"initial-state\t{initial}\t{hydration}",
        f"{action}\t1000\t{amount}", *(f"sample\t{t}" for t in timeline),
    )
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=2) as pool:
        cmd = [rust, "request-stdin", "run", "pulse-4.4.0", pulse, root]
        with serve(rust, pulse, root, bio, work, 3, timeout=250) as send:
            expected = pool.submit(execute, cmd, work, original)
            neutral_cli = pool.submit(execute, cmd, work, neutral)
            status, declared = send("pulse-4.4.0/check", neutral)
            need(status == 200 and b"contract-only\tnot-executed" in declared, "bad check")
            status, actual = send("pulse-4.4.0/run", neutral)
            need(status == 200 and actual == expected.result() == neutral_cli.result(),
                 "transport or envelope changed the simulation")
            status, problem = send("pulse-4.4.0/run", neutral.replace(model.encode(), b"unlisted-model"))
            need(status == 422 and problem == b"simumonde-request-error-v1\tunsupported-model\n",
                 "unlisted model was not refused")
    lines = actual.splitlines()
    need(lines[0].startswith(f"simumonde-api-{output}-v1\tpulse-4.4.0\t".encode())
         and len(lines) == 1 + 2 * len(timeline), "missing native observations")
    return {"model": model, "matched_rows": len(lines) - 1,
            "result_sha256": hashlib.sha256(actual).hexdigest()}


def main():
    pulse, root, bio, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = [
        check(pulse, root, bio, rust, "profile\tmale\t40\t1.76\t72", False),
        check(pulse, root, bio, rust, "profile\tfemale\t43\t1.68\t65", True),
    ]
    print(json.dumps({"cases": cases, "native_envelopes_byte_equal": True,
                      "http_equals_stdio": True, "unknown_model_refused": True,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
