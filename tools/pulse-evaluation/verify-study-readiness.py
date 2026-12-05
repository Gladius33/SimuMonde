#!/usr/bin/env python3
"""Verify installed driver discovery on real matching and older native probes."""
import hashlib
import json
from pathlib import Path
import runpy
from shlex import quote
import sys
from tempfile import TemporaryDirectory

helpers=runpy.run_path(str(Path(__file__).with_name("verify-fluid-course.py")))
serve,execute,need=(helpers[k] for k in ("serve","execute","need"))
ASTHMA=(b"simumonde-synthetic-asthma-grid-v1\nprofile\tfemale\t43\t1.68\t65\n"
        b"asthma-window\t1000\t20000\t0.3\nsample\t0\nsample\t1000\nsample\t20000\nsample\t60000\n")
AMBIENT=(b"simumonde-synthetic-ambient-course-v1\nprofile\tmale\t39\t1.76\t72\n"
         b"ambient-window\t1000\t30000\t3\nsample\t0\nsample\t1000\nsample\t30000\nsample\t60000\n")
COPD=(b"simumonde-synthetic-copd-support-v1\nprofile\tfemale\t43\t1.68\t65\n"
      b"initial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\n"
      b"support\t2000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t60000\n")


def check(rust, provider, run, root, work, payload):
    return execute([rust,"study-check-stdin",provider,run,root],work,payload)


def trace_only(executable, path, journal):
    # Probes are real. Instrument their arguments to prove this verification
    # never initializes a scenario, even when the second provider is older.
    path.write_text("#!/bin/sh\n"
                    f'printf "%s\\n" "$1" >> {quote(str(journal))}\n'
                    f'exec {quote(executable)} "$@"\n',encoding="ascii")
    path.chmod(0o700)
    return str(path)


def main():
    pulse, root, bio, old_pulse, old_bio, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    with TemporaryDirectory() as work:
        d=Path(work)
        journal=d/"operations"
        good_pulse=trace_only(pulse,d/"pulse",journal)
        good_bio=trace_only(bio,d/"bio",journal)
        prior_pulse=trace_only(old_pulse,d/"old-pulse",journal)
        prior_bio=trace_only(old_bio,d/"old-bio",journal)
        verified_cases=[
            ("pulse-4.4.0",good_pulse,root,ASTHMA,b"\tasthma-grid\tasthma-grid\tnative-contract-verified\t"),
            ("biogears-8.2.0",good_bio,work,ASTHMA,b"\tasthma-grid\tasthma-grid\tnative-contract-verified\t"),
            ("pulse-4.4.0",good_pulse,root,AMBIENT,b"\tambient-course\tambient-course\tnative-contract-verified\t"),
            ("pulse-4.4.0",good_pulse,root,COPD,b"\tcopd-support-comparison\tcopd-support-comparison\tnative-contract-verified\t"),
        ]
        receipts=[]
        with serve(rust,good_pulse,root,good_bio,work,len(verified_cases),timeout=30) as send:
            for provider,runner,home,request,needle in verified_cases:
                cli=check(rust,provider,runner,home,work,request)
                status,body=send(provider+"/study-check",request)
                need(status==200 and cli==body and needle in body and body.endswith(b"no-model-executed\n"),
                     "bad installed driver receipt")
                receipts.append(body)
        with serve(rust,prior_pulse,root,good_bio,work,2,timeout=30) as send:
            status,out=send("pulse-4.4.0/study-check",ASTHMA)
            need(status==200 and b"\tnative-driver-unavailable\tno-model-executed\n" in out,
                 "same-version older Pulse was mistaken for a ready driver")
            receipts.append(out)
            status,out=send("independent/run",ASTHMA)
            need(status==503 and out==b"simumonde-request-error-v1\tnative-driver-unavailable\n",
                 "older first engine did not block the paired run")
        with serve(rust,good_pulse,root,prior_bio,work,2,timeout=30) as send:
            status,out=send("biogears-8.2.0/study-check",ASTHMA)
            need(status==200 and b"\tnative-unavailable\tno-model-executed\n" in out,
                 "older second engine was mistaken for a ready driver")
            receipts.append(out)
            status,out=send("independent/run",ASTHMA)
            need(status==502 and out==b"simumonde-request-error-v1\tnative-failure\n",
                 "older second engine did not block the already-verified first engine")
        observed=journal.read_text(encoding="ascii").splitlines()
        need(set(observed)=={"--probe-info","--study-contract","--inhaled-training-contract"},"unintended native simulation")
        print(json.dumps({"configured_receipts":len(verified_cases),"legacy_receipts":2,
                          "loopback_matches_stdio":True,"paired_blocks_before_simulation":2,
                          "only_inventory_commands_observed":True,"clinical_validation":False,
                          "receipt_sha256":hashlib.sha256(b"".join(receipts)).hexdigest()},sort_keys=True))


if __name__=="__main__":
    main()
