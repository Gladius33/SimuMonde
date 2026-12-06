#!/usr/bin/env python3
"""Measure sampled quiet Pulse replay; never export the native snapshot."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import math
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory

from study_inputs import MAX_BINARY, SHA_RE, collect_worker, digest, read_regular, require, snapshot_data

SIGNALS = ("native-clock-s", "respiratory-rate-per-min", "tidal-volume-ml",
           "native-derived-ventilation-l-per-min", "heart-rate-per-min", "cardiac-output-l-per-min",
           "stroke-volume-ml", "patient-baseline-heart-rate-per-min", "baroreceptor-heart-rate-scale",
           "chemoreceptor-heart-rate-scale", "mean-arterial-oxygen-mmHg", "mean-arterial-oxygen-delta-mmHg")
CASE_SET = (
    (("female", "21", "1.65", "66"), (0, 10000, 10020, 10040, 10200, 11000, 30000, 60000, 60020, 60040, 90000, 120000)),
    (("male", "23", "1.75", "79"), (0, 10000, 10020, 10040, 10200, 11000, 20000, 30000, 60000, 60020, 60040, 90000, 120000)),
)
FORMATS = ("json", "binary")
CUTS = (10000, 60000)
PROVIDER = ("pulse-4.4.0", "4.4.0", "5e29e5b")

def bits(v):
    return struct.pack("!d", float(v))

def row_values(fields, nfields, *, signed_last=False):
    require(len(fields) == nfields, "wrong sample field count")
    result = tuple(float(v) for v in fields)
    require(all(math.isfinite(v) for v in result)
            and all(v >= 0. for v in (result[:-1] if signed_last else result)),
            "nonfinite or unexpected negative native value")
    return result

def clock_matches(row, epoch, at):
    return abs((row[0]-epoch)-at/1000) <= 1e-8

def parse_grid(blob, grid):
    require(blob.endswith(b"\n"), "quiet grid is incomplete")
    text = blob.decode("ascii").splitlines()
    require(text[0].split("\t") ==
            ["simumonde-native-quiet-respiratory-grid-v1", *PROVIDER, "posture-unspecified",
             "native-derived-ventilation", str(len(grid))], "wrong plain driver")
    require(text[-1] == f"complete\t{grid[-1]}" and len(text) == len(grid) + 2, "wrong plain grid")
    rows = {}
    for at,line in zip(grid,text[1:-1],strict=True):
        label,t,*fields=line.split("\t")
        require(label=="observation" and t==str(at), "unexpected plain sample")
        rows[at]=row_values(fields,4)
        require(clock_matches(rows[at],rows[0][0],at), "wrong plain clock")
    return rows

def parse_snapshotless(blob,grid,plain):
    require(blob.endswith(b"\n"), "snapshot-free trace is incomplete")
    text=blob.decode("ascii").splitlines()
    require(len(text)==len(grid)+2 and text[0].split("\t")==["simumonde-native-quiet-replay-audit-v1",*PROVIDER,
        "none","0","same-process-fresh-engine","posture-unspecified","clinical-use-unsupported"]
        and text[-1]==f"complete\t{grid[-1]}", "wrong snapshot-free timeline")
    rows={}
    for at,line in zip(grid,text[1:-1],strict=True):
        fields=line.split("\t")
        require(fields[:2]==["observation",str(at)],"wrong snapshot-free sample")
        rows[at]=row_values(fields[2:],len(SIGNALS),signed_last=True)
        require(clock_matches(rows[at],rows[0][0],at)
                and list(map(bits,rows[at][:4]))==list(map(bits,plain[at])),
                "snapshot-free run differs from normal quiet samples")
    return rows

def compare(blob, grid, cut, encoding, plain):
    require(blob.endswith(b"\n"), "audit is incomplete")
    rows=blob.decode("ascii").splitlines()
    require(rows[0].split("\t")==["simumonde-native-quiet-replay-audit-v1",*PROVIDER,
                                 encoding,str(cut),"same-process-fresh-engine",
                                 "posture-unspecified","clinical-use-unsupported"],"wrong replay scope")
    require(rows[-1] == f"complete\t{grid[-1]}", "wrong replay horizon")
    timeline=iter(rows[1:-1]); pairs=[]; baseline={}; checkpoint=0
    for at in grid:
        fields=next(timeline,"").split("\t")
        require(fields[:2]==["observation",str(at)],"missing original replay sample")
        row=row_values(fields[2:],len(SIGNALS),signed_last=True)
        baseline[at]=row
        require(clock_matches(row,baseline[0][0],at),"wrong original clock")
        require(list(map(bits,row))==list(map(bits,plain[at])),"audit changed the uninterrupted trajectory")
        if at==cut:
            record=next(timeline,"").split("\t")
            require(len(record)==3 and record[:2]==["checkpoint",str(cut)] and record[2].isdigit()
                    and len(record[2])<=8 and 0<int(record[2])<=8*1024*1024,"missing bounded checkpoint")
            checkpoint=int(record[2])
        if at>=cut:
            restored=next(timeline,"").split("\t")
            require(restored[:2]==["restored",str(at)],"missing restored sample after checkpoint")
            copy=row_values(restored[2:],len(SIGNALS),signed_last=True)
            require(clock_matches(copy,baseline[0][0],at),"wrong restored clock")
            pairs.append((at,row,copy))
    require(checkpoint>0 and next(timeline,None) is None,"extra or missing replay data")
    by_signal={}
    for i,name in enumerate(SIGNALS):
        diffs=[(at,l[i],r[i]) for at,l,r in pairs if bits(l[i])!=bits(r[i])]
        by_signal[name]={"mismatching_samples":len(diffs),"first_offset_ms":diffs[0][0] if diffs else None,
                         "maximum_absolute_delta":max((abs(x-y) for _,x,y in diffs),default=0.)}
    return {"format":encoding,"cut_ms":cut,"snapshot_bytes_not_exported":checkpoint,
            "restored_sample_count":len(pairs),"preserved_plain_baseline":True,
            "all_reported_values_exact":not any(x["mismatching_samples"] for x in by_signal.values()),
            "signals":by_signal,"trace_sha256":digest(blob)}

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe",required=True,type=Path)
    parser.add_argument("--probe-sha256",required=True)
    parser.add_argument("--data",required=True,type=Path)
    parser.add_argument("--manifest-sha256",required=True)
    parser.add_argument("--require-sampled-exact",action="store_true")
    args=parser.parse_args()
    require(SHA_RE.fullmatch(args.probe_sha256) and SHA_RE.fullmatch(args.manifest_sha256),
            "explicit trusted digests are both required")
    with TemporaryDirectory(prefix="simumonde-quiet-replay-") as directory:
        root=Path(directory)
        probe=root/"probe"
        body=read_regular(args.probe,MAX_BINARY)
        require(digest(body)==args.probe_sha256,"wrong native executable digest")
        with probe.open("xb") as file:
            file.write(body)
        probe.chmod(0o500)
        assets=root/"assets"
        actual,_=snapshot_data(args.data,assets)
        require(actual==args.manifest_sha256,"wrong native asset digest")
        env={"PATH":"/no-tool-path","LC_ALL":"C","HOME":str(root),"TMPDIR":str(root)}
        def run(*tail):
            return collect_worker((probe,*tail),cwd=root,input=b"\n",env=env,timeout=140,output_limit=16384)
        cases=[]
        for profile,grid in CASE_SET:
            g=tuple(map(str,grid))
            ordinary=parse_grid(run("--respiratory-quiet-grid",assets,*profile,"unspecified",*g),grid)
            uninterrupted=run("--respiratory-quiet-replay-audit",assets,*profile,"none","0",*g)
            plain=parse_snapshotless(uninterrupted,grid,ordinary)
            with ThreadPoolExecutor(max_workers=4) as pool:
                tasks=[(cut,enc,pool.submit(run,"--respiratory-quiet-replay-audit",assets,*profile,enc,str(cut),*g))
                       for cut in CUTS for enc in FORMATS]
            observed=[compare(job.result(),grid,cut,enc,plain) for cut,enc,job in tasks]
            cases.append({"profile":profile[0],"snapshotless_trace_sha256":digest(uninterrupted),
                          "observations":observed})
    exact=all(a["all_reported_values_exact"] for c in cases for a in c["observations"])
    print(json.dumps({"schema":"simumonde-quiet-replay-diagnostic-v1","native_binary_sha256":args.probe_sha256,
                      "manifest_sha256":actual,"comparison":"exact-f64-bits","cases":cases,
                      "all_sampled_values_exact":exact,"scope":"fictional-same-process-fresh-engine",
                      "snapshot_bytes_exported":False,"general_replay_equivalence_claimed":False,
                      "clinical_validation":False},sort_keys=True,allow_nan=False))
    if args.require_sampled_exact and not exact:
        raise SystemExit(3)

if __name__=="__main__":
    try:
        main()
    except (OSError,ValueError,TypeError) as error:
        # The source and native state are private; emit no serialized data.
        print(f"quiet replay audit refused: {error}",file=sys.stderr)
        raise SystemExit(2)
