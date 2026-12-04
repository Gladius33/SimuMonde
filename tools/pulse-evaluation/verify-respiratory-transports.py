#!/usr/bin/env python3
"""Verify the same fictional baseline and refusal rules across local transports."""
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

probe, data, bio, rust = [str(Path(p).resolve(strict=True)) for p in sys.argv[1:]]
serve = runpy.run_path(str(Path(__file__).with_name("verify-http-readiness.py")))["serve"]
model = b"chronic-obstructive-pulmonary-disease"
doc = (
    b"simumonde-synthetic-respiratory-baseline-v1\nprofile\tfemale\t42\t1.67\t68\nduration-ms\t2000\n"
    b"condition\t" + model + b"\nparameter\tright-emphysema\t0.3\nparameter\tbronchitis\t0.2\nparameter\tleft-emphysema\t0.1\n"
)

def need(ok, failure):
    if not ok:
        raise RuntimeError(failure)

def run(args, work, payload=None):
    item = subprocess.run([rust,*args],input=payload,cwd=work,capture_output=True,check=True,timeout=140)
    need(not item.stderr,"unexpected stderr")
    return item.stdout

def error(status, code):
    return status, b"simumonde-request-error-v1\t" + code + b"\n"

with tempfile.TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=2) as pool:
    scenario = Path(work)/"authored.tsv"
    scenario.write_bytes(doc)
    file_receipt=pool.submit(run,["respiratory-baseline",probe,data,scenario],work)
    stdin_receipt=pool.submit(run,["request-stdin","run","pulse-4.4.0",probe,data],work,doc)
    preflight=run(["request-stdin","check","pulse-4.4.0"],work,doc)
    with serve(rust,probe,data,bio,work,7,timeout=145) as send:
        status, capabilities=send("pulse-4.4.0/respiratory-contract")
        need(status==200 and capabilities.startswith(b"simumonde-api-respiratory-capability-v1\tpulse-4.4.0\tdeclared-only\tnot-executed\n")
             and b"selected\tpulmonary-ventilation\tL/min\n" in capabilities,"wrong capability response")
        need(send("biogears-8.2.0/respiratory-contract")==error(422,b"unsupported-request"),"false declaration on another provider")
        need(send("pulse-4.4.0/check",doc)==(200,preflight),"file-independent preflight differs")
        need(send("biogears-8.2.0/run",doc)==error(422,b"unsupported-request"),"unsupported provider executed")
        need(send("independent/run",doc)==error(422,b"unsupported-request"),"asymmetric comparison executed")
        changed=doc.replace(model,b"unknown-model")
        bad_status,bad_reply=send("pulse-4.4.0/check",changed)
        need(bad_status==400 and bad_reply.startswith(b"simumonde-request-error-v1\t") and b"unknown-model" not in bad_reply,"invalid model not refused")
        status,http=send("pulse-4.4.0/run",doc)
        need(status==200 and http==file_receipt.result()==stdin_receipt.result(),"actual outputs differ across transports")
        need(b"clinical-use-unsupported\nbefore\t" in http and len(http.splitlines())==3,"incomplete native receipt")
print(json.dumps({"scope":"simumonde-respiratory-baseline-local-transport-v1",
    "byte_identical_transports":["file","stdio","authenticated-loopback-http"],"receipt_sha256":sha256(http).hexdigest(),
    "native_observation_rows":2,"named_parameters_and_units_discoverable":True,
    "unknown_and_unsupported_rejected":True,"asymmetric_comparison_refused":True,
    "intervention_tested":False,"clinical_validation":False},sort_keys=True))
