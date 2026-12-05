#!/usr/bin/env python3
"""Compare three fictional branches to separate native Pulse runs."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import runpy
import struct
import sys
from tempfile import TemporaryDirectory

helpers = runpy.run_path(str(Path(__file__).with_name("verify-fluid-course.py")))
serve, execute, need, rows = (helpers[k] for k in ("serve", "execute", "need", "rows"))
PRESETS = ("no-support", "pulse-default-virtual-support-v1", "pulse-showcase-inhaled-training-v1")
PROOFS = ("no-support", "oxygen-action-accepted", "inhaler-observed")
BOUNDARY = "sample-before-exacerbation"


def bits(values):
    return [struct.pack(">d", float(value)) for value in values]


def check(pulse, root, bio, rust, profile, initial, event, onset, support):
    timeline = ("0", "1000", "2000", "10000", "20000", "30000", "60000")
    fields = ("initial-bronchitis","initial-left","initial-right",
              "event-bronchitis","event-left","event-right")
    request = ("\n".join(("simumonde-fictional-experiment-v1",
                         "\t".join(("profile", *profile)), "model\tcopd-support-comparison-v1",
                         f"parameter\tat-ms\t{onset}", f"parameter\tsupport-ms\t{support}",
                         *(f"parameter\t{k}\t{v}" for k, v in zip(fields, initial + event)),
                         *(f"sample-ms\t{t}" for t in timeline), ""))).encode("ascii")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=4) as pool:
        with serve(rust, pulse, root, bio, work, 2, timeout=250) as send:
            status, declared=send("pulse-4.4.0/check",request)
            need(status == 200 and b"matching-native-build-with-pinned-upstream-showcase" in declared,
                 "missing native preflight")
            direct = [pool.submit(execute, [pulse, "--copd-support", root, *profile,
                                            "event", onset, *initial, *event, support, preset, *timeline],
                                  work) for preset in PRESETS]
            cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0", pulse, root], work, request)
            status, actual=send("pulse-4.4.0/run",request)
            need(status == 200 and actual == cli.result(), "different APIs")
    api = rows(actual)
    need(api[0] == ["simumonde-api-copd-support-v1","pulse-4.4.0","5e29e5b",
                    onset,support,"20","no-ranking","clinical-use-unsupported"]
         and api[1][-1] == "oxygen-saturation:fraction"
         and len(api) == 2 + len(PRESETS) * (1 + len(timeline)), "unexpected API contract")
    parsed = []
    for i, (preset, proof, task) in enumerate(zip(PRESETS, PROOFS, direct)):
        native=rows(task.result())
        need(native[0][:8] == ["simumonde-native-copd-support-v1","pulse-4.4.0","4.4.0",
                              "5e29e5b","event",onset,"20",str(len(timeline))]
             and bits(native[0][8:14]) == bits(initial + event) and native[0][14:] == [BOUNDARY,support,preset]
             and native[-1] == ["complete",timeline[-1],BOUNDARY,proof]
             and [row for row in native if row[0] == "event"] == [["event",onset,"applied"]]
             and [row for row in native if row[0] == "support"] == [["support",support,preset]],
             "unbound native support receipt")
        offset=2+i*(1+len(timeline))
        need(api[offset] == ["branch",preset,proof], "wrong branch")
        arm=api[offset+1:offset+1+len(timeline)]
        physiology=[r for r in native if r[0] == "observation"]
        oxygen=[r for r in native if r[0] == "oxygen"]
        need(len(physiology) == len(oxygen) == len(arm) == len(timeline), "missing rows")
        for t, n, o, a in zip(timeline, physiology, oxygen, arm):
            need(len(a) == 9 and n[:2] == ["observation",t] and o[:2] == ["oxygen",t]
                 and a[:3] == ["observation",preset,t] and bits(n[2:]+o[2:]) == bits(a[3:]),
                 "native numerical mismatch")
        parsed.append(arm)
    boundary=timeline.index(support)+1
    same=lambda a,b: bits(a[3:]) == bits(b[3:])
    for arm in parsed[1:]:
        need(all(same(a,b) for a,b in zip(parsed[0][:boundary],arm[:boundary]))
             and any(not same(a,b) for a,b in zip(parsed[0][boundary:],arm[boundary:])),
             "no causal difference against separate reference")
    need(any(not same(a,b) for a,b in zip(parsed[1][boundary:],parsed[2][boundary:])),
         "support mechanisms did not produce different observed output")
    return {"profile":profile[0],"matched_native_api_rows":len(PRESETS)*len(timeline),
            "response_sha256":hashlib.sha256(actual).hexdigest()}


def main():
    pulse, root, bio, rust=(str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = [
        check(pulse,root,bio,rust,("female","43","1.68","65"),("0.1","0.08","0.06"),
              ("0.35","0.22","0.18"),"1000","10000"),
        check(pulse,root,bio,rust,("male","39","1.76","72"),("0.12","0.09","0.05"),
              ("0.33","0.19","0.24"),"2000","10000"),
    ]
    print(json.dumps({"cases":cases,"matches_native":True,"http_equals_stdio":True,
                      "identical_pre_support":True,"distinct_native_signals":True,
                      "clinical_validation":False,"scope":"fictional-copd-distinct-support-only"},
                     sort_keys=True))


if __name__ == "__main__":
    main()
