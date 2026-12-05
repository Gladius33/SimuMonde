#!/usr/bin/env python3
"""Verify four matched native physiology branches with a bounded virtual preset."""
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
FIELDS, read_native, bits = (native[name] for name in ("FIELDS", "read_native", "bits"))


def audit(case, onset, transport, api, probe, data, root):
    profile, coefficients, effort, grid = case
    marker = b"sample-ms\t0\n"
    raw = neutral(case).replace(b"model\tcardio-renal-pulmonary-v1", b"model\tcardio-renal-preset-v1")
    require(raw.count(marker) == 1, "invalid neutral baseline")
    request = raw.replace(marker, f"parameter\tvirtual-preset-ms\t{onset}\n".encode() + marker)
    masks = (("0", "0", "0"), ("0", "0", "0"), coefficients, coefficients)
    arms = ("none", "fixed", "none", "fixed")

    def direct(arm, which):
        raw = run([probe, "--cardio-renal-preset", data, *profile, *arm, *effort, onset, which, *grid], root)
        head, *rows = raw.decode("ascii").splitlines()
        key, *header = head.split("\t")
        require(key == "simumonde-native-cardio-renal-preset-v1" and header[-2:] == [onset, which],
                "native preset identity mismatch")
        idx = next(i for i, line in enumerate(rows) if line.startswith(f"observation\t{onset}\t"))
        require(rows.pop(idx+1) == f"virtual-preset\t{onset}\t{which}\tfictional-model-only",
                "preset was not handled after emitting the boundary sample")
        base = "\n".join(("\t".join(("simumonde-native-cardio-renal-pulmonary-v1",*header[:-2])),*rows,""))
        return read_native(base.encode(), arm, effort, grid)

    with ThreadPoolExecutor(max_workers=2) as pool:
        future = [pool.submit(direct, *pair) for pair in zip(masks,arms,strict=True)]
        if transport == "http":
            with serve(api, probe, data, root) as send:
                status, declared = send("check", request)
                require(status == 200 and b"fixed-model-only-no-care-settings" in declared, "missing explicit preset contract")
                status, installed = send("study-check", request)
                require(status == 200 and b"cardio-renal-preset\tnative-contract-verified\tno-model-executed" in installed,
                        "the declared model did not verify its installed driver")
                status, invalid = send("run", request.replace(b"virtual-preset-ms", b"custom-device-flow"))
                require(status == 400 and b"observed\t" not in invalid, "author supplied care settings")
                status, received = send("run", request)
                require(status == 200, f"preset run refused: {status} {received!r}")
        else:
            declared = run([api, "request-stdin", "check", "pulse-4.4.0"], root, request)
            require(b"fixed-model-only-no-care-settings" in declared,"missing preset contract")
            received = run([api, "request-stdin", "run", "pulse-4.4.0", probe, data], root, request)
        traces = [f.result() for f in future]
    for i, j in ((0,1),(2,3)):
        for t in grid:
            if int(t) <= int(onset):
                require(bits(traces[i][t]) == bits(traces[j][t]), "preset changed the pre-command prefix")
    rows = received.decode("ascii").splitlines()
    require(rows[0].startswith("simumonde-cardio-renal-preset-result-v1\tpulse-4.4.0\t5e29e5b")
            and f"virtual-preset\t{onset}\tfixed-model-only-no-care-settings" in rows
            and "arms\treference-no-preset\treference-fixed-preset\tcombined-no-preset\tcombined-fixed-preset" in rows
            and rows[-1] == f"complete\t{len(grid)}\tno-patient-treatment-or-outcomes-inferred",
            "response lost the experimental scope")
    pairs = ((t, k, f, u) for t in grid for k, (f, u) in enumerate(FIELDS))
    for (t, k, field, unit), line in zip(pairs, (r for r in rows if r.startswith("observed\t")), strict=True):
        tag, at, sign, u, *declared = line.split("\t")
        a,b,c,d = (tr[t][k] for tr in traces)
        require((tag,at,sign,u) == ("observed",t,field,unit)
                and bits(declared) == bits((a,b,c,d,(d-c)-(b-a))), "premature or different native result")
    divergence = [sum(bits(traces[i][t]) != bits(traces[i+1][t]) for t in grid if int(t)>int(onset))
                  for i in (0,2)]
    return {"profile": profile[0], "transport": transport, "preset_before_exercise": int(onset)<int(effort[0]),
            "native_values": len(grid)*len(FIELDS)*4, "matched_contrasts": len(grid)*len(FIELDS),
            "same_prefix": True, "post_preset_changed_rows_by_pair": divergence, "reply_sha256": digest(received)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("api", "probe", "data"):
        parser.add_argument("--" + name, type=Path, required=True)
    for name in ("api", "probe"):
        parser.add_argument("--" + name + "-sha256", required=True)
    args = parser.parse_args()
    with TemporaryDirectory(prefix="simumonde-cardiorenal-preset-") as work:
        root = Path(work)
        api = stage(args.api, root / "api", args.api_sha256)
        probe = stage(args.probe, root / "probe", args.probe_sha256)
        data = root / "assets"
        actual, _ = snapshot_data(args.data, data)
        require(actual == MANIFEST, "native asset identity was not verified")
        with ThreadPoolExecutor(max_workers=2) as pool:
            cases = list(pool.map(lambda p: audit(p[0],*p[1],api,probe,data,root),
                                  zip(CASES,(("4500","http"),("2000","stdio")),strict=True)))
    print(json.dumps({"scope": "bounded-fictional-multiphysiology-preset-comparison",
                      "api_sha256": args.api_sha256, "probe_sha256": args.probe_sha256,
                      "manifest_sha256": actual, "clinical_validation": False,
                      "author_settings_refused": True, "cases": cases}, sort_keys=True))


if __name__ == "__main__":
    main()
