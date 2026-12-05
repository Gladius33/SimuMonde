#!/usr/bin/env python3
"""Check exact fidelity of checkpoint diagnostics, not exact vendor state."""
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


def bits(values):
    return [struct.pack(">d", float(value)) for value in values]


def check(pulse, root, bio, rust, profile, initial, event, onset, cut):
    timeline = ("0", "1000", "2000", "10000", "20000", "30000")
    fields = ("initial-bronchitis", "initial-left", "initial-right",
              "event-bronchitis", "event-left", "event-right")
    request = ("\n".join(("simumonde-fictional-experiment-v1",
                         "\t".join(("profile", *profile)), "model\tcopd-roundtrip-audit-v1",
                         f"parameter\tat-ms\t{onset}", f"parameter\tcheckpoint-ms\t{cut}",
                         *(f"parameter\t{k}\t{v}" for k, v in zip(fields, initial + event)),
                         *(f"sample-ms\t{t}" for t in timeline), ""))).encode("ascii")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=2) as pool:
        with serve(rust, pulse, root, bio, work, 2, timeout=250) as send:
            status, declared = send("pulse-4.4.0/check", request)
            need(status == 200 and b"native-memory-only\tno-state-export" in declared, "bad check")
            direct = pool.submit(execute, [pulse, "--copd-roundtrip", root, *profile,
                                           "event", onset, *initial, *event, cut, *timeline], work)
            cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0", pulse, root], work, request)
            status, actual = send("pulse-4.4.0/run", request)
            need(status == 200 and actual == cli.result(), "different APIs")
    native = rows(direct.result())
    api = rows(actual)
    need(native[0][-2:] == ["sample-before-exacerbation", cut]
         and native[0][:8] == ["simumonde-native-copd-roundtrip-v1","pulse-4.4.0","4.4.0",
                              "5e29e5b","event",onset,"20",str(len(timeline))]
         and bits(native[0][8:14]) == bits(initial + event), "wrong native identity")
    receipt = [row for row in native if row[0] == "checkpoint"]
    need(len(receipt) == 1 and receipt[0][1] == cut and 0 < int(receipt[0][2]) <= 8*1024*1024,
         "wrong native checkpoint receipt")
    need(api[0] == ["simumonde-api-copd-roundtrip-v1","pulse-4.4.0","5e29e5b",cut,
                    "20",receipt[0][2],"measured-observations-only","clinical-use-unsupported"],
         "wrong API contract")
    exp = timeline[timeline.index(cut):]
    n = len(exp)
    need(n >= 2 and len(api) == 4 + 2*n, "wrong row count")
    source = [[r for r in native if r[0] == "observation" and int(r[1]) >= int(cut)],
              [r for r in native if r[0] == "restored"]]
    need(all(len(arm) == n for arm in source), "missing rows")
    for i, label in enumerate(("continuous","restored")):
        for t, direct_row, api_row in zip(exp, source[i], api[4+i*n:4+(i+1)*n]):
            need(len(direct_row) == 7 and len(api_row) == 8
                 and direct_row[1] == t and api_row[:3] == ["observation",label,t]
                 and bits(direct_row[2:]) == bits(api_row[3:]), "native API mismatch")
    exact_clock = all(bits(a[2:3]) == bits(b[2:3]) for a,b in zip(*source))
    exact_signals = all(bits(a[3:]) == bits(b[3:]) for a,b in zip(*source))
    gaps = [max(abs(float(a[i])-float(b[i])) for a,b in zip(*source)) for i in range(3,7)]
    flag = lambda exact: "bit-exact-observed" if exact else "differs"
    need(api[1] == ["agreement", "clock:"+flag(exact_clock), "signals:"+flag(exact_signals)]
         and api[3][0] == "max-absolute-gap" and bits(api[3][1:]) == bits(gaps),
         "misreported native agreement")
    return {"profile": profile[0], "cut_ms": int(cut), "matched_native_api_rows": 2*n,
            "exact_observed_clock": exact_clock, "exact_observed_signals": exact_signals,
            "max_absolute_gap": gaps, "response_sha256": hashlib.sha256(actual).hexdigest()}


def main():
    pulse, root, bio, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = [
        check(pulse, root, bio, rust, ("female","43","1.68","65"), ("0.1","0.08","0.06"),
              ("0.35","0.22","0.18"),"1000","10000"),
        check(pulse, root, bio, rust, ("male","39","1.76","72"), ("0.12","0.09","0.05"),
              ("0.33","0.19","0.24"),"2000","20000"),
    ]
    need(any(not c["exact_observed_signals"] for c in cases),
         "expected native difference not observed; requalify this witness")
    print(json.dumps({"cases": cases, "matches_native": True, "http_equals_stdio": True,
                      "native_difference_reported": True, "native_state_exported": False,
                      "clinical_validation": False, "scope":"fictional-copd-roundtrip-audit-only"},sort_keys=True))


if __name__ == "__main__":
    main()
