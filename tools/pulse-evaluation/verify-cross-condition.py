#!/usr/bin/env python3
"""Verify separate native baselines for a shared fictional initial scenario."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
from tempfile import TemporaryDirectory

from verify import close, output, verify_data

PROFILE = ("male","30","1.78","75")
CASE = ("chronic-anemia","0.15")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pulse_probe",type=Path)
    parser.add_argument("pulse_data_root",type=Path)
    parser.add_argument("biogears_probe",type=Path)
    parser.add_argument("rust_probe",type=Path)
    args = parser.parse_args()
    pulse,data,bio,rust = [str(x.resolve(strict=True)) for x in
                          (args.pulse_probe,args.pulse_data_root,args.biogears_probe,args.rust_probe)]
    pin = verify_data(Path(data))
    with TemporaryDirectory() as work, TemporaryDirectory() as native_work, TemporaryDirectory() as control_work:
        file = Path(work)/"starting-condition.tsv"
        file.write_text("simumonde-synthetic-condition-scenario-v1\n" + "\t".join(("profile",*PROFILE)) +
                        "\n" + "\t".join(("condition",*CASE)) + "\nbaseline\t10000\n", encoding="ascii")
        with ThreadPoolExecutor(max_workers=4) as pool:
            p = pool.submit(output,[pulse,"--condition-baseline",data,*PROFILE,"none","0","10",*CASE],data,150)
            b = pool.submit(output,[bio,"--condition-baseline",*PROFILE,"none","0","10",*CASE],native_work,150)
            c = pool.submit(output,[bio,"--condition-baseline",*PROFILE,"none","0","10","none","0"],control_work,150)
            r = pool.submit(output,[rust,"compare-condition-providers",pulse,data,bio,work,str(file)],work,290)
            pp,bb,control,rows = p.result(),b.result(),c.result(),r.result()
        assert len(pp) == len(bb) == len(control) == 1 and len(rows) == 2
        for direct,wrapped in zip([pp[0],bb[0]],rows):
            assert direct[0] == "simumonde-native-condition-baseline-v1"
            assert wrapped[0] == "simumonde-synthetic-condition-baseline-v1"
            assert direct[1:5] == wrapped[1:5]
            assert all(close(float(i),float(j)) for i,j in zip(direct[5:],wrapped[5:]))
        assert float(bb[0][7]) < float(control[0][7])
        assert float(bb[0][10]) < float(control[0][10])
        assert list(Path(work).iterdir()) == [file]
    print(json.dumps({"scope":"simumonde-independent-native-starting-condition-v1",
                      "matching_provider_results":2,"separate_native_states":True,
                      "biogears_condition_distinct_from_control":True,"manifest_sha256":pin,
                      "disease_progression_modeled":False,"treatment_evaluated":False,"clinical_validation":False},sort_keys=True))


if __name__ == "__main__":
    main()
