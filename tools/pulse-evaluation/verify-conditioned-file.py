#!/usr/bin/env python3
"""Verify one declared fictional condition-and-control document end to end."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from verify import output, verify_data

PROFILE = ("male","30","1.78","75")
CASE = ("chronic-anemia","0.15")
EVENTS = (("0","0"),("1000","0.15"),("5000","0"))
SAMPLES = ("200","1000","5000","10000")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pulse_probe",type=Path)
    parser.add_argument("pulse_data_root",type=Path)
    parser.add_argument("rust_probe",type=Path)
    args = parser.parse_args()
    native,data,rust = [str(x.resolve(strict=True)) for x in
                        (args.pulse_probe,args.pulse_data_root,args.rust_probe)]
    pin = verify_data(Path(data))
    with TemporaryDirectory() as work:
        file = Path(work)/"fictional-program.tsv"
        rows = [("simumonde-synthetic-conditioned-program-v1",), ("profile",*PROFILE), ("condition",*CASE),
                ("control","exercise"), *(("event",k,v) for k,v in EVENTS), *(("sample",x) for x in SAMPLES)]
        payload = ("\n".join("\t".join(row) for row in rows) + "\n").encode("ascii")
        file.write_bytes(payload)
        checked = output([rust,"validate-conditioned-scenario",str(file),"pulse-4.4.0"],work,4)
        assert checked == [
            ["simumonde-conditioned-scenario-check-v1","pulse-4.4.0","contract-only","native-installation-unchecked","not-executed"],
            ["plan","chronic-anemia","exercise","3","4","10000"],
        ]
        unavailable = subprocess.run([rust,"validate-conditioned-scenario",str(file),"biogears-8.2.0"],
                                      cwd=work,capture_output=True,timeout=4)
        assert unavailable.returncode and not unavailable.stdout and b"UnsupportedConditionedProgram" in unavailable.stderr
        with ThreadPoolExecutor(max_workers=2) as pool:
            present = pool.submit(output,[rust,"run-conditioned-scenario",native,data,str(file)],work,150)
            explicit = pool.submit(output,[rust,"condition-program",native,data,*PROFILE,*CASE,"exercise",
                                           *(f"{t}:{v}" for t,v in EVENTS),"--",*SAMPLES],work,150)
            received, expected = present.result(),explicit.result()
        assert len(received)==5 and received==expected
        assert file.read_bytes()==payload
        altered=Path(work)/"foreign-field.tsv"
        altered.write_bytes(payload+b"native-path\t/ignore\n")
        abnormal=subprocess.run([rust,"run-conditioned-scenario","not-executable",data,str(altered)],
                                cwd=work,capture_output=True,timeout=4)
        assert abnormal.returncode and not abnormal.stdout and b"BadSchema" in abnormal.stderr
    print(json.dumps({"scope":"simumonde-file-conditioned-timeline-v1","matching_file_and_argument_samples":5,
                      "declarative_plan_reproduced":True,"unsupported_composition_refused_without_execution":True,
                      "file_not_modified":True,"manifest_sha256":pin,
                      "treatment_evaluated":False,"clinical_validation":False},sort_keys=True))


if __name__ == "__main__":
    main()
