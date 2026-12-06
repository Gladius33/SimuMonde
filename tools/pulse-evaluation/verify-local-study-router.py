"""Cross-check explicit local routing against independent pre-existing CLI execution paths."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from study_inputs import digest, require, snapshot_data

MANIFEST="108bf3b2db3c286db762c08da2dfdc163329fe632ff398a45332763bbe40ab52"
NEUTRAL=b"""simumonde-fictional-experiment-v1
profile\tmale\t39\t1.76\t72
model\tshared-exercise-v1
parameter\twithdrawal-ms\t5000
parameter\tonset-ms\t1000
parameter\texercise-level\t0.15
sample-ms\t0
sample-ms\t1000
sample-ms\t2000
sample-ms\t5000
sample-ms\t10000
sample-ms\t20000
"""
TISSUE=b"simumonde-fictional-tissue-assay-v1\nseed-left\t17\nseed-right\t29\nhorizon-min\t120\n"
OSP=b"simumonde-osp-transport-reference-request-v1\nstudy\tvendor-anonymous-pair-v1\n"


def envelope(engine, payload):
    return f"simumonde-fictional-study-router-v1\nengine\t{engine}\n\n".encode()+payload


def run(cmd,root,request=None,expected=0):
    env={"PATH":os.defpath,"LC_ALL":"C","HOME":str(root),"TMPDIR":str(root)}
    result=subprocess.run(cmd,cwd=root,env=env,input=request,
                          capture_output=True,timeout=430,check=False)
    require(result.returncode==expected and len(result.stdout)<=524288,
            "unexpected local routed process outcome")
    if expected==0:
        require(not result.stderr and bool(result.stdout),"empty or noisy routed result")
    return result.stdout


def exercise(api, root, engine, scope, request, runtime, direct):
    place=root/engine
    place.mkdir()
    authored=envelope(engine,request)
    claimed=run([api,"local-study-check-stdin"],place,authored)
    header=f"simumonde-fictional-study-route-v1\t{engine}\t{scope}".encode()
    require(claimed.startswith(header+b"\tcontract-only-not-executed\tno-fallback-no-coupling\n"),
            "wrong preflight model scope")
    plain=run([api,*direct],place,request)
    wrapped=run([api,"local-study-run-stdin",*runtime],place,authored)
    require(wrapped==header+b"\tnative-result\tno-fallback-no-coupling\n"+plain,
            "local route changed an existing native comparison result")
    return {"engine":engine,"scope":scope,"native_result_sha256":digest(plain),
            "direct_bytes_match":True,"routing_catalog_sha256":digest(claimed)}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("api","pulse","pulse-data","bio","python","tissue-helper","tissue-binary","tissue-config",
                 "osp-helper","osp-runtime","osp-fixtures"):
        parser.add_argument("--"+name,type=Path,required=True)
    parser.add_argument("--tissue-sha256",required=True)
    a=parser.parse_args()
    for k,v in vars(a).items():
        if isinstance(v,Path):
            setattr(a,k,v.resolve(strict=True))
    require(digest(a.tissue_binary.read_bytes())==a.tissue_sha256,"wrong trusted tissue executable")
    with TemporaryDirectory(prefix="simumonde-local-study-route-") as work:
        root=Path(work)
        assets=root/"pulse-assets"
        value,_=snapshot_data(a.pulse_data,assets)
        require(value==MANIFEST,"unexpected fixed Pulse data")
        bio_root=root/"bio-standalone"
        bio_root.mkdir()
        catalog=run([a.api,"local-study-catalog"],root)
        jobs=[
            ("pulse-4.4.0","fictional-provider-owned-physiology-only",NEUTRAL,
             [a.pulse,assets],["request-stdin","run","pulse-4.4.0",a.pulse,assets]),
            ("biogears-8.2.0","fictional-provider-owned-physiology-only",NEUTRAL,
             [a.bio,bio_root],["request-stdin","run","biogears-8.2.0",a.bio,bio_root]),
            ("physicell-1.14.2","seed-sensitivity-only-not-treatment",TISSUE,
             [a.python,a.tissue_helper,a.tissue_binary,a.tissue_sha256,a.tissue_config],
             ["tissue-assay-run-stdin",a.python,a.tissue_helper,a.tissue_binary,a.tissue_sha256,a.tissue_config]),
            ("osp-simmodel-native","anonymous-multicompartment-mathematics-only",OSP,
             [a.python,a.osp_helper,a.osp_runtime,a.osp_fixtures],
             ["osp-transport-run-stdin",a.python,a.osp_helper,a.osp_runtime,a.osp_fixtures]),
        ]
        for model,*_ in jobs:
            require(f"engine\t{model}\t".encode() in catalog,"missing declared provider")
        wrong=envelope("physicell-1.14.2",OSP)
        require(run([a.api,"local-study-run-stdin","/absent"],root,wrong,expected=2)==b"",
                "mismatched provider payload was not refused")
        require(run([a.api,"local-study-run-stdin","/absent"],root,envelope("osp-simmodel-native",OSP),
                    expected=2)==b"","missing arguments ran a provider")
        with ThreadPoolExecutor(max_workers=4) as pool:
            result=list(pool.map(lambda job:exercise(a.api,root,*job),jobs))
        require(result[0]["native_result_sha256"]!=result[1]["native_result_sha256"],
                "the two physiology results unexpectedly match")
    print(json.dumps({"schema":"simumonde-local-study-routing-proof-v1",
                      "rust_api_sha256":digest(a.api.read_bytes()),"pulse_probe_sha256":digest(a.pulse.read_bytes()),
                      "bio_probe_sha256":digest(a.bio.read_bytes()),"tissue_probe_sha256":a.tissue_sha256,
                      "models":result,"cross_family_refused_before_runtime":True,"no_fallback":True,
                      "state_coupling":False,"clinical_validation":False,"treatment_modeled":False},
                      sort_keys=True))


if __name__=="__main__":
    main()
