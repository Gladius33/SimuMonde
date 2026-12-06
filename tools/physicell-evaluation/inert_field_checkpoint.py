"""Portable, source-bound checkpoint of an inert mathematical field, never an organism."""
import json
import struct

from fixture_runtime import sha
from inert_field_ledger import canonical, check
from inert_field_ledger_verify import N, STEPS, native_request, require, schedule

SCHEMA="simumonde-inert-field-checkpoint-v1"
RESUME_INPUT=b"simumonde-inert-field-ledger-resume-input-v1"
RESUME_OUTPUT=b"simumonde-inert-field-ledger-resume-native-v1\t1.14.2\tunitless-math-only"
CHECKPOINT_LIMIT=2048


def checkpoint(original,boundary):
    require(type(boundary) is int and 1<=boundary<STEPS-1,"expected an intermediate numerical boundary")
    body=check(original)
    line=body["field_trace"].splitlines()[boundary+1].split("\t")
    require(len(line)==3+N and line[:2]==["sample",str(boundary)],"unexpected checked checkpoint row")
    state=[struct.pack(">d",float(x)).hex() for x in line[3:]]
    return {"schema":SCHEMA,"original_sha256":sha(original),"transfer_sha256":body["transfer_sha256"],
            "field_binary_sha256":body["expected_field_binary_sha256"],"boundary":boundary,
            "state_binary64_hex":state,"rounded_stock":int(line[2]),"scope":"unitless-cell-free-mathematics-only"}


def read_checkpoint(original,saved):
    require(type(saved) is bytes and 0<len(saved)<=CHECKPOINT_LIMIT and saved.isascii(),"invalid numerical checkpoint")
    parsed=json.loads(saved)
    require(type(parsed) is dict and parsed.get("schema")==SCHEMA,"unexpected checkpoint scope")
    wanted=checkpoint(original,parsed.get("boundary"))
    require(canonical(wanted)==saved,"checkpoint does not match the verified source boundary")
    return wanted


def resume_input(original,saved):
    state=read_checkpoint(original,saved)
    body=check(original)
    stocks=schedule(body["request"].encode("ascii"),body["source_rows"])
    base=native_request(stocks).split(b"\n",1)[1]
    boundary=f"boundary\t{state['boundary']}\n".encode("ascii")
    points=b"".join(f"state\t{i}\t{value}\n".encode("ascii")
                    for i,value in enumerate(state["state_binary64_hex"]))
    return RESUME_INPUT+b"\n"+base+boundary+points


def exact_suffix(original,saved,output):
    state=read_checkpoint(original,saved)
    body=check(original)
    at=state["boundary"]
    require(type(output) is bytes and 0<len(output)<=4096 and output.isascii() and output.endswith(b"\n"),
            "invalid restored numerical field")
    rows=output[:-1].split(b"\n")
    expected=body["field_trace"].encode("ascii").splitlines()[at+1:-1]
    complete=f"complete\t{STEPS-at}\t{N}\tend-credit-after-field-step-no-feedback".encode("ascii")
    require(rows[:2]==[RESUME_OUTPUT,f"boundary\t{at}".encode("ascii")] and rows[-1]==complete
            and rows[2:-1]==expected,"restored native suffix differs from the original verified field")
    return {"boundary":at,"matched_rows":len(expected),"matched_field_values":len(expected)*N,
            "resumed_sha256":sha(output),"exact_suffix":True,"clinical_validation":False,
            "source_solver_restored":False,"authentic_native_origin_established":False}
