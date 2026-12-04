#!/usr/bin/env python3
"""Check bounded re-execution for a fictional conditioned program file."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from verify import output, verify_data

CONTENTS = (
    "simumonde-synthetic-conditioned-program-v1\n"
    "profile\tmale\t30\t1.78\t75\n"
    "condition\tchronic-anemia\t0.15\n"
    "control\texercise\n"
    "event\t0\t0\n"
    "event\t1000\t0.15\n"
    "event\t5000\t0\n"
    "sample\t200\n"
    "sample\t1000\n"
    "sample\t5000\n"
    "sample\t10000\n"
)


def run(args,cwd,timeout):
    return subprocess.run(args,cwd=cwd,capture_output=True,timeout=timeout)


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
        scenario=Path(work)/"scenario.tsv"
        scenario.write_text(CONTENTS,encoding="ascii")
        witness=Path(work)/"trace.witness"
        with ThreadPoolExecutor(max_workers=2) as pool:
            capture=pool.submit(run,[rust,"capture-conditioned-witness",native,data,str(scenario),"4"],work,160)
            complete=pool.submit(output,[rust,"run-conditioned-scenario",native,data,str(scenario)],work,160)
            packet,whole=capture.result(),complete.result()
        assert packet.returncode==0,packet.stderr.decode(errors="replace")[-512:]
        witness.write_bytes(packet.stdout)
        rows=packet.stdout.decode("ascii").splitlines()
        assert rows[0].startswith("simumonde-conditioned-program-witness-v1\tchronic-anemia\t")
        assert len(rows)==7 and len(whole)==5
        altered=Path(work)/"changed-condition.tsv"
        altered.write_text(CONTENTS.replace("chronic-anemia\t0.15","chronic-anemia\t0.16"),encoding="ascii")
        wrong=run([rust,"recompute-conditioned-scenario",native,data,str(altered),str(witness)],work,4)
        assert wrong.returncode and not wrong.stdout and b"WrongRecipe" in wrong.stderr
        corrupt=Path(work)/"altered.witness"
        last=rows[-1].split("\t")
        assert last[0]=="sample"
        last[2]=f"{int(last[2],16)+1:016x}"
        corrupt.write_text("\n".join([*rows[:-1],"\t".join(last)])+"\n",encoding="ascii")
        with ThreadPoolExecutor(max_workers=2) as pool:
            valid=pool.submit(output,[rust,"recompute-conditioned-scenario",native,data,str(scenario),str(witness)],work,160)
            modified=pool.submit(run,[rust,"recompute-conditioned-scenario",native,data,str(scenario),str(corrupt)],work,160)
            suffix,rejected=valid.result(),modified.result()
        assert rejected.returncode and not rejected.stdout and b"DivergentPrefix" in rejected.stderr
        assert suffix==[["simumonde-conditioned-program-suffix-v1",r[1],r[4],*r[6:]] for r in whole[4:]]
        assert scenario.read_bytes()==CONTENTS.encode("ascii") and witness.read_bytes()==packet.stdout
    print(json.dumps({"scope":"simumonde-conditioned-observable-reexecution-v1",
                      "clock_boundary_ms":5000,"exact_observed_prefix_records":4,
                      "matching_suffix_records":len(suffix),"altered_model_input_refused":True,
                      "one_bit_observation_change_refused":True,"native_snapshot_restored":False,
                      "manifest_sha256":pin,"clinical_validation":False},sort_keys=True))


if __name__ == "__main__":
    main()
