#!/usr/bin/env python3
"""Verify ordered operator-selected native fields through the standard local API."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory

from study_inputs import digest, require, snapshot_data

helper = runpy.run_path(str(Path(__file__).with_name("verify-cardio-renal-standard-api.py")))
CASES, MANIFEST, stage, run, serve, neutral = (helper[name] for name in
    ("CASES", "MANIFEST", "stage", "run", "serve", "neutral"))
native = runpy.run_path(str(Path(__file__).with_name("verify-cardio-renal-pulmonary.py")))
FIELDS, NAMES, read_native, bits = (native[name] for name in ("FIELDS", "NAMES", "read_native", "bits"))


def audit(case, ids, transport, api, probe, data, root):
    profile, coefficients, effort, grid = case
    marker = b"sample-ms\t0\n"
    raw = neutral(case)
    require(raw.count(marker) == 1, "invalid neutral baseline")
    observe = b"".join(f"observe\t{name}\n".encode() for name in ids)
    request = raw.replace(marker, observe + marker)
    lung, left, right = coefficients
    masks = (("0", "0", "0"), (lung, "0", "0"), ("0", left, right), coefficients)
    choices = [(i, f, u) for signal in ids for i, (f, u) in enumerate(FIELDS) if f == signal]
    require(len(choices) == len(ids), "invalid observation request")
    with ThreadPoolExecutor(max_workers=2) as pool:
        future = [pool.submit(run, [probe, "--cardio-renal-pulmonary", data,
                                    *profile, *arm, *effort, *grid], root)
                  for arm in masks]
        if transport == "http":
            with serve(api, probe, data, root) as send:
                status, declared = send("check", request)
                require(status == 200 and b"projection\trequest-selected\t" in declared, "missing projection")
                status, installed = send("study-check", request)
                require(status == 200 and b"native-contract-verified\tno-model-executed" in installed,
                        "readiness did not inspect the installed provider")
                status, invalid = send("run", request.replace(observe, observe + b"observe\tpatient-risk\n"))
                require(status == 400 and b"observed\t" not in invalid, "unsupported observation ran")
                status, received = send("run", request)
                require(status == 200, f"projected HTTP run failed: {status}")
        else:
            declared = run([api, "request-stdin", "check", "pulse-4.4.0"], root, request)
            received = run([api, "request-stdin", "run", "pulse-4.4.0", probe, data], root, request)
        provenance = [read_native(f.result(), m, effort, grid) for f, m in zip(future, masks, strict=True)]
    wanted_decl = [f"selected\t{f}\t{u}" for _, f, u in choices]
    require([x for x in declared.decode().splitlines() if x.startswith("selected\t")] == wanted_decl,
            "projection declaration is in the wrong order or units")
    rows = received.decode("ascii").splitlines()
    require(f"projection\trequest-selected\t{len(ids)}" in rows
            and rows[-1] == f"complete\t{len(grid)}\tno-patient-treatment-or-outcomes-inferred",
            "wrong projection or final frontier")
    pairs = ((t, k, f, u) for t in grid for k, f, u in choices)
    for (t, k, name, unit), line in zip(pairs, (r for r in rows if r.startswith("observed\t")), strict=True):
        tag, at, field, units, *reported = line.split("\t")
        a, b, c, d = (br[t][k] for br in provenance)
        require((tag, at, field, units) == ("observed", t, name, unit)
                and bits(reported) == bits((a, b, c, d, (d - b) - (c - a))),
                "projected output differs from direct native values")
    signed = [f"negative-selected-native-renal-samples\t{name}\t{signal}\t{sum(br[t][k] < 0 for t in grid)}"
              for k, signal, _ in choices if k >= 7 for name, br in zip(NAMES, provenance, strict=True)]
    require([r for r in rows if r.startswith("negative-")] == signed,
            "signed-scope summary leaked an unselected value or omitted a selected diagnostic")
    return {"profile": profile[0], "transport": transport, "signals": list(ids), "points": len(grid),
            "matched_native_values": len(grid) * len(ids) * 4,
            "matched_contrasts": len(grid) * len(ids), "reply_sha256": digest(received)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("api", "probe", "data"):
        parser.add_argument("--" + name, type=Path, required=True)
    for name in ("api", "probe"):
        parser.add_argument("--" + name + "-sha256", required=True)
    args = parser.parse_args()
    settings = ((("cardiac-output", "native-glomerular-net-path-flow", "oxygen-saturation"), "http"),
                (("renal-blood-flow", "mean-arterial-pressure"), "stdio"))
    with TemporaryDirectory(prefix="simumonde-cardiorenal-projection-") as work:
        root = Path(work)
        api = stage(args.api, root / "api", args.api_sha256)
        probe = stage(args.probe, root / "probe", args.probe_sha256)
        data = root / "assets"
        actual, _ = snapshot_data(args.data, data)
        require(actual == MANIFEST, "native asset identity was not verified")
        with ThreadPoolExecutor(max_workers=2) as pool:
            cases = list(pool.map(lambda p: audit(p[0], *p[1], api, probe, data, root),
                                  zip(CASES, settings, strict=True)))
    print(json.dumps({"scope": "bounded-author-selected-multi-condition-observations",
                      "api_sha256": args.api_sha256, "probe_sha256": args.probe_sha256,
                      "manifest_sha256": actual, "clinical_validation": False,
                      "unsupported_observations_refused": True, "cases": cases}, sort_keys=True))


if __name__ == "__main__":
    main()
