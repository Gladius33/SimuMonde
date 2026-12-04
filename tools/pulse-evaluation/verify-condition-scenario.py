#!/usr/bin/env python3
"""Verify the caller's fictional condition file against independent Pulse executions."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from verify import close, output, verify_data

PROFILE = ("female", "39", "1.66", "63")
CASE = ("chronic-anemia", "0.15")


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
        file = Path(work)/"starting-condition.tsv"
        payload = ("simumonde-synthetic-condition-scenario-v1\n" + "\t".join(("profile",*PROFILE)) +
                   "\n" + "\t".join(("condition",*CASE)) + "\nbaseline\t10000\n").encode("ascii")
        file.write_bytes(payload)
        proof = output([rust,"validate-condition-scenario",str(file),"pulse-4.4.0"],work,4)
        assert proof == [["simumonde-condition-scenario-check-v1","pulse-4.4.0","contract-only","native-installation-unchecked","not-executed"]]
        refused = subprocess.run([rust,"validate-condition-scenario",str(file),"unavailable-provider"],cwd=work,capture_output=True,timeout=4)
        assert refused.returncode and not refused.stdout and b"unavailable provider capability contract" in refused.stderr
        with ThreadPoolExecutor(max_workers=4) as pool:
            configured = pool.submit(output,[rust,"run-condition-scenario",native,data,str(file)],work,150)
            pair = pool.submit(output,[rust,"compare-condition-scenario",native,data,str(file)],work,270)
            native_ref = pool.submit(output,[native,"--condition-baseline",data,*PROFILE,"none","0","10","none","0"],data,150)
            native_cfg = pool.submit(output,[native,"--condition-baseline",data,*PROFILE,"none","0","10",*CASE],data,150)
            existing,results,ref,cfg = configured.result(),pair.result(),native_ref.result(),native_cfg.result()
        assert len(results) == 2 and len(ref) == len(cfg) == 1
        assert results[0][0] == "reference" and results[1][0] == "configured"
        assert results[1][1:] == existing[0]
        for got,direct in zip(results,[ref[0],cfg[0]]):
            assert got[2:6]==direct[1:5] and all(close(float(i),float(j)) for i,j in zip(got[6:],direct[5:]))
        assert file.read_bytes()==payload
    print(json.dumps({"scope":"simumonde-fictional-condition-document-v1",
                      "independent_baseline_rows":2,"direct_native_matches":True,"input_unchanged":True,
                      "unregistered_provider_refused_before_execution":True,"manifest_sha256":pin,
                      "treatment_evaluated":False,"clinical_validation":False},sort_keys=True))


if __name__ == "__main__":
    main()
