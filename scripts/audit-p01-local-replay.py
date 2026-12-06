#!/usr/bin/env python3
"""Check bounded fictional replay observations without starting a provider."""
import argparse
import importlib.util
import json
import math
from pathlib import Path
import re
import struct
import sys


sys.dont_write_bytecode = True
HERE = Path(__file__).parent
_SPEC = importlib.util.spec_from_file_location("_p01_receipt_contract",
                                                HERE / "compare-local-study-receipts.py")
RECEIPT = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(RECEIPT)
ARMS = ("reference", "event-continuous", "event-restored")
CHANNELS = (
    "clock:s", "heart-rate:per-min", "respiratory-rate:per-min",
    "tidal-volume:mL", "expiratory-resistance:cmH2O.s/L",
)
DIGITS = re.compile(r"0|[1-9][0-9]{0,8}")
DECIMAL = re.compile(r"[0-9]+(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def uint(value, limit):
    require(bool(DIGITS.fullmatch(value)), "invalid bounded integer")
    result = int(value)
    require(result <= limit, "integer outside replay contract")
    return result


def scalar(value):
    require(len(value)<=48 and bool(DECIMAL.fullmatch(value)), "invalid observation number")
    result = float(value)
    require(math.isfinite(result), "nonfinite observation")
    return result


def bits(value):
    return struct.pack(">d", value)


def synopsis(rows):
    by_channel = {}
    for index,name in enumerate(CHANNELS):
        sequence = [(ms, left[index], right[index]) for ms,left,right in rows]
        first = next((ms for ms,a,b in sequence if bits(a)!=bits(b)),None)
        by_channel[name] = {
            "first_observed_difference_ms": first,
            "max_absolute_gap": max(abs(a-b) for _,a,b in sequence),
        }
    return by_channel


def read_trace(raw, expected_sha):
    require(type(expected_sha) is str and bool(RECEIPT.DIGEST.fullmatch(expected_sha)),
            "caller must pin the expected receipt digest")
    require(RECEIPT.sha(raw)==expected_sha, "receipt bytes differ from the expected digest")
    receipt=RECEIPT.checked(raw)
    require(receipt["selected_engine"]=="pulse-4.4.0", "unsupported replay provider")
    head,*body=receipt["rendered_output"].splitlines()
    require(head.split("\t")[2]=="fictional-provider-owned-physiology-only", "wrong provider scope")
    rows=[line.split("\t") for line in body]
    require(14<=len(rows)<=54 and len(rows[0]) in (7,8), "unexpected replay response size")
    model,provider,revision,onset,checkpoint,step,*extra,scope=rows[0]
    legacy=model=="simumonde-api-copd-vertical-proof-v1"
    phased=model=="simumonde-api-copd-phased-vertical-proof-v1"
    require((legacy and not extra or phased and len(extra)==1)
            and (provider,revision,scope)==("pulse-4.4.0","5e29e5b","clinical-use-unsupported"),
            "unexpected replay response identity")
    onset,checkpoint,step=uint(onset,60000),uint(checkpoint,60000),uint(step,100)
    require(onset>0 and checkpoint>0 and onset%100==checkpoint%100==0 and step>0 and 100%step==0
            and (phased or onset<checkpoint),"invalid replay boundaries")
    phase=None
    if phased:
        phase=("before-event" if checkpoint<onset else
               "at-event-before-action" if checkpoint==onset else "after-event")
        require(extra==[phase],"unexpected checkpoint phase")
    require(len(rows[1])==4 and rows[1][0]=="checkpoint"
            and rows[1][2:]==["native-memory-only","no-state-export"]
            and uint(rows[1][1],8*1024*1024)>0, "unexpected checkpoint scope")
    require(len(rows[2])==3 and rows[2][0]=="comparison" and rows[2][2]=="same-provider-separated",
            "expected same-provider separate control")
    contrasts=uint(rows[2][1],16)
    require(len(rows[3])==3 and rows[3][0]=="replay-observed" and
            all(state in ("true","false") for state in rows[3][1:]),"invalid replay claim")
    require(len(rows[4])==5 and rows[4][0]=="max-absolute-gap","missing output gap summary")
    require(rows[5]==["columns",*CHANNELS[1:]],"unexpected observation channels")
    groups={key:{} for key in ARMS}
    last_arm=0
    for row in rows[6:]:
        require(len(row)==8 and row[0]=="observation" and row[1] in groups, "invalid observation row")
        arm=row[1]
        arm_number=ARMS.index(arm)
        require(arm_number>=last_arm,"out-of-order observation arm")
        last_arm=arm_number
        ms=uint(row[2],60000)
        series=groups[arm]
        require(ms%100==0 and len(series)<16 and (not series or ms>next(reversed(series))),
                "duplicate, out-of-order, or excessive observations")
        parsed=tuple(scalar(token) for token in row[3:])
        require(parsed[1]>0,"missing modeled heart-rate observation")
        series[ms]=parsed
    ref,event,replay=groups.values()
    require(3<=len(ref)<=16 and list(ref)==list(event) and next(iter(ref))==0
            and onset in ref and checkpoint in ref and max(onset,checkpoint)<next(reversed(ref)),
            "incomparable control and event grids")
    require(list(replay)==[t for t in event if t>=checkpoint], "incomparable replay suffix grid")
    if phased:
        require(all(abs(row[0]-event[ms][0])<=1e-8 for ms,row in replay.items()),
                "restored observations use a shifted scenario clock")
    for series in (ref,event,replay):
        first=next(iter(series))
        origin=series[first][0]
        require(all(abs(row[0]-origin-(ms-first)/1000)<=1e-8 for ms,row in series.items()),
                "observation does not follow its declared native clock")
    count=0
    for ms,row in ref.items():
        alternate=event[ms]
        same_values=tuple(map(bits,row[1:]))==tuple(map(bits,alternate[1:]))
        require(bits(row[0])==bits(alternate[0]) and (ms>onset or same_values),
                "event and control disagree before the event boundary")
        count+=int(ms>onset and not same_values)
    require(count==contrasts,"incorrect contrast count")
    rows_compared=[(ms,event[ms],sample) for ms,sample in replay.items()]
    metrics=synopsis(rows_compared)
    statuses=[metrics[CHANNELS[0]]["first_observed_difference_ms"] is None,
              all(metrics[name]["first_observed_difference_ms"] is None for name in CHANNELS[1:])]
    require([str(b).lower() for b in statuses]==rows[3][1:],"incorrect replay equality flags")
    require([bits(metrics[name]["max_absolute_gap"]) for name in CHANNELS[1:]]
            ==[bits(scalar(raw)) for raw in rows[4][1:]],"recorded gap summary differs from observations")
    return {
        "schema":"simumonde-fictional-replay-audit-v1",
        "scope":"observed-numerical-grid-only",
        "receipt_sha256":expected_sha,"source_revision":receipt["revision"],
        "kit_sha256":receipt["kit_sha256"],"scenario_sha256":receipt["request_sha256"],
        "model":"copd-phased-vertical-proof-v1" if phased else "copd-vertical-proof-v1","provider":provider,
        **({"checkpoint_phase":phase} if phased else {}),
        "event_ms":onset,"checkpoint_ms":checkpoint,"provider_step_ms":step,
        "comparison_grid_ms":list(replay),"post_event_differences":contrasts,
        "channels":metrics,"observer_executed_provider":False,"native_state_identity_attested":False,
        "authenticity_established":False,"clinical_validation":False,
    }


def apply_budget(result, raw, expected_sha):
    require(type(expected_sha) is str and bool(RECEIPT.DIGEST.fullmatch(expected_sha)),
            "expected the pinned numerical budget digest")
    require(0<len(raw)<=8192 and raw.isascii() and RECEIPT.sha(raw)==expected_sha,
            "budget bytes differ from the expected digest")
    spec=json.loads(raw)
    require(isinstance(spec,dict) and set(spec)=={"schema","limits"} and RECEIPT.canonical(spec)==raw
            and spec["schema"]=="simumonde-operator-numerical-replay-budget-v1",
            "expected canonical numerical-only budget")
    limits=spec["limits"]
    require(isinstance(limits,dict) and set(limits)==set(CHANNELS),
            "all five exact channel identifiers require a budget")
    verdict={}
    for name in CHANNELS:
        limit=limits[name]
        require(type(limit) in (float,int) and math.isfinite(limit) and 0<=limit<=1,
                "numerical budget outside the bounded domain [0,1]")
        verdict[name]=result["channels"][name]["max_absolute_gap"]<=limit
    return {
        **result,
        "numerical_budget_sha256":expected_sha,
        "numerical_limits_met_by_channel":verdict,
        "operator_observation_limits_met":all(verdict.values()),
    }


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipt",type=Path)
    parser.add_argument("--receipt-sha256",required=True)
    parser.add_argument("--budget",type=Path)
    parser.add_argument("--budget-sha256")
    args=parser.parse_args()
    try:
        require((args.budget is None)==(args.budget_sha256 is None),
                "budget and trusted digest must be supplied together")
        result=read_trace(RECEIPT.read(args.receipt),args.receipt_sha256)
        if args.budget is not None:
            result=apply_budget(result,RECEIPT.read(args.budget),args.budget_sha256)
    except (OSError,ValueError,TypeError,OverflowError,RecursionError) as error:
        parser.exit(2,f"local replay audit refused: {error}\n")
    sys.stdout.buffer.write(RECEIPT.canonical(result))
    return 1 if result.get("operator_observation_limits_met") is False else 0


if __name__=="__main__":
    raise SystemExit(main())
