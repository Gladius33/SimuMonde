#!/usr/bin/env python3
"""Exercise one fictional native condition-plus-control program."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess

from verify import close, output, verify_data

PROFILE = ("male","30","1.78","75")
CASE = ("chronic-anemia","0.15")
PLAN = ("0:0","1000:0.15","5000:0","--","200","1000","2000","5000","7000","10000")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pulse_probe",type=Path)
    parser.add_argument("pulse_data_root",type=Path)
    parser.add_argument("rust_probe",type=Path)
    args = parser.parse_args()
    native,data,rust = [str(x.resolve(strict=True)) for x in
                        (args.pulse_probe,args.pulse_data_root,args.rust_probe)]
    pin = verify_data(Path(data))
    with ThreadPoolExecutor(max_workers=3) as pool:
        a = pool.submit(output,[native,"--condition-program",*CASE,data,*PROFILE,"exercise","0","program",*PLAN],data,160)
        b = pool.submit(output,[rust,"condition-program",native,data,*PROFILE,*CASE,"exercise",*PLAN],data,160)
        c = pool.submit(output,[native,data,*PROFILE,"exercise","0","program",*PLAN],data,150)
        direct,wrapped,control = a.result(),b.result(),c.result()
    assert direct[0][:5] == ["pulse-conditioned-program-v1","4.4.0","5e29e5b","7",CASE[0]]
    assert close(float(direct[0][5]),float(CASE[1]))
    assert len(direct)==len(control)==8 and len(wrapped)==7
    if not any(not close(float(x),float(y)) for row,other in zip(direct[1:],control[1:])
               for x,y in zip(row[2:],other[2:])):
        raise AssertionError("condition and unconditioned observations indistinguishable")
    for row,tracking in zip(direct[1:],wrapped):
        assert len(row)==4 and len(tracking)==10
        assert tracking[:5] == ["simumonde-conditioned-program-v1","pulse-4.4.0","4.4.0","5e29e5b",CASE[0]]
        assert close(float(tracking[5]),float(CASE[1]))
        assert all(close(float(i),float(j)) for i,j in zip(row,tracking[6:]))
    invalid = subprocess.run([rust,"condition-program",native,data,*PROFILE,CASE[0],"0.5","exercise",*PLAN],
                             cwd=data,capture_output=True,timeout=4)
    assert invalid.returncode and not invalid.stdout and b"BadConditionParameter" in invalid.stderr
    print(json.dumps({"scope":"simumonde-fictional-conditioned-control-program-v1",
                      "matching_direct_rust_observations":7,"different_native_unconditioned_control":True,
                      "invalid_model_parameter_refused":True,"manifest_sha256":pin,
                      "clinical_validation":False,"treatment_evaluated":False},sort_keys=True))


if __name__ == "__main__":
    main()
