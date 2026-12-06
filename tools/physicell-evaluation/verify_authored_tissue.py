"""Private paired seed-sensitivity fixture: no patient, treatment, or clinical inputs."""
import argparse
import base64
import binascii
import json
import os
from pathlib import Path
import subprocess
import tempfile

from authored_tissue import LIMIT as REQUEST_LIMIT, parse
from fixture_runtime import (BINARY_MAX, CONFIG_MAX, CONFIG_SHA, REVISION, SHA, read_regular, require,
                             run_once, settings_for_case, sha)
from sample_observations import observe_directory
from verify_fixture import canonical, checked_observations, publish_new, unique

SCHEMA="simumonde-fictional-tissue-assay-receipt-v1"
INTENT="seed-sensitivity-only-not-treatment"
LIMIT=32768


def preflight(request):
    assay=parse(request)
    return {"schema":"simumonde-fictional-tissue-assay-preflight-v1","scope":INTENT,
            "request_sha256":sha(request),"left_seed":assay.left_seed,"right_seed":assay.right_seed,
            "sample_simulation_minutes":list(assay.dates),"native_executed":False}


def contrasts(left,right):
    return [{"elapsed_simulation_minutes":a["elapsed_simulation_minutes"],
             "right_minus_left_total_agents":b["total_agents"]-a["total_agents"],
             "right_minus_left_dead_agents":b["dead_agents"]-a["dead_agents"]}
            for a,b in zip(left,right,strict=True)]


def capture(program,binary_sha,upstream_config,request):
    assay=parse(request)
    require(isinstance(binary_sha,str) and SHA.fullmatch(binary_sha),"expected trusted local executable digest")
    binary=read_regular(program,BINARY_MAX,binary_sha)
    config=read_regular(upstream_config,CONFIG_MAX,CONFIG_SHA)
    cases=[]
    with tempfile.TemporaryDirectory(prefix="simumonde-private-tissue-assay-") as directory:
        root=Path(directory)
        for label,seed in assay.cases():
            source=settings_for_case(config,seed,assay.horizon)
            first=observe_directory(run_once(binary,source,root/(label+"-first")),assay.dates)
            repeat=observe_directory(run_once(binary,source,root/(label+"-repeat")),assay.dates)
            require(first==repeat,"a fictional seed did not reproduce across fresh native processes")
            cases.append({"id":label,"seed":seed,"config_sha256":sha(source),"observations":first})
    body=canonical({"schema":SCHEMA,"scope":INTENT,"revision":REVISION,"source_xml_sha256":CONFIG_SHA,
                    "binary_sha256":binary_sha,"request_sha256":sha(request),
                    "request_base64":base64.b64encode(request).decode("ascii"),
                    "cases":cases,"contrasts":contrasts(*(case["observations"] for case in cases))})
    verify(body)
    return body


def verify(body):
    require(isinstance(body,bytes) and 0<len(body)<=LIMIT and body.isascii(),"invalid bounded paired receipt")
    raw=json.loads(body,object_pairs_hook=unique)
    require(isinstance(raw,dict) and set(raw)=={"schema","scope","revision","source_xml_sha256",
                    "binary_sha256","request_sha256","request_base64","cases","contrasts"}
            and raw["schema"]==SCHEMA and raw["scope"]==INTENT and raw["revision"]==REVISION
            and raw["source_xml_sha256"]==CONFIG_SHA and isinstance(raw["binary_sha256"],str)
            and SHA.fullmatch(raw["binary_sha256"]) and canonical(raw)==body,"unknown paired receipt contract")
    b64=raw["request_base64"]
    require(isinstance(b64,str) and 0<len(b64)<=4*((REQUEST_LIMIT+2)//3),"invalid authored document wrapper")
    request=base64.b64decode(b64,validate=True)
    require(sha(request)==raw["request_sha256"] and base64.b64encode(request).decode("ascii")==b64,
            "authored assay digest changed")
    assay=parse(request)
    cases=raw["cases"]
    require(isinstance(cases,list) and len(cases)==2,"missing paired assay cases")
    for case,(label,seed) in zip(cases,assay.cases(),strict=True):
        require(isinstance(case,dict) and set(case)=={"id","seed","config_sha256","observations"}
                and case["id"]==label and type(case["seed"]) is int and case["seed"]==seed
                and isinstance(case["config_sha256"],str) and SHA.fullmatch(case["config_sha256"]),
                "assay case does not match the authored document")
        checked_observations(case["observations"],assay.dates)
    expect=contrasts(*(case["observations"] for case in cases))
    require(isinstance(raw["contrasts"],list) and canonical(raw["contrasts"])==canonical(expect),
            "paired descriptive contrasts do not match the verified snapshots")
    return raw,request


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action",choices=("preflight","capture","verify","recompute"))
    parser.add_argument("path",type=Path)
    parser.add_argument("--request",type=Path)
    parser.add_argument("--receipt-sha256")
    parser.add_argument("--binary",type=Path)
    parser.add_argument("--binary-sha256")
    parser.add_argument("--upstream-config",type=Path)
    a=parser.parse_args()
    try:
        native=a.action in ("capture","recompute")
        require(all((value is not None)==native for value in (a.binary,a.binary_sha256,a.upstream_config))
                and (a.request is not None)==(a.action=="capture"),"unexpected assay paths for this operation")
        if a.action=="preflight":
            require(a.receipt_sha256 is None,"preflight takes an authored input, not a receipt")
            report=preflight(read_regular(a.path,REQUEST_LIMIT))
        else:
            if a.action=="capture":
                require(a.receipt_sha256 is None and not os.path.lexists(a.path),"expected new private receipt")
                body=capture(a.binary,a.binary_sha256,a.upstream_config,read_regular(a.request,REQUEST_LIMIT))
                publish_new(a.path,body)
            else:
                require(isinstance(a.receipt_sha256,str) and SHA.fullmatch(a.receipt_sha256),
                        "independently trusted receipt digest required")
                body=read_regular(a.path,LIMIT,a.receipt_sha256)
                if a.action=="recompute":
                    _,request=verify(body)
                    require(capture(a.binary,a.binary_sha256,a.upstream_config,request)==body,
                            "paired native assay did not reproduce")
            verified,_=verify(body)
            report=dict(verified,operation=a.action,receipt_sha256=sha(body),native_executed=native,
                        native_runs=4 if native else 0,vendor_assets_bundled=False,
                        clinical_validation=False,treatment_modeled=False)
        print(canonical(report).decode("ascii").strip())
    except (OSError,ValueError,TypeError,KeyError,RecursionError,binascii.Error,subprocess.SubprocessError) as error:
        parser.exit(2,f"private tissue assay refused: {error}\n")


if __name__=="__main__":
    main()
