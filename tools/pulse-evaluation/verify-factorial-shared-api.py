#!/usr/bin/env python3
"""Compare the same native factorial on local stdin and authenticated loopback."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory

from study_inputs import digest, require, snapshot_data

reference = runpy.run_path(str(Path(__file__).with_name("verify-fictional-factorial.py")))
serve = runpy.run_path(str(Path(__file__).with_name("verify-cardio-renal-standard-api.py")))["serve"]
MANIFEST, SHUNT_CASES, stage, run, controls = (reference[k] for k in
    ("MANIFEST", "SHUNT_CASES", "stage", "run", "controls"))


def check(case, transport, api, probe, data, root, expected):
    request = controls(case, shunt=True)[0]
    key = "female" if b"profile\tfemale\t" in request else "male"
    if transport == "http":
        with serve(api, probe, data, root) as send:
            status, declared = send("check", request)
            require(status == 200 and b"fictional-shunt-factorial\tcontract-only\tnot-executed" in declared
                    and b"comparison-arm\tshunt-only" in declared, "wrong local declaration")
            status, ready = send("study-check", request)
            require(status == 200 and
                    ready.endswith(b"\tfictional-native-timeline\tnative-contract-verified\tno-model-executed\n"),
                    "missing installed capability")
            status, error = send("run", request.replace(b"fixed-virtual-support\t-", b"fixed-virtual-support\t1"))
            require(status == 400 and b"observed\t" not in error, "bad control was not refused atomically")
            status, observed = send("run", request)
            require(status == 200, "native loopback calculation failed")
    else:
        observed = run([api, "request-stdin", "run", "pulse-4.4.0", probe, data], root, request)
    require(observed.startswith(b"simumonde-shunt-factorial-result-v1\t") and
            digest(observed) == expected[key], "shared API differs from native-comparison evidence")
    return {"case":key,"transport":transport,"result_sha256":digest(observed),
            "matched_independent_native_evidence":True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("api", "probe", "data"):
        parser.add_argument("--"+name, type=Path, required=True)
    for name in ("api-sha256", "probe-sha256", "female-result-sha256", "male-result-sha256"):
        parser.add_argument("--"+name, required=True)
    args = parser.parse_args()
    expected = {"female":args.female_result_sha256,"male":args.male_result_sha256}
    with TemporaryDirectory(prefix="simumonde-factorial-shared-") as directory:
        root = Path(directory)
        api = stage(args.api, root/"api", args.api_sha256)
        probe = stage(args.probe, root/"native", args.probe_sha256)
        data = root/"assets"
        actual, _ = snapshot_data(args.data, data)
        require(actual == MANIFEST, "native data identity differs")
        with ThreadPoolExecutor(max_workers=2) as pool:
            cases = [pool.submit(check, case, transport, api, probe, data, root, expected)
                     for case,transport in zip(SHUNT_CASES,("http","stdio"),strict=True)]
            result = [job.result() for job in cases]
    print(json.dumps({"scope":"local-fictional-factorial-provider-boundary","cases":result,
                      "provider":"pulse-4.4.0","probe_sha256":args.probe_sha256,
                      "api_sha256":args.api_sha256,"clinical_validation":False,
                      "therapy_inferred":False},sort_keys=True))


if __name__ == "__main__":
    main()
