#!/usr/bin/env python3
"""Measure which observed native factors differ after a fictional restore."""
import argparse
from decimal import Decimal
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from native_cardiac_factor_diagnostics import bits, decompose, signal
from study_inputs import MAX_BINARY, SHA_RE, digest, read_regular, require, snapshot_data

CASES = (
    (("female", "43", "1.68", "65"), "0.3", 1000, 10000,
     (0,1000,10000,10100,10200,10300,10400,10500,11000,12000,15000,20000,30000,60000)),
    (("male", "39", "1.76", "72"), "0.25", 2000, 20000,
     (0,2000,20000,20100,20200,20300,20500,21000,22000,25000,30000,40000,60000)),
)
PRESET = "pulse-default-virtual-support-v1"
SCHEMA = "simumonde-native-fibrosis-factor-audit-v1"


def factor_audit(raw, profile, initial, onset, cut, grid):
    require(0 < len(raw) <= 32768 and raw.isascii() and raw.endswith(b"\n"), "invalid native diagnostic encoding")
    lines = iter(raw.decode("ascii")[:-1].split("\n"))
    header = next(lines,"").split("\t")
    require(len(header) == 11 and header[:4] == [SCHEMA,"pulse-4.4.0","4.4.0","5e29e5b"]
            and bits(header[4]) == bits(initial)
            and header[5:] == [PRESET,str(onset),"20",str(len(grid)),"sample-before-support",str(cut)],
            "wrong native factor audit protocol")
    epoch = None
    changed = {}
    count = 0
    hits = 0
    max_diff = Decimal(0)
    max_residual = Decimal(0)
    rate_only = 0
    stroke_present = 0
    for at in grid:
        orig = next(lines,"").split("\t")
        require(len(orig)==11 and orig[:2]==["observation",str(at)], "unexpected uninterrupted sample")
        base = signal(orig[2])
        if epoch is None:
            epoch = base
        require(abs((base-epoch)-Decimal(at)/1000) <= Decimal("0.00000001"), "original audit clock mismatch")
        if at == onset:
            require(next(lines,None)==f"support\t{onset}\t{PRESET}", "wrong sampled virtual preset")
        if at == cut:
            mark=next(lines,"").split("\t")
            require(len(mark)==3 and mark[:2]==["checkpoint",str(cut)]
                    and mark[2].isdigit() and 0<int(mark[2])<=8*1024*1024, "invalid state size receipt")
        if at < cut:
            continue
        resumed = next(lines,"").split("\t")
        require(len(resumed)==11 and resumed[:2]==["restored",str(at)], "unexpected restored sample")
        require(abs((signal(resumed[2])-epoch)-Decimal(at)/1000) <= Decimal("0.00000001"),
                "restored audit clock mismatch")
        result = decompose([orig[i] for i in (7,9,10)],[resumed[i] for i in (7,9,10)])
        count += 1
        for key in result["changed"]:
            changed.setdefault(key,at)
        if "cardiac-output" in result["changed"]:
            hits += 1
            if result["changed"] == ["cardiac-output","heart-rate"]:
                rate_only += 1
            if "stroke-volume" in result["changed"]:
                stroke_present += 1
        max_residual = max(max_residual,abs(Decimal(result["unexplained_residual_l_min"])))
        max_diff = max(max_diff,abs(Decimal(result["observed_flow_delta_l_min"])))
    require(next(lines,None)==f"complete\t{grid[-1]}\tsample-before-support\toxygen-action-accepted"
            and next(lines,None) is None, "invalid native factor audit footer")
    return {"profile":profile[0], "tested_pairs":count, "first_checked_differences_by_factor_ms":changed,
            "flow_differences": hits, "rate_only_change_on_flow_difference": rate_only,
            "stroke_change_on_flow_difference": stroke_present, "max_observed_flow_delta_l_min":str(max_diff),
            "max_arithmetic_residual_l_min":str(max_residual),"native_sha256":hashlib.sha256(raw).hexdigest()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("probe",type=Path)
    parser.add_argument("data",type=Path)
    parser.add_argument("--probe-sha256",required=True)
    parser.add_argument("--manifest-sha256",required=True)
    args=parser.parse_args()
    try:
        require(SHA_RE.fullmatch(args.probe_sha256) and SHA_RE.fullmatch(args.manifest_sha256),
                "trusted probe and technical manifest digests expected")
        program = read_regular(args.probe,MAX_BINARY)
        require(digest(program)==args.probe_sha256,"wrong trusted local probe")
        cases = []
        with TemporaryDirectory(prefix="simumonde-cardiac-factor-") as work:
            root=Path(work)
            probe=root/"probe"
            with probe.open("xb") as file:
                file.write(program)
            probe.chmod(0o500)
            for i,(profile,initial,onset,cut,grid) in enumerate(CASES):
                case=root/f"case-{i}"
                case.mkdir(mode=0o700)
                data=case/"data"
                manifest,_=snapshot_data(args.data,data)
                require(manifest==args.manifest_sha256,"unexpected technical manifest")
                native=subprocess.run([str(probe),"--fibrosis-support-factor-audit",str(data),*profile,initial,PRESET,
                                        str(onset),str(cut),*(str(t) for t in grid)], cwd=case,
                                       env={"LC_ALL":"C","PATH":os.defpath,"HOME":str(case),"TMPDIR":str(case)},
                                       capture_output=True,timeout=140)
                require(native.returncode==0 and not native.stderr,"native factor audit failed")
                cases.append(factor_audit(native.stdout,profile,initial,onset,cut,grid))
    except (OSError,ValueError,TypeError,subprocess.SubprocessError) as error:
        parser.exit(2,f"factor audit refused: {error}\n")
    print(json.dumps({"scope":"fictional-native-cardiac-output-factor-accounting","cases":cases,
                      "probe_sha256": args.probe_sha256,"technical_manifest_sha256":args.manifest_sha256,
                      "exact_restore_claimed":False,"model_cause_inferred":False,"clinical_validation":False},sort_keys=True))


if __name__ == "__main__":
    main()
