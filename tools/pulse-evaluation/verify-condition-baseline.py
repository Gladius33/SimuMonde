#!/usr/bin/env python3
"""Verify one declared fictional initial condition against Pulse itself."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess

from verify import close, output, verify_data

PROFILE = ("female", "39", "1.66", "63")
CASES = (("none","0"),("chronic-anemia","0.15"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pulse_probe", type=Path)
    parser.add_argument("pulse_data_root", type=Path)
    parser.add_argument("rust_probe", type=Path)
    args = parser.parse_args()
    native, data, rust = [str(x.resolve(strict=True)) for x in
                          (args.pulse_probe,args.pulse_data_root,args.rust_probe)]
    pin = verify_data(Path(data))
    with ThreadPoolExecutor(max_workers=4) as pool:
        native_runs = [pool.submit(output,[native,"--condition-baseline",data,*PROFILE,"none","0","10",*case],data,150) for case in CASES]
        rust_runs = [pool.submit(output,[rust,"condition-baseline",native,data,*PROFILE,*case,"10000"],data,150) for case in CASES]
        traced = []
        for direct, wrapped, (name, factor) in zip(native_runs,rust_runs,CASES):
            before, after = direct.result(), wrapped.result()
            assert len(before) == len(after) == 1
            r, c = before[0], after[0]
            assert len(r) == len(c) == 12
            assert r[:5] == ["simumonde-native-condition-baseline-v1","pulse-4.4.0","4.4.0","5e29e5b",name]
            assert c[:5] == ["simumonde-synthetic-condition-baseline-v1",*r[1:5]]
            assert close(float(r[5]),float(factor))
            assert all(close(float(i),float(j)) for i,j in zip(c[5:],r[5:]))
            assert close(float(r[9])-float(r[6]),10.0)
            traced.append((float(r[7]),float(r[10])))
    assert all(fictional < control for control,fictional in zip(traced[0],traced[1]))
    rejected = subprocess.run([rust,"condition-baseline",native,data,*PROFILE,"unavailable-condition","0.15","10000"],
                              cwd=data,capture_output=True,timeout=4)
    assert rejected.returncode and not rejected.stdout and b"UnsupportedInitialCondition" in rejected.stderr
    print(json.dumps({"scope":"simumonde-fictional-native-starting-condition-v1",
                      "matched_native_rust_branches":2,"controlled_initial_condition_changed_native_observations":True,
                      "undeclared_condition_refused":True,"manifest_sha256":pin,
                      "disease_progression_modeled":False,"treatment_evaluated":False,"clinical_validation":False},sort_keys=True))


if __name__ == "__main__":
    main()
