#!/usr/bin/env python3
"""Compare matched native/stdio/HTTP courses through one modeled input."""
import hashlib
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import runpy
import struct
import sys
from tempfile import TemporaryDirectory

helpers = runpy.run_path(str(Path(__file__).with_name("verify-fluid-course.py")))
serve, execute, need, rows = (helpers[k] for k in ("serve", "execute", "need", "rows"))
GRID = ("0", "1000", "2000", "10000", "30000")
BOUNDARY = "1000"
TOKEN = "boundary-observed-before-input"


def bits(values):
    return [struct.pack(">d", float(value)) for value in values]


def check(pulse, root, bio, rust, profile, model, shape, amount, carbohydrate=False):
    mode = "carbohydrate-course" if carbohydrate else "digestive-intake"
    action = "carbohydrate-input" if carbohydrate else "water-input"
    timeline = (*GRID, "60000", "120000") if carbohydrate else GRID
    signals = 10 if carbohydrate else 9
    payload = "\n".join((f"simumonde-synthetic-{mode}-v1",
                         "\t".join(("profile", *profile)),
                         "\t".join(("initial-state", model, shape)),
                         f"{action}\t{BOUNDARY}\t{amount}",
                         *(f"sample\t{t}" for t in timeline), "")).encode("ascii")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
        with serve(rust, pulse, root, bio, work, 2, timeout=250) as send:
            status, declared = send("pulse-4.4.0/check", payload)
            expected = (b"selected\tgastric-carbohydrate\tg\nselected\tblood-glucose\tmg/dL\n"
                        if carbohydrate else b"selected\tstomach-water\tmL\n")
            need(status == 200 and expected in declared, "bad preflight")
            direct = [pool.submit(execute, [pulse, f"--{mode}", root, *profile,
                                            model, shape, BOUNDARY, level, *timeline], work)
                      for level in ("0", amount)]
            cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0",
                                       pulse, root], work, payload)
            status, actual = send("pulse-4.4.0/run", payload)
            need(status == 200 and actual == cli.result(), "Rust transports differ")
    api = rows(actual)
    need(api[0] == [f"simumonde-api-{mode}-v1", "pulse-4.4.0", "5e29e5b",
                    model, BOUNDARY, amount, TOKEN, "clinical-use-unsupported"]
         and len(api) == 1 + 2 * len(timeline), "invalid API pair")
    observed = []
    for i, (arm, level, receipt, task) in enumerate(zip(
            ("reference", action), ("0", amount), ("reference", "applied"), direct)):
        native = rows(task.result())
        need(native[0][:5] == [f"simumonde-native-{mode}-v1", "pulse-4.4.0", "4.4.0",
                               "5e29e5b", model]
             and bits(native[0][5:6]) == bits([shape])
             and native[0][6:] == [BOUNDARY, level, str(len(timeline)), TOKEN]
             and native[-1] == ["complete", timeline[-1], TOKEN]
             and native[3] == ["input", BOUNDARY, level, receipt], "invalid native pair")
        mapped = native[1:3] + native[4:-1]
        branch = api[1 + i * len(timeline):1 + (i + 1) * len(timeline)]
        for t, n, a in zip(timeline, mapped, branch):
            need(len(n) == signals and len(a) == signals + 1 and n[:2] == ["observation", t]
                 and a[:3] == ["observation", arm, t] and bits(n[2:]) == bits(a[3:]),
                 "native/API mismatch")
        observed.append(branch)
    ref, intervention = observed
    need(all(bits(a[3:]) == bits(b[3:]) for a, b in zip(ref[:2], intervention[:2])),
         "prefix diverged before input")
    gastric_index = -2 if carbohydrate else -1
    need(any(float(b[gastric_index]) > float(a[gastric_index]) for a, b in zip(ref[2:], intervention[2:])),
         "no modeled gastric increase after input")
    if carbohydrate:
        need(any(bits(a[-1:]) != bits(b[-1:]) for a, b in zip(ref[2:], intervention[2:])),
             "no separation in native glucose readout at the sampled times")
    return {"profile": profile[0], "matched_rows": 2 * len(timeline),
            "response_sha256": hashlib.sha256(actual).hexdigest()}


def main():
    carbohydrate = sys.argv[-1] == "--carbohydrate"
    paths = sys.argv[1:-1] if carbohydrate else sys.argv[1:]
    pulse, root, bio, rust = (str(Path(x).resolve(strict=True)) for x in paths)
    amounts = ("12", "9") if carbohydrate else ("35", "22")
    cases = [
        check(pulse, root, bio, rust, ("male", "39", "1.76", "72"), "none", "0", amounts[0], carbohydrate),
        check(pulse, root, bio, rust, ("female", "41", "1.66", "62"),
              "pulse-hydration-initial-state-v1", "0.1", amounts[1], carbohydrate),
    ]
    scope = "fictional-carbohydrate-model-only" if carbohydrate else "fictional-digestive-model-only"
    changed = "native_gastric_and_glucose_outputs_changed" if carbohydrate else "native_stomach_water_changed"
    print(json.dumps({"scope": scope, "cases": cases, "matches_native": True, "http_equals_stdio": True,
                      "identical_pre_input": True, changed: True, "clinical_validation": False},
                     sort_keys=True))


if __name__ == "__main__":
    main()
